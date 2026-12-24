(() => {
  let root = document.querySelector('[data-health-overview]');
  if (!root) return;
  let pending;

  function bind() {
    const selector = root.querySelector('[data-dashboard-selector]');
    personSelectionHandlers.set(selector, option => {
      if (option.dataset.personId !== root.dataset.healthOverview || pending) {
        void select(option.href, option.dataset.personId, true);
      }
      return true;
    });
  }

  async function select(url, id, push) {
    document.dispatchEvent(new Event('health-person-changing'));
    pending?.abort();
    const request = new AbortController();
    pending = request;
    const feedback = root.querySelector('[data-dashboard-switch-feedback]');
    const status = feedback.querySelector('[role=status]');
    const retry = feedback.querySelector('button');
    retry.hidden = true;
    status.textContent = feedback.dataset.switching;
    root.setAttribute('aria-busy', 'true');
    for (const child of root.children) child.inert = !child.contains(feedback);
    try {
      const response = await fetch(url, { cache: 'no-store', signal: request.signal });
      const page = new DOMParser().parseFromString(await response.text(), 'text/html');
      if (pending !== request) return;
      const next = page.querySelector('[data-health-overview]');
      if (!response.ok || response.redirected || !next || (id && next.dataset.healthOverview !== id)) {
        location.replace(url);
        return;
      }
      if (push && location.href !== url) history.pushState(null, '', url);
      root.replaceWith(next);
      root = next;
      bind();
      const name = root.querySelector('[data-dashboard-selected-identity] strong').textContent;
      root.querySelector('[role=status]').textContent = feedback.dataset.shown.replace('%{name}', () => name);
      root.querySelector('summary').focus({ preventScroll: true });
    } catch {
      if (pending !== request) return;
      if (!push) {
        location.reload();
        return;
      }
      status.textContent = feedback.dataset.failed;
      retry.hidden = false;
      retry.onclick = () => select(url, id, push);
      for (const child of root.children) child.inert = false;
      root.removeAttribute('aria-busy');
    } finally {
      if (pending === request) pending = null;
    }
  }

  bind();
  document.addEventListener('health-overview-saved', () => {
    root = document.querySelector('[data-health-overview]');
    bind();
  });
  window.addEventListener('popstate', () => {
    const option = [...root.querySelectorAll('[data-person-id]')].find(link => link.href === location.href);
    void select(location.href, option?.dataset.personId, false);
  });
  window.addEventListener('pagehide', () => pending?.abort());
  window.addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
})();
