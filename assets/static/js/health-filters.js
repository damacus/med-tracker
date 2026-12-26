(() => {
  let listeners;
  document.addEventListener('health-list-saved', initialise);
  initialise();

  function initialise() {
    listeners?.abort();
    listeners = new AbortController();
    bindHealthFilters(listeners.signal);
  }
})();

function bindHealthFilters(signal) {
  const panel = document.querySelector('[data-health-filters]');
  if (!panel) {
    const link = document.querySelector('main .breadcrumbs a[href*="#event-"]');
    const navigation = window.navigation;
    if (link && navigation) {
      link.addEventListener('click', event => {
        if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
        const previous = navigation.entries().find(item => item.index === navigation.currentEntry.index - 1);
        if (!previous?.url || new URL(previous.url).pathname !== link.pathname) return;
        event.preventDefault();
        history.back();
      }, { signal });
    }
    const focusUpdate = () => {
      const update = document.querySelector('[data-health-update]:target');
      if (!update) return;
      update.focus({ preventScroll: true });
      update.scrollIntoView();
    };
    window.addEventListener('hashchange', focusUpdate, { signal });
    focusUpdate();
    return;
  }

  const search = panel.querySelector('[data-health-search]');
  const status = panel.querySelector('[data-health-status]');
  const kind = panel.querySelector('[data-health-kind]');
  const condition = panel.querySelector('[data-health-condition]');
  const clear = panel.querySelector('[data-health-clear]');
  const empty = panel.querySelector('[data-health-empty]');
  const count = panel.querySelector('[data-health-count]');
  const locale = document.documentElement.lang || 'en';
  const tidy = text => text.normalize().trim().replace(/\s+/g, ' ');
  const lower = text => text.toLocaleLowerCase(locale).replaceAll('ς', 'σ');
  const normalise = text => lower(tidy(text));
  const rows = Array.from(document.querySelectorAll('[data-health-state]'), card => {
    const template = card.querySelector('[data-health-entry-template]');
    return {
      row: card.closest('li'),
      state: card.dataset.healthState,
      kind: card.dataset.healthKind,
      conditions: (card.dataset.healthConditions || "").split(","),
      fields: Array.from(card.querySelectorAll('[data-health-text]'), field => normalise(field.textContent)),
      results: card.querySelector('[data-health-entry-results]'),
      updates: Array.from(template?.content.children ?? [], item => {
        const text = tidy(item.querySelector('[data-health-entry-text]').textContent);
        return { item, text, folded: lower(text) };
      }),
    };
  });

  function sourceOffset(text, folded, offset) {
    if (text.length === folded.length) return offset;
    let first = 0;
    let last = text.length;
    while (first < last) {
      const middle = Math.floor((first + last) / 2);
      if (lower(text.slice(0, middle)).length < offset) first = middle + 1;
      else last = middle;
    }
    return first;
  }

  function excerpt({ text, folded }, index, length) {
    const matchStart = sourceOffset(text, folded, index);
    const matchEnd = sourceOffset(text, folded, index + length);
    let start = Math.max(0, matchStart - 50);
    let end = Math.min(text.length, Math.min(matchEnd, matchStart + 70) + 45);
    const lowSurrogate = /[\uDC00-\uDFFF]/;
    if (lowSurrogate.test(text[start])) start--;
    if (lowSurrogate.test(text[end])) end++;
    const before = start > 0 ? '…' : '';
    const after = end < text.length ? '…' : '';
    return before + text.slice(start, end).trim() + after;
  }

  function matchingUpdates(updates, query) {
    const items = document.createDocumentFragment();
    if (!query) return items;
    for (const update of updates) {
      const index = update.folded.indexOf(query);
      if (index < 0) continue;
      const item = update.item.cloneNode(true);
      item.querySelector('[data-health-entry-text]').textContent = excerpt(update, index, query.length);
      items.append(item);
    }
    return items;
  }

  function filter() {
    const query = normalise(search.value);
    let matches = 0;
    for (const { row, state, kind: rowKind, conditions, fields, results, updates } of rows) {
      const selected = (status.value === 'all' || status.value === state)
        && (!kind || kind.value === 'all' || kind.value === rowKind)
        && (!condition || condition.value === 'all' || conditions.includes(condition.value));
      const updateItems = results ? matchingUpdates(updates, selected ? query : '') : null;
      const hasUpdates = updateItems?.childElementCount > 0;
      const matchesQuery = !query || hasUpdates || fields.some(text => text.includes(query));
      row.hidden = !selected || !matchesQuery;
      if (results) {
        results.replaceChildren(updateItems);
        results.hidden = !hasUpdates;
      }
      if (!row.hidden) matches++;
    }
    count.textContent = matches;
    empty.hidden = matches !== 0;
    clear.disabled = search.value === '' && status.value === 'all'
      && (!kind || kind.value === 'all') && (!condition || condition.value === 'all');
  }

  function reset() {
    search.value = '';
    status.value = 'all';
    if (kind) kind.value = 'all';
    if (condition) condition.value = 'all';
    filter();
  }

  function restore() {
    const returnTo = history.state?.healthList;
    if (!returnTo) return;
    for (const [key, field] of Object.entries({ status, kind, condition })) {
      if (!field) continue;
      const value = returnTo[key];
      if ([...field.options].some(option => option.value === value)) field.value = value;
    }
    filter();
    const row = returnTo.row && document.getElementById(returnTo.row);
    if (row) requestAnimationFrame(() => {
      if (row.hidden) return;
      row.focus({ preventScroll: true });
      row.scrollIntoView({ block: 'center' });
    });
  }
  function remember(row) {
    const healthList = { row, status: status.value, kind: kind?.value, condition: condition?.value };
    history.replaceState({ ...history.state, healthList }, '');
  }
  function changeFilter() {
    filter();
    if (history.state?.healthList) remember(null);
  }
  document.addEventListener('click', event => {
    const link = event.target.closest('li[id^="event-"] a[href]');
    if (!link || !link.pathname.startsWith(location.pathname + '/') ||
        event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    remember(link.closest('li[id]').id);
  }, { signal });
  search.addEventListener('input', filter);
  status.addEventListener('change', changeFilter);
  kind?.addEventListener('change', changeFilter);
  condition?.addEventListener('change', changeFilter);
  clear.addEventListener('click', () => {
    if (panel.dataset.healthServerFiltered === "true") {
      window.location.assign(panel.dataset.healthResetUrl);
      return;
    }
    reset();
    history.replaceState({ ...history.state, healthList: null }, '');
    search.focus();
  });
  window.addEventListener('hashchange', () => {
    const target = document.querySelector('li:target');
    if (target?.hidden) {
      reset();
      target.scrollIntoView();
    }
  }, { signal });
  window.addEventListener('pagehide', () => {
    search.value = '';
    filter();
    panel.hidden = true;
    for (const { row } of rows) row.hidden = true;
  }, { signal });
  window.addEventListener('pageshow', event => {
    if (event.persisted) window.location.reload();
    else requestAnimationFrame(restore);
  }, { signal });
  filter();
  panel.hidden = false;
}
