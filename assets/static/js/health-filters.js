(() => {
  const panel = document.querySelector('[data-health-filters]');
  if (!panel) return;

  const search = panel.querySelector('[data-health-search]');
  const status = panel.querySelector('[data-health-status]');
  const clear = panel.querySelector('[data-health-clear]');
  const empty = panel.querySelector('[data-health-empty]');
  const count = panel.querySelector('[data-health-count]');
  const normalise = text => text.normalize().trim().replace(/\s+/g, ' ').toLocaleLowerCase(document.documentElement.lang || 'en');
  const rows = Array.from(document.querySelectorAll('[data-health-state]'), details => ({
    row: details.closest('li'),
    state: details.dataset.healthState,
    fields: Array.from(details.querySelectorAll('h2, [data-health-text]'), field => normalise(field.textContent)),
  }));

  function filter() {
    const query = normalise(search.value);
    let matches = 0;
    for (const { row, state, fields } of rows) {
      const selected = status.value === 'all' || status.value === state;
      row.hidden = !selected || !fields.some(text => text.includes(query));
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
  reset();
  panel.hidden = false;
})();
