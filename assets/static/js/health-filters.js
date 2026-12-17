(() => {
  const panel = document.querySelector('[data-health-filters]');
  if (!panel) return;

  const search = panel.querySelector('[data-health-search]');
  const status = panel.querySelector('[data-health-status]');
  const kind = panel.querySelector('[data-health-kind]');
  const condition = panel.querySelector('[data-health-condition]');
  const clear = panel.querySelector('[data-health-clear]');
  const empty = panel.querySelector('[data-health-empty]');
  const count = panel.querySelector('[data-health-count]');
  const normalise = text =>
    text
      .normalize()
      .trim()
      .replace(/\s+/g, ' ')
      .toLocaleLowerCase(document.documentElement.lang || 'en');

  const rows = Array.from(document.querySelectorAll('[data-health-state]'), details => {
    const conditionAttr = details.dataset.healthConditions || '';
    return {
      row: details.closest('li'),
      state: details.dataset.healthState || 'ongoing',
      kind: details.dataset.healthKind || '',
      conditions: conditionAttr ? conditionAttr.split(',').filter(Boolean) : [],
      fields: Array.from(details.querySelectorAll('h2, [data-health-text]'), field =>
        normalise(field.textContent)
      ),
    };
  });

  function filter() {
    const query = normalise(search.value);
    const selectedStatus = status ? status.value : 'all';
    const selectedKind = kind ? kind.value : 'all';
    const selectedCondition = condition ? condition.value : 'all';
    let matches = 0;

    for (const item of rows) {
      const statusMatch = selectedStatus === 'all' || selectedStatus === item.state;
      const kindMatch = selectedKind === 'all' || selectedKind === item.kind;
      const conditionMatch =
        selectedCondition === 'all' || item.conditions.includes(selectedCondition);
      const textMatch = query === '' || item.fields.some(text => text.includes(query));

      item.row.hidden = !(statusMatch && kindMatch && conditionMatch && textMatch);
      if (!item.row.hidden) matches++;
    }

    if (count) count.textContent = matches;
    if (empty) empty.hidden = matches !== 0;
    if (clear) {
      clear.disabled =
        search.value === '' &&
        selectedStatus === 'all' &&
        selectedKind === 'all' &&
        selectedCondition === 'all';
    }
  }

  function reset() {
    if (panel.dataset.healthServerFiltered === 'true' && panel.dataset.healthResetUrl) {
      window.location.assign(panel.dataset.healthResetUrl);
      return;
    }
    search.value = '';
    if (status) status.value = 'all';
    if (kind) kind.value = 'all';
    if (condition) condition.value = 'all';
    filter();
  }

  search.addEventListener('input', filter);
  if (status) status.addEventListener('change', filter);
  if (kind) kind.addEventListener('change', filter);
  if (condition) condition.addEventListener('change', filter);
  if (clear) {
    clear.addEventListener('click', () => {
      reset();
      search.focus();
    });
  }
  window.addEventListener('hashchange', () => {
    const target = document.querySelector('li:target');
    if (target?.hidden) {
      reset();
      target.scrollIntoView();
    }
  });

  filter();
  panel.hidden = false;
})();
