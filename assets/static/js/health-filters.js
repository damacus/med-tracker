(() => {
  const panel = document.querySelector('[data-health-filters]');
  if (!panel) {
    const focusUpdate = () => {
      const update = document.querySelector('[data-health-update]:target');
      if (!update) return;
      update.focus({ preventScroll: true });
      update.scrollIntoView();
    };
    window.addEventListener('hashchange', focusUpdate);
    focusUpdate();
    return;
  }

  const search = panel.querySelector('[data-health-search]');
  const status = panel.querySelector('[data-health-status]');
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
    for (const { row, state, fields, results, updates } of rows) {
      const selected = status.value === 'all' || status.value === state;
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
    clear.disabled = search.value === '' && status.value === 'all';
  }

  function reset() {
    search.value = '';
    status.value = 'all';
    filter();
  }

  search.addEventListener('input', filter);
  status.addEventListener('change', filter);
  clear.addEventListener('click', () => {
    reset();
    search.focus();
  });
  window.addEventListener('hashchange', () => {
    const target = document.querySelector('li:target');
    if (target?.hidden) {
      reset();
      target.scrollIntoView();
    }
  });
  window.addEventListener('pagehide', () => {
    reset();
    panel.hidden = true;
    for (const { row } of rows) row.hidden = true;
  });
  window.addEventListener('pageshow', event => {
    if (event.persisted) window.location.reload();
  });
  reset();
  panel.hidden = false;
})();
