document.addEventListener('DOMContentLoaded', () => {
  const report = document.querySelector('[data-reports]');
  if (!report) return;
  const selector = report.querySelector('[data-dashboard-selector]');
  observePersonSelector(selector);
  if (!report.dataset.reportsViewer) return;

  const summary = selector.querySelector('summary');
  const feedback = report.querySelector('[data-dashboard-switch-feedback]');
  const status = feedback.querySelector('[role="status"]');
  const retry = feedback.querySelector('button');
  const dates = report.querySelector('[data-reports-dates]');
  const gp = report.querySelector('[data-reports-gp]');
  const gpPerson = gp.querySelector('select[name="person_id"]');
  const dateSubmit = dates.querySelector('button[type="submit"]');
  const gpSubmitters = gp.querySelectorAll('button[type="submit"]');
  const path = location.pathname;
  const start = report.dataset.reportsStart;
  const end = report.dataset.reportsEnd;
  let confirmed = new URL(location.href);
  let pending;
  let unsuccessful;
  let retired = false;

  function content() {
    return report.querySelector('[data-reports-content]');
  }

  function announce(message, visible = false) {
    status.classList.toggle('sr-only', !visible);
    status.textContent = message;
  }

  function setPending(busy) {
    dateSubmit.disabled = busy;
    gpSubmitters.forEach(button => { button.disabled = busy; });
    content().setAttribute('aria-busy', String(busy));
  }

  function retire() {
    retired = true;
    pending?.controller.abort();
    report.hidden = true;
  }

  function navigate(intent) {
    retire();
    if (intent.traversal) location.replace(intent.url);
    else location.assign(intent.url);
  }

  function readView(html, person) {
    const template = document.createElement('template');
    template.innerHTML = html;
    const next = template.content.querySelector('[data-reports]');
    if (next?.dataset.reportsViewer !== report.dataset.reportsViewer ||
        next.dataset.reportsStart !== start || next.dataset.reportsEnd !== end) return;
    const nextSelector = next.querySelector('[data-dashboard-selector]');
    const current = nextSelector?.querySelector('a[aria-current="true"]');
    const identity = nextSelector?.querySelector('[data-dashboard-selected-identity]');
    const name = identity?.querySelector('strong')?.textContent;
    const options = nextSelector?.querySelector('[data-dashboard-options]');
    const results = next.querySelector('[data-reports-content]');
    const exportPerson = next.querySelector('[data-reports-gp] select[name="person_id"]');
    if (nextSelector?.dataset.selectedPerson !== person || current?.dataset.personId !== person ||
        !name || !options || !results || !exportPerson) return;
    return { identity, name, options, results, exportPerson };
  }

  function replaceView(view, person) {
    const previous = content();
    const options = selector.querySelector('[data-dashboard-options]');
    const active = document.activeElement;
    const moveFocus = previous.contains(active) || options.contains(active) || active === retry;
    const chosenGpPerson = gpPerson.value;
    gpPerson.replaceChildren(...view.exportPerson.childNodes);
    gpPerson.value = [...gpPerson.options].some(option => option.value === chosenGpPerson && !option.disabled)
      ? chosenGpPerson
      : '';
    selector.querySelector('[data-dashboard-selected-identity]').replaceWith(view.identity);
    view.options.inert = !selector.open;
    options.replaceWith(view.options);
    selector.dataset.selectedPerson = person;
    dates.elements.person_id.value = person === 'all' ? '' : person;
    previous.replaceWith(view.results);
    if (moveFocus) summary.focus({ preventScroll: true });
  }

  async function load(intent) {
    const target = new URL(intent.url);
    target.hash = '';
    target.searchParams.set('start_date', start);
    target.searchParams.set('end_date', end);
    try {
      const response = await fetch(target, {
        cache: 'no-store',
        credentials: 'same-origin',
        redirect: 'manual',
        signal: AbortSignal.any([intent.controller.signal, AbortSignal.timeout(15000)]),
      });
      if (retired || pending !== intent) return;
      if (response.status >= 500) throw new Error();
      if (!response.ok || response.url !== target.href || !response.headers.get('content-type')?.includes('text/html')) {
        navigate(intent);
        return;
      }
      const person = target.searchParams.get('person_id') || 'all';
      const view = readView(await response.text(), person);
      if (retired || pending !== intent) return;
      if (!view) {
        navigate(intent);
        return;
      }
      if (!intent.traversal) history.pushState(history.state, '', intent.url);
      confirmed = intent.url;
      replaceView(view, person);
      gp.hidden = false;
      pending = undefined;
      setPending(false);
      announce(feedback.dataset.shown.replace('%{name}', () => view.name));
    } catch {
      if (retired || pending !== intent) return;
      if (intent.traversal || location.search !== confirmed.search) {
        navigate(intent);
        return;
      }
      pending = undefined;
      unsuccessful = intent;
      setPending(false);
      announce(feedback.dataset.failed, true);
      retry.hidden = false;
    }
  }

  function request(url, traversal = false) {
    pending?.controller.abort();
    unsuccessful = undefined;
    if (document.activeElement === retry) summary.focus({ preventScroll: true });
    retry.hidden = true;
    const diverged = location.search !== confirmed.search;
    const person = url.searchParams.get('person_id') || 'all';
    if (!traversal && !diverged && person === selector.dataset.selectedPerson) {
      pending = undefined;
      setPending(false);
      announce('');
      return;
    }
    const intent = { url, traversal, controller: new AbortController() };
    pending = intent;
    const previous = content();
    if (diverged && (previous.contains(document.activeElement) || gp.contains(document.activeElement))) {
      summary.focus({ preventScroll: true });
    }
    previous.hidden = diverged;
    gp.hidden = diverged;
    setPending(true);
    announce(feedback.dataset.switching, true);
    void load(intent);
  }

  if (typeof AbortSignal.any === 'function' && typeof AbortSignal.timeout === 'function') {
    personSelectionHandlers.set(selector, option => {
      const url = new URL(option.href);
      if (retired || url.origin !== location.origin || url.pathname !== path) return false;
      request(url);
      return true;
    });
    retry.addEventListener('click', () => {
      if (unsuccessful) request(unsuccessful.url);
    });
    window.addEventListener('popstate', () => {
      const url = new URL(location.href);
      if (!retired && url.pathname === path) request(url, true);
    });
    window.addEventListener('pagehide', retire);
    window.addEventListener('pageshow', event => {
      if (event.persisted) location.replace(location.href);
    });
    report.addEventListener('submit', event => {
      if (pending && (event.target === dates || gp.contains(event.target))) event.preventDefault();
    });
  }
});
