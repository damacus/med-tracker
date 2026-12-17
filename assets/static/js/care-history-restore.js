(() => {
  const content = document.querySelector('[data-private-care-history]');
  if (!content) return;
  const template = document.querySelector('template[data-private-care-template]');
  const check = template ? new AbortController() : null;
  let suspended = false;
  let headerSize;

  function positionHeading() {
    const header = document.querySelector('.app-household .shell-header');
    if (!header) return;
    const measure = () => content.style.setProperty('--timeline-shell-height', header.getBoundingClientRect().height + 'px');
    measure();
    if (typeof ResizeObserver === 'function') {
      headerSize = new ResizeObserver(measure);
      headerSize.observe(header);
    }
  }

  function rememberFocus(row) {
    if (row?.hasAttribute('data-timeline-row') && content.contains(row)) {
      history.replaceState({ ...history.state, timelineRow: row.id }, '');
    }
  }

  function restoreFocus() {
    const rowId = location.hash.slice(1) || history.state?.timelineRow;
    const row = rowId && document.getElementById(rowId);
    if (row?.hasAttribute('data-timeline-row') && content.contains(row)) {
      row.scrollIntoView({ block: 'nearest' });
      row.focus({ preventScroll: true });
    } else if (rowId) {
      document.getElementById('timeline-heading')?.focus();
    }
  }

  content.addEventListener('click', event => {
    if (!event.defaultPrevented && event.button === 0 && !event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey) {
      rememberFocus(event.target.closest?.('[data-timeline-row]'));
    }
  });
  content.addEventListener('submit', event => {
    if (!event.defaultPrevented) content.querySelector('[data-timeline-results]')?.replaceChildren();
  });
  content.addEventListener('input', event => {
    if (event.target.hasAttribute('data-timeline-from')) {
      content.querySelector('[data-timeline-to]').min = event.target.value;
    }
  });
  function suspend() {
    suspended = true;
    check?.abort();
    headerSize?.disconnect();
    try {
      rememberFocus(document.activeElement);
    } finally {
      template?.content.replaceChildren();
      content.replaceChildren();
    }
  }
  window.addEventListener('pagehide', suspend);
  window.addEventListener('pageshow', event => {
    if (event.persisted) location.reload();
  });
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'hidden') suspend();
    else if (suspended) location.reload();
  });

  if (!template) return;
  if (document.visibilityState === 'hidden') {
    suspend();
    return;
  }
  function unavailable() {
    template.content.replaceChildren();
    const message = document.getElementById('timeline-unavailable');
    if (message) message.hidden = false;
  }
  fetch(content.dataset.timelineCheck, {
    cache: 'no-store',
    redirect: 'error',
    signal: check.signal,
    headers: { 'x-medtracker-timeline-state': content.dataset.timelineState },
  }).then(response => {
    if (suspended) return;
    if (response.status === 204) {
      if (content.dataset.timelineUrl) history.replaceState(history.state, '', content.dataset.timelineUrl + location.hash);
      content.replaceChildren(template.content.cloneNode(true));
      template.content.replaceChildren();
      template.remove();
      positionHeading();
      restoreFocus();
    } else if (response.status === 409) {
      template.content.replaceChildren();
      location.reload();
    } else {
      unavailable();
    }
  }).catch(() => {
    if (!suspended) unavailable();
  });
})();
