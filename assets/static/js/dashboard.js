function closeAndRestoreFocus(disclosure) {
  disclosure.open = false;
  disclosure.querySelector('summary').focus();
}

document.addEventListener('click', event => {
  document.querySelectorAll('details[data-testid="dashboard-person-selector-disclosure"][open], details.dashboard-row-menu[open]').forEach(selector => {
    if (!selector.contains(event.target)) selector.open = false;
  });
  const option = event.target.closest('[data-person-id]');
  if (!option) return;
  const selector = option.closest("[data-dashboard-selector]");
  if (!selector || option.dataset.personId !== selector.dataset.selectedPerson) return;
  if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey || (event.button != null && event.button !== 0)) return;
  event.preventDefault();
  closeAndRestoreFocus(selector);
});

document.addEventListener('keydown', event => {
  const disclosure = event.target.closest('details[data-testid="dashboard-person-selector-disclosure"], details.dashboard-row-menu');
  if (event.key === 'Escape' && disclosure?.open) {
    event.preventDefault();
    closeAndRestoreFocus(disclosure);
    return;
  }
  const selector = event.target.closest('details[data-testid="dashboard-person-selector-disclosure"]');
  const option = event.target.closest('[data-person-id]');
  if (!selector) return;
  if (!option && event.key === 'ArrowDown' && !event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey
      && event.target === selector.querySelector('summary')) {
    event.preventDefault();
    selector.open = true;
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
  const selector = event.target.closest('details[data-testid="dashboard-person-selector-disclosure"], details.dashboard-row-menu');
  if (selector?.open && !selector.contains(event.relatedTarget)) selector.open = false;
});

function todayUrl() {
  const url = new URL(location.href);
  for (const key of ['record_medication_id', 'record_source_type', 'record_source_id', 'record_person_id', 'record_occurrence_key', 'record_occurrence_etag']) {
    url.searchParams.delete(key);
  }
  return url;
}

function closeRecordedDose(dialog, url) {
  if (dialog.open) dialog.close('recorded');
  dialog.remove();
  history.replaceState(history.state, '', url);
}

function doseNotice(message, refresh, refreshLabel, error = false) {
  const notice = document.createElement('div');
  notice.dataset.dashboardDoseNotice = '';
  notice.tabIndex = -1;
  notice.className = error ? 'alert alert-error alert-soft mt-3' : 'alert alert-success alert-soft';
  notice.setAttribute('role', error ? 'alert' : 'status');
  notice.textContent = message;
  if (refresh) {
    const link = document.createElement('a');
    link.className = 'link';
    link.href = refresh.href;
    link.textContent = refreshLabel;
    notice.append(' ', link);
  }
  return notice;
}

function fullyVisibleAboveTray(element, dashboard, header, dock) {
  const bounds = element.getBoundingClientRect();
  const overlay = dashboard.querySelector('.dashboard-next-action-backdrop');
  const tray = dashboard.querySelector('[data-dashboard-next-action]');
  const unobscuredBottom = [overlay, tray, dock].reduce((bottom, region) => {
    const rect = region?.getBoundingClientRect();
    return rect?.height ? Math.min(bottom, rect.top) : bottom;
  }, window.innerHeight);
  return bounds.top >= (header?.getBoundingClientRect().bottom ?? 0) && bounds.bottom <= unobscuredBottom;
}

function dashboardAccessChanged(response) {
  return [401, 403, 404].includes(response.status) || response.type === 'opaqueredirect';
}

async function updatedDashboard(url) {
  const response = await fetch(url, {
    redirect: 'manual',
    cache: 'no-store',
    headers: { Accept: 'text/html' },
    signal: AbortSignal.timeout(15000),
  });
  if (dashboardAccessChanged(response)) return { navigate: true };
  if (!response.ok) return {};
  const page = new DOMParser().parseFromString(await response.text(), 'text/html');
  return {
    content: page.querySelector('#dashboard [data-dashboard-dose-content]'),
    jump: page.querySelector('#dashboard [data-dashboard-next-dose-jump] a'),
  };
}

document.addEventListener('DOMContentLoaded', () => {
  const dashboard = document.querySelector('#dashboard');
  if (!dashboard) return;
  const jump = dashboard.querySelector('[data-dashboard-next-dose-jump]');
  jump?.addEventListener('click', event => {
    if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey || event.button !== 0) return;
    const dose = dashboard.querySelector('#dashboard-next-dose');
    if (!dose?.getClientRects().length) return;
    event.preventDefault();
    dose.focus({ preventScroll: true });
  });
  const desktop = window.matchMedia('(min-width: 1024px)');
  const arrangePanels = () => dashboard.querySelectorAll('[data-dashboard-responsive-panel]').forEach(panel => {
    if (!desktop.matches && panel.contains(document.activeElement)) return;
    panel.open = desktop.matches;
  });
  arrangePanels();
  desktop.addEventListener('change', arrangePanels);

  const header = document.querySelector('.shell-header');
  const dock = document.querySelector('[data-mobile-shortcuts]');
  let tray;
  const measure = () => {
    dashboard.style.setProperty('--dashboard-tray-height', Math.ceil(tray?.getBoundingClientRect().height ?? 0) + 'px');
    dashboard.style.setProperty('--dashboard-dock-height', Math.ceil(dock?.getBoundingClientRect().height ?? 0) + 'px');
    if (header) dashboard.style.setProperty('--dashboard-header-height', Math.ceil(header.getBoundingClientRect().height) + 'px');
  };
  const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(measure);
  function watchTray() {
    const current = dashboard.querySelector('[data-dashboard-next-action]');
    if (tray !== current) {
      if (tray) observer?.unobserve(tray);
      tray = current;
      if (tray) observer?.observe(tray);
    }
    measure();
  }
  if (dock) observer?.observe(dock);
  if (header) observer?.observe(header);
  watchTray();
  window.addEventListener('resize', measure);

  const fallback = dashboard.querySelector('[data-dashboard-dose-fallback]');
  fallback?.addEventListener('focusout', event => {
    if (!event.relatedTarget || fallback.contains(event.relatedTarget)) return;
    const notice = fallback.firstElementChild;
    if (notice?.querySelector('a')) fallback.classList.add('dashboard-dose-fallback-inline');
    else notice?.remove();
  });

  function blockStaleDoseActions() {
    for (const action of dashboard.querySelectorAll('a[data-dashboard-action][href]')) {
      action.removeAttribute('href');
      action.setAttribute('aria-disabled', 'true');
      action.classList.add('btn-disabled');
    }
  }

  let saving = false;
  document.addEventListener('submit', async event => {
    const form = event.target.closest('#record-dose-dialog form[data-dose-form]');
    if (!form || !dashboard.contains(form) || event.defaultPrevented) return;
    event.preventDefault();
    const button = form.querySelector('button[type=submit]');
    if (saving || button.disabled || button.hidden) return;
    saving = true;
    button.disabled = true;
    form.setAttribute('aria-busy', 'true');
    const dialog = form.closest('dialog');
    const pending = dialog.querySelector('[data-dashboard-dose-saving]');
    pending.textContent = dashboard.dataset.doseSaving;
    const closers = [...dialog.querySelectorAll('[data-dialog-close]:not(:disabled)')];
    for (const closer of closers) closer.disabled = true;
    const preventDismissal = event => event.preventDefault();
    dialog.addEventListener('cancel', preventDismissal);
    const url = todayUrl();
    const announcement = dashboard.querySelector('[data-dashboard-dose-announcement]');
    fallback.classList.remove('dashboard-dose-fallback-inline');
    fallback.replaceChildren();
    announcement.textContent = '';
    let committed;

    try {
      const response = await fetch(form.action, {
        method: 'POST',
        body: new URLSearchParams(new FormData(form)),
        redirect: 'manual',
        signal: AbortSignal.timeout(15000),
        headers: { Accept: 'text/html', 'X-MedTracker-Dashboard-Dose': '1' },
      });

      const receipt = response.headers.get('x-medtracker-dose-recorded');
      if (response.status !== 204 || !receipt) {
        if (!response.ok && response.headers.get('content-type')?.includes('text/html')) {
          const page = new DOMParser().parseFromString(await response.text(), 'text/html');
          const rejected = page.querySelector('#record-dose-dialog[data-dashboard-dose-rejected]');
          if (rejected) {
            dialog.replaceChildren(...rejected.childNodes);
            if (dialog.open) {
              const error = dialog.querySelector('[data-dialog-error-focus]') || dialog.querySelector('h2');
              if (error) {
                error.tabIndex = -1;
                error.focus();
              }
            }
            return;
          }
        }
        if (dashboardAccessChanged(response)) {
          blockStaleDoseActions();
          location.assign(url.href);
          return;
        }
        throw new Error('Dashboard dose outcome unconfirmed');
      }

      committed = receipt;
      const refresh = await updatedDashboard(url).catch(() => ({}));
      if (refresh.navigate) {
        blockStaleDoseActions();
        location.assign(url.href);
        return;
      }
      const updated = refresh.content;
      const current = dashboard.querySelector('[data-dashboard-dose-content]');
      const focusNotice = dialog.open || current.contains(document.activeElement);
      const scroll = { left: window.scrollX, top: window.scrollY, behavior: 'instant' };
      closeRecordedDose(dialog, url);

      const notice = doseNotice(
        updated ? dashboard.dataset.doseRecorded : dashboard.dataset.doseRefreshRequired,
        updated ? null : url,
        dashboard.dataset.refreshToday,
      );
      if (!updated) blockStaleDoseActions();
      if (updated) {
        const disclosureState = new Map([...current.querySelectorAll('[data-dashboard-disclosure]')]
          .map(panel => [panel.dataset.dashboardDisclosure, panel.open]));
        for (const panel of updated.querySelectorAll('[data-dashboard-disclosure]')) {
          if (disclosureState.has(panel.dataset.dashboardDisclosure)) {
            panel.open = disclosureState.get(panel.dataset.dashboardDisclosure);
          } else if (panel.hasAttribute('data-dashboard-responsive-panel')) {
            panel.open = desktop.matches;
          }
        }
        current.replaceWith(updated);
        if (jump && !refresh.jump) jump.replaceChildren();
        else if (jump && !jump.firstElementChild) jump.append(refresh.jump);
        dashboard.toggleAttribute('data-dashboard-has-tray', !!updated.querySelector('[data-dashboard-next-action]'));
        watchTray();
        const row = [...updated.querySelectorAll('[data-medication-take-id]')]
          .find(element => element.dataset.medicationTakeId === committed);
        row?.querySelector('.dashboard-row-content').append(notice);
      }
      window.scrollTo(scroll);
      if (!notice.isConnected || !fullyVisibleAboveTray(notice, dashboard, header, dock)) fallback.append(notice);
      window.scrollTo(scroll);
      if (focusNotice) notice.focus({ preventScroll: true });
      else {
        fallback.classList.add('dashboard-dose-fallback-inline');
        announcement.textContent = updated ? dashboard.dataset.doseRecorded : dashboard.dataset.doseRefreshRequired;
      }
    } catch {
      blockStaleDoseActions();
      if (committed) {
        closeRecordedDose(dialog, url);
        const notice = doseNotice(dashboard.dataset.doseRefreshRequired, url, dashboard.dataset.refreshToday);
        fallback.replaceChildren(notice);
        notice.focus({ preventScroll: true });
        return;
      }
      button.setAttribute('hidden', '');
      const notice = doseNotice(dashboard.dataset.doseUnconfirmed, url, dashboard.dataset.refreshToday, true);
      if (dialog.open) {
        dialog.querySelector('.modal-box').prepend(notice);
        notice.focus();
        dialog.addEventListener('close', () => {
          fallback.append(notice);
          notice.focus({ preventScroll: true });
        }, { once: true });
      } else {
        fallback.classList.add('dashboard-dose-fallback-inline');
        fallback.append(notice);
      }
    } finally {
      dialog.removeEventListener('cancel', preventDismissal);
      for (const closer of closers) closer.disabled = false;
      pending.textContent = '';
      form.removeAttribute('aria-busy');
      saving = false;
    }
  });
});
