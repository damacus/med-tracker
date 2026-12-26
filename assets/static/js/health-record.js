(() => {
  if (!window.HTMLDialogElement?.prototype.showModal) return;

  const dialog = document.createElement('dialog');
  dialog.className = 'modal';
  dialog.setAttribute('aria-labelledby', 'health-record-heading');
  const box = document.createElement('div');
  box.className = 'modal-box w-11/12 max-w-3xl';
  dialog.append(box);
  document.querySelector('main').append(dialog);
  let opener;
  let request;
  let saving = false;

  function reset() {
    request?.abort();
    request = null;
    saving = false;
    box.inert = false;
    dialog.close();
    box.replaceChildren();
    opener?.removeAttribute('aria-busy');
    const trigger = opener?.closest('[data-event-menu]')?.querySelector('summary') || opener;
    trigger?.focus({ preventScroll: true });
    opener = null;
  }

  function render(content) {
    const heading = content.querySelector('h1');
    heading.id = 'health-record-heading';
    heading.tabIndex = -1;
    box.replaceChildren(content);
    if (!dialog.open) dialog.showModal();
    const target = content.querySelector('[role=alert]') || heading;
    target.tabIndex = -1;
    target.focus();
    box.scrollTop = 0;
  }

  function refresh(page, source) {
    const overview = source.hasAttribute('data-health-overview');
    const key = overview ? 'data-health-overview' : 'data-health-list';
    const next = page.querySelector('[' + key + ']');
    if (!next || next.getAttribute(key) !== source.getAttribute(key)) return false;
    for (const field of ['search', 'status', 'kind', 'condition']) {
      const selector = '[data-health-' + field + ']';
      const previous = source.querySelector(selector);
      const current = next.querySelector(selector);
      if (previous && current) current.value = previous.value;
    }
    source.replaceWith(next);
    document.dispatchEvent(new Event(overview ? 'health-overview-saved' : 'health-list-saved'));
    const notice = next.querySelector('[data-record-success]');
    if (notice) requestAnimationFrame(() => {
      if (notice.isConnected) notice.textContent = notice.dataset.recordSuccess;
    });
    opener = [...next.querySelectorAll('[data-health-record]')].find(link => link.href === opener.href);
    return true;
  }

  async function load(form, submitter) {
    const source = opener.closest('[data-health-overview], [data-health-list], [data-weight-trend]');
    if (!source?.isConnected || source.hasAttribute('aria-busy')) {
      reset();
      return;
    }
    const link = opener.href;
    opener.setAttribute('aria-busy', 'true');
    const controller = new AbortController();
    request?.abort();
    request = controller;
    const options = { signal: controller.signal, mode: 'same-origin', cache: 'no-store' };
    if (form) {
      saving = true;
      options.method = 'POST';
      options.body = new URLSearchParams(new FormData(form, submitter));
      if (source.hasAttribute('data-health-overview')) options.body.set('return_to_overview', '1');
      if (source.matches('[data-weight-trend]')) options.body.set('dialog', 'true');
      box.inert = true;
    }
    try {
      const response = await fetch(form ? form.getAttribute('action') : link, options);
      if (controller !== request || !source.isConnected) return;
      if (form && response.status === 204 && !response.redirected && source.matches('[data-weight-trend]')) {
        source.dispatchEvent(new Event('weight-recorded'));
        reset();
        return;
      }
      const page = new DOMParser().parseFromString(await response.text(), 'text/html');
      if (controller !== request || !source.isConnected) return;
      const content = page.querySelector('[data-record-content]');
      if (content && !response.redirected && (response.ok || response.status === 422 || response.status === 409)) {
        box.inert = false;
        render(content);
      } else if (form && response.ok && response.redirected && refresh(page, source)) {
        reset();
      } else {
        if (form) location.reload();
        else location.assign(link);
      }
    } catch {
      if (controller !== request) return;
      if (form) location.reload();
      else location.assign(link);
    } finally {
      if (controller === request) {
        opener?.removeAttribute('aria-busy');
        request = null;
        saving = false;
      }
      if (!request) box.inert = false;
    }
  }

  document.addEventListener('click', event => {
    const link = event.target.closest('a[data-health-record]');
    const menu = document.querySelector('[data-event-menu][open]');
    if (menu && (!menu.contains(event.target) || link)) menu.open = false;
    if (!link || event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey ||
        event.shiftKey || event.altKey || link.target) return;
    event.preventDefault();
    opener?.removeAttribute('aria-busy');
    opener = link;
    void load();
  });
  document.addEventListener('focusin', event => {
    const menu = document.querySelector('[data-event-menu][open]');
    if (menu && !menu.contains(event.target)) menu.open = false;
  });
  document.addEventListener('keydown', event => {
    const menu = event.target.closest('[data-event-menu][open]');
    if (event.key !== 'Escape' || !menu) return;
    menu.open = false;
    menu.querySelector('summary').focus();
  });
  dialog.addEventListener('submit', event => {
    event.preventDefault();
    if (!saving) void load(event.target, event.submitter);
  });
  dialog.addEventListener('click', event => {
    if (!event.target.closest('form a.btn')) return;
    event.preventDefault();
    if (!saving) reset();
  });
  dialog.addEventListener('cancel', event => {
    event.preventDefault();
    if (!saving) reset();
  });
  document.addEventListener('health-person-changing', reset);
  window.addEventListener('pagehide', reset);
  window.addEventListener('popstate', reset);
})();
