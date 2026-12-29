(() => {
  const panel = document.querySelector('[data-global-search]');
  if (!panel) return;

  const input = panel.querySelector('#global_search_query');
  const results = panel.querySelector('[data-global-search-results]');
  const status = panel.querySelector('[data-global-search-status]');
  const form = panel.querySelector('[data-global-search-form]');
  const keyboardHint = panel.querySelector('#global_search_keyboard_hint');
  const triggers = [...document.querySelectorAll('[data-global-search-trigger]')];
  const apple = /Mac|iPhone|iPad|iPod/i.test(navigator.userAgentData?.platform || navigator.platform || '');
  function shortcutHints() {
    triggers.forEach(button => {
      button.setAttribute('aria-keyshortcuts', apple ? 'Meta+K' : 'Control+K');
      let hint = button.querySelector('kbd');
      if (!hint) {
        hint = document.createElement('kbd');
        button.append(document.createTextNode(' '), hint);
      }
      hint.className = 'app-search-shortcut';
      hint.setAttribute('aria-hidden', 'true');
      hint.textContent = apple ? '⌘K' : 'Ctrl+K';
      button.setAttribute('aria-label', `${button.getAttribute('aria-label')} — ${button.textContent.trim()}`);
    });
  }
  shortcutHints();
  let opener;
  let active = -1;
  let keyboardSelected = false;
  let composing = false;
  let controller;
  let timer;
  let requestTimeout;
  let generation = 0;
  let searchOpen = false;

  const labels = panel.dataset;

  if (panel.dataset.labelsReady === 'false') {
    fetch(`/households/${panel.dataset.household}/search/labels.json`, { headers: { Accept: 'application/json' } })
      .then(response => response.ok ? response.json() : Promise.reject(new Error('Labels unavailable')))
      .then(({ locale, labels: translated }) => {
        panel.lang = locale;
        triggers.forEach(button => {
          button.lang = locale;
          button.setAttribute('aria-label', translated.open);
          button.textContent = translated.open_short;
        });
        shortcutHints();
        panel.setAttribute('aria-label', translated.dialog_label);
        panel.querySelector('label[for="global_search_query"]').textContent = translated.input_label;
        input.placeholder = translated.placeholder;
        keyboardHint.textContent = translated.keyboard_hint;
        panel.querySelectorAll('[data-global-search-close]').forEach(button => button.setAttribute('aria-label', translated.close));
        Object.assign(panel.dataset, {
          loading: translated.loading,
          noResults: translated.no_results,
          error: translated.error,
          retry: translated.retry,
          resultOne: translated.results.one,
          resultOther: translated.results.other,
          typeCommand: translated.types.command,
          typePerson: translated.types.person,
          typeMedication: translated.types.medication,
          typePersonMedication: translated.types.person_medication,
          typeSchedule: translated.types.schedule,
          typeLocation: translated.types.location,
          labelsReady: 'true'
        });
      })
      .catch(() => {});
  }

  function rows() { return [...results.querySelectorAll('[data-global-search-result]')]; }

  function setActive(index, byKeyboard = false) {
    const links = rows();
    if (!links.length) return;
    active = (index + links.length) % links.length;
    keyboardSelected = byKeyboard;
    links.forEach((link, position) => {
      const selected = position === active;
      link.dataset.globalSearchActive = selected ? 'true' : 'false';
      link.classList.toggle('border-primary', selected);
      link.classList.toggle('bg-base-200', selected);
    });
    links[active].scrollIntoView({ block: 'nearest' });
    status.textContent = links[active].textContent.trim();
  }

  function clear() {
    active = -1;
    keyboardSelected = false;
    results.replaceChildren();
    status.textContent = '';
  }

  function abort() {
    generation += 1;
    controller?.abort();
    controller = undefined;
    clearTimeout(timer);
    clearTimeout(requestTimeout);
  }

  function open(event) {
    event?.preventDefault();
    if (panel.open) {
      input.focus({ preventScroll: true });
      return;
    }
    const clickedTrigger = event?.currentTarget instanceof Element ? event.currentTarget : undefined;
    const navigationPanels = [...document.querySelectorAll('.app-navigation-panel')].filter(dialog => {
      const disclosure = dialog.closest('details');
      return disclosure ? disclosure.open : dialog.hasAttribute('open');
    });
    const navigationTrigger = navigationPanels.flatMap(dialog => {
      const disclosure = dialog.closest('details');
      return disclosure ? [disclosure.querySelector('summary')] : [...document.querySelectorAll(`[aria-controls="${dialog.id}"][aria-expanded="true"]`)];
    })
      .filter(Boolean)
      .find(trigger => trigger.getClientRects().length > 0);
    opener = clickedTrigger || navigationTrigger || document.activeElement;
    navigationPanels.forEach(dialog => {
      if (typeof dialog.close === 'function') dialog.close();
      const disclosure = dialog.closest('details');
      if (disclosure) disclosure.open = false;
    });
    searchOpen = true;
    panel.showModal();
    triggers.forEach(button => button.setAttribute('aria-expanded', 'true'));
    input.value = '';
    input.focus({ preventScroll: true });
    void search('');
  }

  function finishClose() {
    if (panel.open || !searchOpen) return;
    searchOpen = false;
    composing = false;
    abort();
    triggers.forEach(button => button.setAttribute('aria-expanded', 'false'));
    opener?.focus?.({ preventScroll: true });
  }

  function close(event) {
    event?.preventDefault();
    if (!panel.open) return;
    panel.close();
    finishClose();
  }

  function addResult(result, group) {
    if (typeof result.path !== 'string') return;
    if (!result.path.startsWith(`/households/${panel.dataset.household}/`)) {
      const personal = /^\/profile\/care-history\/\d+(?:\/referrals\?household=([^&]+)&locale=[a-z]{2})?$/.exec(result.path);
      if (result.type !== 'command' || !personal || (personal[1] && personal[1] !== panel.dataset.household)) return;
    }
    const link = document.createElement('a');
    link.href = result.path;
    link.className = 'block rounded-lg border border-transparent p-3 hover:border-primary hover:bg-base-200 focus-visible:outline focus-visible:outline-2 focus-visible:outline-primary';
    link.dataset.globalSearchResult = '';
    link.dataset.globalSearchActive = 'false';
    const title = document.createElement('strong');
    title.className = 'block';
    title.textContent = result.title || '';
    const subtitle = document.createElement('span');
    subtitle.className = 'block text-sm';
    subtitle.textContent = result.subtitle || '';
    link.append(title, subtitle);
    link.addEventListener('mouseenter', () => setActive(rows().indexOf(link)));
    group.append(link);
  }

  function addResults(items) {
    const groups = new Map();
    for (const item of items) {
      const type = item.type;
      const name = {
        command: labels.typeCommand,
        person: labels.typePerson,
        medication: labels.typeMedication,
        person_medication: labels.typePersonMedication,
        schedule: labels.typeSchedule,
        location: labels.typeLocation
      }[type];
      if (!name) continue;
      if (!groups.has(type)) {
        const section = document.createElement('section');
        const heading = document.createElement('h2');
        heading.className = 'px-3 py-2 text-xs font-semibold uppercase tracking-wide text-base-content/70';
        heading.textContent = name;
        section.append(heading);
        results.append(section);
        groups.set(type, section);
      }
      addResult(item, groups.get(type));
    }
  }

  async function search(query) {
    abort();
    const sequence = generation;
    clear();
    status.textContent = labels.loading;
    const request = new AbortController();
    controller = request;
    let timedOut = false;
    const deadline = setTimeout(() => {
      timedOut = true;
      request.abort();
    }, 15000);
    requestTimeout = deadline;
    const url = new URL(panel.dataset.searchUrl, location.origin);
    url.searchParams.set('q', query);
    try {
      const response = await fetch(url, { headers: { Accept: 'application/json' }, signal: request.signal });
      if (!response.ok) throw new Error('Search unavailable');
      const data = await response.json();
      if (request.signal.aborted) throw request.signal.reason;
      if (!Array.isArray(data.results)) throw new Error('Invalid search response');
      if (generation !== sequence) return;
      clear();
      addResults(data.results);
      status.textContent = rows().length ? (rows().length === 1 ? labels.resultOne : labels.resultOther).replace('%{count}', rows().length) : labels.noResults;
      if (!rows().length) results.textContent = labels.noResults;
    } catch (error) {
      if (generation !== sequence || (error.name === 'AbortError' && !timedOut)) return;
      clear();
      const message = document.createElement('p');
      message.textContent = labels.error;
      const retry = document.createElement('button');
      retry.type = 'button';
      retry.className = 'btn btn-outline mt-2';
      retry.textContent = labels.retry;
      retry.addEventListener('click', () => { search(input.value.trim()); input.focus(); });
      results.append(message, retry);
      status.textContent = labels.error;
    } finally {
      clearTimeout(deadline);
    }
  }

  triggers.forEach(button => button.addEventListener('click', open));
  panel.querySelectorAll('[data-global-search-close]').forEach(button => button.addEventListener('click', close));
  function queueSearch() {
    if (!searchOpen) return;
    abort();
    clear();
    timer = setTimeout(() => search(input.value.trim()), 150);
  }
  input.addEventListener('compositionstart', () => {
    composing = true;
    abort();
    clear();
  });
  input.addEventListener('compositionend', () => {
    composing = false;
    queueSearch();
  });
  input.addEventListener('input', event => {
    if (!composing && !event.isComposing) queueSearch();
  });
  input.addEventListener('keydown', event => {
    if (composing || event.isComposing || event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    const count = rows().length;
    if (!count) return;
    event.preventDefault();
    const previous = active < 0 ? count - 1 : active - 1;
    setActive(event.key === 'ArrowDown' ? active + 1 : previous, true);
  });
  panel.addEventListener('cancel', close);
  panel.addEventListener('close', finishClose);
  form.addEventListener('submit', event => {
    if (composing || (!input.value.trim() && !keyboardSelected)) {
      event.preventDefault();
      return;
    }
    const links = rows();
    if (!links.length) return;
    event.preventDefault();
    location.assign((links[active] || links[0]).href);
  });
  document.addEventListener('keydown', event => {
    if (composing || event.isComposing) return;
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') open(event);
  });
})();
