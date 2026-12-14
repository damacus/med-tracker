const personSelectionHandlers = new WeakMap();

function measureSelectorMenu(disclosure, reveal = false) {
  const viewport = window.visualViewport;
  const viewportBottom = viewport ? viewport.height + viewport.offsetTop : window.innerHeight;
  const available = () => viewportBottom - disclosure.getBoundingClientRect().bottom - 12;
  if (reveal && available() < 80) {
    disclosure.querySelector('summary').scrollIntoView({ block: 'center', behavior: 'instant' });
  }
  disclosure.style.setProperty('--dashboard-selector-space', Math.max(0, available()) + 'px');
}

function setSelectorOpen(disclosure, open) {
  disclosure.open = open;
  const options = disclosure.querySelector('[data-dashboard-options]');
  if (options) options.inert = !open;
  if (open && options) measureSelectorMenu(disclosure, true);
}

function closeAndRestoreFocus(disclosure) {
  disclosure.querySelector('summary').focus({ preventScroll: true });
  setSelectorOpen(disclosure, false);
}

function ordinaryClick(event) {
  return !event.defaultPrevented && !event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey &&
    (event.button == null || event.button === 0);
}

document.addEventListener('click', event => {
  document.querySelectorAll('details[data-testid="dashboard-person-selector-disclosure"][open]').forEach(selector => {
    if (!selector.contains(event.target)) setSelectorOpen(selector, false);
  });
  if (!ordinaryClick(event)) return;
  const summary = event.target.closest('[data-dashboard-selector] > summary');
  if (summary) {
    event.preventDefault();
    setSelectorOpen(summary.parentElement, !summary.parentElement.open);
    return;
  }
  const option = event.target.closest('[data-person-id]');
  if (!option) return;
  const selector = option.closest("[data-dashboard-selector]");
  if (!selector) return;
  const selectPerson = personSelectionHandlers.get(selector);
  if (selectPerson ? !selectPerson(option) : option.dataset.personId !== selector.dataset.selectedPerson) return;
  event.preventDefault();
  closeAndRestoreFocus(selector);
});

document.addEventListener('keydown', event => {
  const disclosure = event.target.closest('details[data-testid="dashboard-person-selector-disclosure"]');
  if (event.key === 'Escape' && disclosure?.open) {
    event.preventDefault();
    closeAndRestoreFocus(disclosure);
    return;
  }
  const selector = disclosure;
  const option = event.target.closest('[data-person-id]');
  if (!selector) return;
  if (!option && event.key === 'ArrowDown' && !event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey
      && event.target === selector.querySelector('summary')) {
    event.preventDefault();
    setSelectorOpen(selector, true);
    selector.querySelector('a[aria-current="true"]')?.focus();
    return;
  }
  if (!option || !['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
  event.preventDefault();
  const options = [...selector.querySelectorAll('a[data-person-id]')];
  const index = options.indexOf(option);
  const next = event.key === 'Home' ? 0 : event.key === 'End' ? options.length - 1 :
    (index + (['ArrowRight', 'ArrowDown'].includes(event.key) ? 1 : -1) + options.length) % options.length;
  options[next].focus();
});

document.addEventListener('focusout', event => {
  const selector = event.target.closest('details[data-testid="dashboard-person-selector-disclosure"]');
  if (selector?.open && !selector.contains(event.relatedTarget)) setSelectorOpen(selector, false);
});

function observePersonSelector(selector) {
  if (!selector) return;
  selector.addEventListener('toggle', () => {
    const options = selector.querySelector('[data-dashboard-options]');
    if (options) options.inert = !selector.open;
    if (selector.open) measureSelectorMenu(selector);
  });
  const sizeOpenSelector = () => { if (selector.open) measureSelectorMenu(selector); };
  window.addEventListener('scroll', sizeOpenSelector, { passive: true });
  window.addEventListener('resize', sizeOpenSelector);
  window.visualViewport?.addEventListener('resize', sizeOpenSelector);
}
