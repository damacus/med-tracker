(() => {
  const entry = document.querySelector('[data-weight-entry]');
  if (entry) {
    window.addEventListener('pagehide', () => entry.replaceChildren());
    window.addEventListener('pageshow', event => {
      if (event.persisted) location.replace(location.href);
    });
  }
  function bind(root) {
    const content = root.querySelector('[data-weight-trend-content]');
    const checking = root.querySelector('[data-weight-trend-checking]');
    const unavailable = root.querySelector('[data-weight-trend-invalidated]');
    const { chartUrl, stateUrl, stamp } = root.dataset;
    const changeKey = 'medtracker:weight-trend-changed';
    const widget = root.hasAttribute('data-weight-widget');
    const channel = !widget && typeof BroadcastChannel === 'function' ? new BroadcastChannel(changeKey) : null;
    let pending;
    let mounted;
    const lifecycle = new AbortController();
    const listen = (target, event, callback) => target.addEventListener(event, callback, { signal: lifecycle.signal });
    let suspended = false;

    function savedChange() {
      try {
        return localStorage.getItem(changeKey);
      } catch {
        return null;
      }
    }

    let lastChange = savedChange();

    function showStatus(status) {
      if (checking) checking.hidden = status !== 'checking';
      if (unavailable) unavailable.hidden = status !== 'unavailable';
    }

    function clearChart() {
      pending?.abort();
      pending = undefined;
      mounted?.abort();
      content.replaceChildren();
      showStatus();
    }

    async function refreshChart(initial) {
      if (suspended || document.visibilityState !== 'visible') return;
      pending?.abort();
      const request = new AbortController();
      pending = request;
      const before = savedChange();
      const options = {
        cache: 'no-store',
        credentials: 'same-origin',
        mode: 'same-origin',
        redirect: 'error',
        signal: request.signal,
      };
      const current = () => pending === request && !suspended && document.visibilityState === 'visible';
      if (!content.firstElementChild) showStatus('checking');
      try {
        let markup;
        if (initial) {
          options.headers = { 'X-Weight-Direction': initial.token };
        } else {
          const chart = await fetch(chartUrl, options);
          if (!current()) return;
          if (chart.status === 409) {
            clearChart();
            location.replace(location.href);
            return;
          }
          if (!chart.ok || !chart.headers.get('Content-Type')?.startsWith('text/html')) {
            throw new Error('Invalid trend response');
          }
          markup = await chart.text();
          if (!current()) return;
        }
        const state = await fetch(stateUrl, options);
        if (!current()) return;
        if (!state.ok) throw new Error('Trend state unavailable');
        const fresh = await state.json();
        if (!current()) return;
        if (savedChange() !== before) {
          clearChart();
          void refreshChart();
          return;
        }
        if (typeof fresh?.stamp !== 'string' || !fresh.stamp) throw new Error('Invalid trend state');
        if (fresh.stamp !== stamp) {
          clearChart();
          location.replace(location.href);
          return;
        }
        if (initial) {
          if (fresh.matches === false) {
            clearChart();
            void refreshChart();
            return;
          }
          if (fresh.matches !== true) throw new Error('Invalid direction check');
          content.replaceChildren(initial.chart);
        } else {
          const fragment = document.createElement('template');
          fragment.innerHTML = markup;
          content.replaceChildren(fragment.content);
        }
        const personal = content.querySelector('[data-personal-weight]');
        if (personal) {
          mounted?.abort();
          mounted = new AbortController();
          window.mountPersonalWeight?.(personal, mounted.signal);
        }
        showStatus();
      } catch {
        if (!current()) return;
        clearChart();
        showStatus('unavailable');
      } finally {
        if (pending === request) pending = undefined;
      }
    }

    function invalidate(change) {
      if (typeof change !== 'string' || change === lastChange) return;
      lastChange = change;
      if (widget) return;
      clearChart();
      void refreshChart();
    }

    channel?.addEventListener('message', event => invalidate(event.data));
    listen(window, 'storage', event => {
      if (event.key === changeKey) invalidate(event.newValue);
    });
    listen(window, 'pagehide', () => {
      suspended = true;
      clearChart();
    });
    listen(window, 'pageshow', event => {
      if (!event.persisted) return;
      suspended = false;
      void refreshChart();
    });
    listen(document, 'visibilitychange', () => {
      if (document.visibilityState === 'visible') void refreshChart();
      else clearChart();
    });
    listen(window, 'focus', () => {
      if (pending || suspended || document.visibilityState !== 'visible') return;
      clearChart();
      void refreshChart();
    });
    listen(root, 'submit', event => {
      if (event.target.matches('[data-weight-trend-preference]')) clearChart();
    });
    listen(root, 'click', event => {
      const link = event.target.closest('a[data-dialog-open]');
      if (!link) return;
      const dialog = document.getElementById(link.dataset.dialogOpen);
      if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey ||
          typeof dialog?.showModal !== 'function') {
        event.stopPropagation();
        return;
      }
      event.preventDefault();
    });

    listen(root, 'weight-recorded', () => {
      clearChart();
      notifyChange();
      void refreshChart();
    });

    if (root.hasAttribute('data-notify')) {
      const url = new URL(location.href);
      url.searchParams.delete('updated');
      history.replaceState(history.state, '', url);
      notifyChange();
    }

    function notifyChange() {
      const change = crypto.getRandomValues(new Uint32Array(4)).join('-');
      try {
        localStorage.setItem(changeKey, change);
      } catch {
        // BroadcastChannel also works when storage is unavailable.
      }
      channel?.postMessage(change);
    }
    const { directionToken } = content.dataset;
    const chart = content.firstElementChild;
    clearChart();
    delete content.dataset.directionToken;
    if (document.visibilityState === 'visible') {
      const reuse = root.dataset.display === 'direction_only' && directionToken && chart;
      void refreshChart(reuse ? { token: directionToken, chart } : undefined);
    }
    return () => {
      suspended = true;
      lifecycle.abort();
      channel?.close();
      clearChart();
    };
  }
  const root = document.querySelector('[data-weight-trend]');
  if (root) bind(root);
  let active;
  let dispose;
  window.showWeightWidget = widget => {
    if (active === widget) return;
    dispose?.();
    active = widget;
    dispose = widget ? bind(widget) : undefined;
  };
})();
