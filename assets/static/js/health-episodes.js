(() => {
  for (const form of document.querySelectorAll('[data-dose-form]')) {
    const select = form.querySelector('select');
    const summary = form.querySelector('output');
    const showSelection = () => {
      summary.textContent = select.selectedOptions[0]?.textContent ?? '';
    };
    select.addEventListener('change', showSelection);
    window.addEventListener('pageshow', showSelection);
    showSelection();
  }
  for (const form of document.querySelectorAll('[data-entry-form]')) {
    const select = form.querySelector('[data-entry-kind-select]');
    if (!select) continue;
    const sections = Array.from(form.querySelectorAll('[data-entry-section]'));
    const sync = () => {
      const kind = select.value;
      for (const section of sections) {
        const expected = section.dataset.entrySection;
        section.disabled = expected !== kind;
        section.hidden = section.disabled;
      }
    };
    select.addEventListener('change', sync);
    sync();
  }
})();
