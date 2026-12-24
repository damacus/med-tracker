export function medicationUrl(value, medicine) {
  let url;
  try { url = new URL(value, medicine); } catch { return null; }
  if (url.origin !== medicine.origin || url.username || url.password) return null;
  const suffix = url.pathname.slice(medicine.pathname.length);
  if (url.pathname.startsWith(medicine.pathname) && /^(?:|\/edit|\/move|\/dosage_options(?:\/new|\/\d+(?:\/edit|\/destroy)?)?)$/.test(suffix)) return url;
  const household = medicine.pathname.slice(0, medicine.pathname.lastIndexOf('/medications/'));
  return [household + '/locations/new', household + '/locations'].includes(url.pathname) ? url : null;
}

export function mountMedicationManagement(document) {
  const host = document.querySelector('[data-medication-management]');
  if (!host) return;
  const medicine = new URL(host.dataset.medicationManagement, location.origin);
  const inline = host.querySelector('[data-medication-inline]');
  const options = host.querySelector('[data-medication-options]');
  const optionsSummary = host.querySelector('[data-dose-options-summary]');
  const optionsEntry = host.querySelector('[data-medication-panel="options"]');
  const move = host.querySelector('[data-medication-move-dialog]');
  const status = host.querySelector('[data-medication-status]');
  let target;
  let opener;
  let request;
  let busy = false;
  const abort = () => request?.abort();
  const showOptions = list => {
    list.querySelector('[data-dose-options-list-heading]')?.remove();
    list.querySelector('[data-dose-options-list-context]')?.remove();
    list.querySelectorAll('[data-medication-cancel]').forEach(link => { link.textContent = host.dataset.cancel; });
    target = options;
    opener = optionsEntry;
    optionsEntry.setAttribute('aria-expanded', 'true');
    optionsEntry.hidden = true;
    optionsSummary.hidden = true;
    options.hidden = false;
    focus(list);
  };

  const focus = root => {
    const element = root.querySelector('[role="alert"]') || root.querySelector('h1, h2, input:not([type="hidden"]), select, a[href], button');
    if (element) {
      if (!element.matches('a[href], button, input, select, textarea, [tabindex]')) element.tabIndex = -1;
      element.focus();
    }
  };
  const close = () => {
    if (busy) return;
    request?.abort();
    if (target && move.contains(target)) move.close();
    else if (target) { target.replaceChildren(); target.hidden = true; }
    if (target === options) { optionsSummary.hidden = false; optionsEntry.hidden = false; }
    opener?.setAttribute('aria-expanded', 'false');
    opener?.focus();
    target = null;
  };
  const fail = mutation => {
    const message = document.createElement('p');
    message.className = 'alert mt-4';
    message.setAttribute('role', 'alert');
    message.tabIndex = -1;
    message.textContent = mutation ? host.dataset.uncertain : host.dataset.failed;
    target.append(message);
    if (!move.contains(target) && !target.querySelector('[data-medication-cancel], [data-medication-close]')) {
      const cancel = document.createElement('button');
      cancel.type = 'button';
      cancel.className = 'btn btn-ghost min-h-11';
      cancel.dataset.medicationClose = '';
      cancel.textContent = host.dataset.cancel;
      target.append(cancel);
    }
    message.focus();
  };
  const send = async (url, init = {}) => {
    request?.abort();
    const current = new AbortController();
    request = current;
    url.searchParams.set('medication_panel', '1');
    if (url.pathname.endsWith('/locations/new') && url.searchParams.has('return_to')) {
      const back = medicationUrl(url.searchParams.get('return_to'), medicine);
      if (back?.pathname === medicine.pathname + '/move') {
        back.searchParams.set('medication_panel', '1');
        url.searchParams.set('return_to', back.pathname + back.search);
      }
    }
    const mutation = init.method === 'POST';
    const save = mutation && (url.pathname === medicine.pathname || url.pathname === medicine.pathname + '/move');
    busy = mutation;
    status.hidden = true;
    target.setAttribute('aria-busy', 'true');
    const disabledForSave = mutation
      ? Array.from(target.querySelectorAll('button[type="submit"], [data-medication-cancel]')).filter(button => !button.disabled)
      : [];
    disabledForSave.forEach(button => { button.disabled = true; });
    try {
      const headers = { Accept: 'text/html', 'Accept-Language': document.documentElement.lang };
      if (save) headers['X-MedTracker-Medication-Save'] = '1';
      const response = await fetch(url, { ...init, signal: current.signal, credentials: 'same-origin',
        cache: 'no-store', headers, redirect: save ? 'manual' : 'follow' });
      if (request !== current || current.signal.aborted) return;
      if (save && response.status === 204) {
        const destination = response.headers.get('location')?.trim();
        const saved = destination && medicationUrl(destination, medicine);
        if (!saved || saved.pathname !== medicine.pathname) throw Error('Unexpected save destination');
        location.replace(saved.href);
        return;
      }
      if (save && ![409, 422].includes(response.status)) throw Error('Save not confirmed');
      const final = medicationUrl(response.url, medicine);
      if (mutation && target === options && (response.redirected || ![409, 422].includes(response.status))) {
        if (response.redirected || response.status !== 204 || response.headers.get('x-medtracker-options-saved') !== '1') {
          if (response.redirected || [401, 403, 404].includes(response.status)) location.replace(medicine.href);
          else fail(true);
          return;
        }
        const refresh = new URL(medicine);
        const params = new URL(location.href).searchParams;
        for (const key of ['moved_from', 'moved_to', 'filter_location_id', 'filter_category']) {
          if (params.has(key)) refresh.searchParams.set(key, params.get(key));
        }
        refresh.searchParams.set('manage_options', 'true');
        const template = document.createElement('template');
        try {
          const page = await fetch(refresh, {
            signal: current.signal, credentials: 'same-origin', cache: 'no-store', redirect: 'error',
            headers: { Accept: 'text/html', 'Accept-Language': document.documentElement.lang },
          });
          if (request !== current || current.signal.aborted || !host.isConnected) return;
          if (page.status !== 200 || page.url !== refresh.href || !page.headers.get('content-type')?.includes('text/html')
              || !page.headers.get('cache-control')?.includes('no-store')) {
            location.replace(refresh.href);
            return;
          }
          template.innerHTML = await page.text();
        } catch {
          if (request === current && !current.signal.aborted && host.isConnected) location.replace(refresh.href);
          return;
        }
        if (request !== current || current.signal.aborted || !host.isConnected) return;
        const roots = template.content.querySelectorAll('[data-medication-management]');
        const fresh = roots[0];
        if (roots.length !== 1 || !host.dataset.medicationViewer || fresh.dataset.medicationViewer !== host.dataset.medicationViewer
            || fresh.dataset.medicationManagement !== host.dataset.medicationManagement
            || !fresh.querySelector('[data-medication-options] [data-dose-options-list]') || fresh.querySelector('script')) {
          location.replace(refresh.href);
          return;
        }
        window.removeEventListener('pagehide', abort);
        host.replaceWith(fresh);
        mountMedicationManagement(document);
        return;
      }
      if (!final || !response.headers.get('content-type')?.includes('text/html')) throw Error('Unexpected medicine response');
      if (mutation && response.ok && final.pathname === medicine.pathname) { location.replace(final.href); return; }
      const parsed = new DOMParser().parseFromString(await response.text(), 'text/html');
      const root = parsed.querySelector('[data-medication-fragment]');
      if (!root || root.querySelector('script') || ![200, 409, 422].includes(response.status)) throw Error('Medicine form unavailable');
      if (request !== current || current.signal.aborted) return;
      if (target === options && root.hasAttribute('data-dose-options-list')) {
        root.querySelector('[data-dose-options-list-heading]')?.remove();
        root.querySelector('[data-dose-options-list-context]')?.remove();
      }
      root.querySelectorAll('h1').forEach(heading => { const h2 = document.createElement('h2'); h2.className = heading.className; h2.textContent = heading.textContent; heading.replaceWith(h2); });
      root.querySelectorAll('[data-medication-cancel]').forEach(link => { link.textContent = host.dataset.cancel; });
      if (move.contains(target)) root.querySelectorAll('[data-medication-cancel]').forEach(link => { link.remove(); });
      target.replaceChildren(root);
      if (target === inline) {
        const remove = host.querySelector('[data-medication-delete]');
        if (remove) root.append(remove.content.cloneNode(true));
      }
      focus(root);
    } catch (error) {
      if (request === current && error.name !== 'AbortError') fail(mutation);
    } finally {
      disabledForSave.forEach(button => { button.disabled = false; });
      if (request === current) { busy = false; target?.removeAttribute('aria-busy'); }
    }
  };
  move?.addEventListener('cancel', event => { event.preventDefault(); close(); });
  host.addEventListener('click', event => {
    if (busy && target === options && !event.target.closest('[data-dialog-close]')) {
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    if (event.target.closest('[data-medication-close]')) { event.preventDefault(); close(); return; }
    const link = event.target.closest('a[href]');
    if (!link) return;
    const entry = link.dataset.medicationPanel;
    if (!entry && !target?.contains(link)) return;
    const url = medicationUrl(link.href, medicine);
    if (!url) return;
    event.preventDefault();
    if (busy) return;
    if (link.hasAttribute('data-medication-cancel') || url.pathname === medicine.pathname) { close(); return; }
    if (entry) {
      const stockOrigin = link.closest('[data-stock-dialog]');
      close();
      host.querySelector('[data-stock-dialog]')?.close();
      target = entry === 'edit' ? inline : entry === 'options' ? options : move.querySelector('[data-medication-move-content]');
      opener = stockOrigin ? host.querySelector('[data-dialog-open="refill-inventory-dialog"]') : link;
      link.setAttribute('aria-expanded', 'true');
      target.hidden = false;
      if (target === options) { optionsSummary.hidden = true; optionsEntry.hidden = true; }
      if (move.contains(target)) move.showModal();
    }
    void send(url);
  });
  host.addEventListener('submit', event => {
    const form = event.target;
    if (!target?.contains(form) || form.method !== 'post') return;
    const url = medicationUrl(form.action, medicine);
    if (!url) return;
    event.preventDefault();
    if (busy) return;
    const body = new FormData(form);
    if (target === options) body.set('presentation', 'inline_options');
    if (event.submitter?.name) body.append(event.submitter.name, event.submitter.value);
    void send(url, { method: 'POST', body: new URLSearchParams(body) });
  });
  const stock = host.querySelector('[data-stock-dialog]');
  if (stock) {
    const mode = stock.querySelector('[data-stock-mode]');
    const choose = () => {
      stock.querySelectorAll('[data-stock-operation]').forEach(form => {
        const active = form.dataset.stockOperation === mode.value;
        form.hidden = !active;
        form.querySelectorAll('input, select, textarea, button').forEach(field => { field.disabled = !active; });
      });
      stock.querySelectorAll('[data-stock-submit]').forEach(button => { button.hidden = button.dataset.stockSubmit !== mode.value; });
    };
    mode.addEventListener('change', choose);
    choose();
  }
  window.addEventListener('pagehide', abort);
  const list = options?.querySelector?.('[data-dose-options-list]');
  if (list) showOptions(list);
  const current = new URL(location.href);
  if (current.searchParams.get('manage_options') === 'true') {
    current.searchParams.delete('manage_options');
    history.replaceState(history.state, '', current);
    if (!list) host.querySelector('[data-medication-panel="options"]')?.click();
  }
}

if (typeof document !== 'undefined') mountMedicationManagement(document);
