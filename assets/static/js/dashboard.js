let selectDashboardPerson;
const dashboardDoseActions = 'a[data-dashboard-action], a[data-dashboard-skip]';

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
  if (!selector || (!selectDashboardPerson && option.dataset.personId !== selector.dataset.selectedPerson)) return;
  if (selectDashboardPerson && !selectDashboardPerson(option)) return;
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

function todayUrl(source = location.href) {
  const url = new URL(source);
  for (const key of ['record_medication_id', 'record_source_type', 'record_source_id', 'record_person_id', 'record_occurrence_key', 'record_occurrence_etag']) {
    url.searchParams.delete(key);
  }
  return url;
}

function retireDoseDialog(dialog) {
  if (dialog.open) dialog.close('recorded');
  dialog.remove();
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
    const destination = new URL(refresh);
    destination.hash = '';
    link.className = 'link';
    link.href = destination.href;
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

function dashboardView(page) {
  const root = page.querySelector('#dashboard');
  const selector = root?.querySelector('[data-dashboard-selector]');
  const options = selector?.querySelector('[data-dashboard-options]');
  const identity = selector?.querySelector('[data-dashboard-selected-identity]');
  const selected = selector?.dataset.selectedPerson;
  const content = root?.querySelector('[data-dashboard-dose-content]');
  const date = root?.querySelector('[data-dashboard-date]');
  const jump = root?.querySelector('[data-dashboard-next-dose-jump]');
  if (!root?.dataset.dashboardViewer || !options || !identity?.querySelector('strong') || !content || !date || !jump ||
      !selected || options.querySelector('a[aria-current="true"]')?.dataset.personId !== selected) return;
  return {
    root, options, identity, selected, content, date, jump,
    dialog: root.querySelector('#record-dose-dialog')
  };
}

async function updatedDashboard(url, signal = AbortSignal.timeout(15000)) {
  const response = await fetch(url, {
    redirect: 'manual',
    cache: 'no-store',
    headers: { Accept: 'text/html' },
    signal,
  });
  if (dashboardAccessChanged(response)) return { navigate: true };
  if (!response.ok || !response.headers.get('content-type')?.includes('text/html')) return {};
  const page = new DOMParser().parseFromString(await response.text(), 'text/html');
  return { view: dashboardView(page) };
}

document.addEventListener('DOMContentLoaded', () => {
  const dashboard = document.querySelector('#dashboard');
  if (!dashboard) return;
  const jump = dashboard.querySelector('[data-dashboard-next-dose-jump]');
  jump?.addEventListener('click', event => {
    if (!ordinaryClick(event)) return;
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
    for (const action of dashboard.querySelectorAll(dashboardDoseActions)) {
      action.removeAttribute('href');
      action.setAttribute('aria-disabled', 'true');
      action.classList.add('btn-disabled');
    }
  }

  const selector = dashboard.querySelector('[data-dashboard-selector]');
  const summary = selector?.querySelector('summary');
  selector?.addEventListener('toggle', () => {
    const options = selector.querySelector('[data-dashboard-options]');
    if (options) options.inert = !selector.open;
    if (selector.open) measureSelectorMenu(selector);
  });
  const sizeOpenSelector = () => { if (selector?.open) measureSelectorMenu(selector); };
  window.addEventListener('scroll', sizeOpenSelector, { passive: true });
  window.addEventListener('resize', sizeOpenSelector);
  window.visualViewport?.addEventListener('resize', sizeOpenSelector);
  const feedback = dashboard.querySelector('[data-dashboard-switch-feedback]');
  const switchStatus = feedback?.querySelector('[role="status"]');
  const retry = feedback?.querySelector('button');
  let confirmedUrl = todayUrl();
  const currentLink = selector?.querySelector('a[aria-current="true"]');
  if (currentLink && dashboard.dataset.dashboardPath !== confirmedUrl.pathname) {
    confirmedUrl = new URL(currentLink.href);
    history.replaceState(history.state, '', confirmedUrl);
  }
  let latestSwitch;
  let failedSwitch;
  let confirmedIndex;
  let historyMove;
  let rejectedPerson;
  let saving = false;
  let writeAttempted = false;
  let retired = false;
  let unconfirmedDose;

  function showUnconfirmedDose(previousView = false) {
    const message = previousView ? dashboard.dataset.previousDoseUnconfirmed : dashboard.dataset.doseUnconfirmed;
    const label = previousView ? dashboard.dataset.refreshPrevious : dashboard.dataset.refreshToday;
    fallback.classList.add('dashboard-dose-fallback-inline');
    fallback.replaceChildren(doseNotice(message, unconfirmedDose, label, true));
  }

  function reportSwitch(message = '', visible = false, failed = false) {
    if (!switchStatus || !retry) return;
    if (!failed && document.activeElement === retry) summary.focus({ preventScroll: true });
    switchStatus.classList.toggle('sr-only', !visible);
    switchStatus.textContent = message;
    retry.hidden = !failed;
  }

  function pauseDashboardActions(paused) {
    const content = dashboard.querySelector('[data-dashboard-dose-content]');
    if (paused && (document.activeElement?.closest(dashboardDoseActions) || jump?.contains(document.activeElement))) {
      summary.focus({ preventScroll: true });
    }
    if (!paused) content.hidden = false;
    if (paused) content.setAttribute('aria-busy', 'true');
    else content.removeAttribute('aria-busy');
    for (const action of content.querySelectorAll(dashboardDoseActions)) action.inert = paused;
    if (jump) jump.inert = paused;
  }

  function accessChanged(view) {
    return view && (view.root.dataset.dashboardViewer !== dashboard.dataset.dashboardViewer ||
      view.root.dataset.dashboardPath !== dashboard.dataset.dashboardPath);
  }

  function sameView(view, url, person = url.searchParams.get('dashboard_person_id')) {
    const grouping = url.searchParams.get('dashboard_grouping') === 'time' ? 'time' : 'person';
    return view && (!person || view.selected === person) && view.root.dataset.dashboardGrouping === grouping;
  }

  function replaceDashboard(view) {
    const current = dashboard.querySelector('[data-dashboard-dose-content]');
    const disclosureState = new Map([...current.querySelectorAll('[data-dashboard-disclosure]')]
      .map(panel => [panel.dataset.dashboardDisclosure, panel.open]));
    for (const panel of view.content.querySelectorAll('[data-dashboard-disclosure]')) {
      if (disclosureState.has(panel.dataset.dashboardDisclosure)) {
        panel.open = disclosureState.get(panel.dataset.dashboardDisclosure);
      } else if (panel.hasAttribute('data-dashboard-responsive-panel')) {
        panel.open = desktop.matches;
      }
    }
    const scroll = { left: window.scrollX, top: window.scrollY, behavior: 'instant' };
    const options = selector.querySelector('[data-dashboard-options]');
    const restoreFocus = current.contains(document.activeElement) || options.contains(document.activeElement);
    view.options.inert = !selector.open;
    selector.querySelector('[data-dashboard-selected-identity]').replaceWith(view.identity);
    options.replaceWith(view.options);
    selector.dataset.selectedPerson = view.selected;
    dashboard.dataset.dashboardGrouping = view.root.dataset.dashboardGrouping;
    dashboard.querySelector('[data-dashboard-date]').textContent = view.date.textContent;
    current.replaceWith(view.content);
    jump?.replaceChildren(...view.jump.childNodes);
    if (view.content.querySelector('[data-dashboard-next-action]')) dashboard.dataset.dashboardHasTray = 'true';
    else delete dashboard.dataset.dashboardHasTray;
    if (unconfirmedDose) blockStaleDoseActions();
    watchTray();
    if (restoreFocus) summary.focus({ preventScroll: true });
    window.scrollTo(scroll);
  }

  function navigateDashboard(url, replace = false) {
    retired = true;
    latestSwitch?.controller.abort();
    dashboard.hidden = true;
    const destination = new URL(url);
    destination.hash = '';
    if (replace) location.replace(destination.href);
    else location.assign(destination.href);
  }

  function historyIndex() {
    return window.navigation?.currentEntry?.index ?? history.state?.dashboardIndex;
  }

  function moveInHistory(index, failure) {
    const distance = index - historyIndex();
    if (!Number.isSafeInteger(distance) || !distance) return false;
    historyMove = { failure };
    pauseDashboardActions(true);
    reportSwitch(feedback.dataset.switching, true);
    history.go(distance);
    return true;
  }

  function showSwitchFailure(intent) {
    failedSwitch = intent;
    const mismatched = todayUrl().search !== confirmedUrl.search;
    if (mismatched) dashboard.querySelector('[data-dashboard-dose-content]').hidden = true;
    pauseDashboardActions(mismatched);
    reportSwitch(feedback.dataset.failed, true, true);
  }

  async function runSwitch(intent) {
    if (saving || retired) return;
    const dialog = dashboard.querySelector('#record-dose-dialog');
    if (dialog) {
      if (unconfirmedDose) showUnconfirmedDose();
      retireDoseDialog(dialog);
    }
    const result = await updatedDashboard(intent.url, AbortSignal.any([
      intent.controller.signal, AbortSignal.timeout(15000),
    ])).catch(() => ({}));
    if (retired || latestSwitch !== intent) return;
    if (result.navigate || accessChanged(result.view)) {
      navigateDashboard(intent.url, intent.replace);
      return;
    }
    if (!sameView(result.view, intent.url) || result.view.dialog) {
      latestSwitch = undefined;
      if (todayUrl().search !== confirmedUrl.search && moveInHistory(confirmedIndex, intent)) return;
      showSwitchFailure(intent);
      return;
    }
    if (intent.replace) history.replaceState(history.state, '', intent.url);
    else history.pushState({ ...history.state, dashboardIndex: (historyIndex() ?? 0) + 1 }, '', intent.url);
    confirmedIndex = historyIndex();
    confirmedUrl = intent.url;
    replaceDashboard(result.view);
    dashboard.querySelector('[data-dashboard-dose-announcement]').textContent = '';
    fallback.replaceChildren();
    if (unconfirmedDose) showUnconfirmedDose(unconfirmedDose.search !== confirmedUrl.search);
    else if (rejectedPerson) {
      const message = rejectedPerson === result.view.selected ? dashboard.dataset.doseRejected : dashboard.dataset.previousDoseRejected;
      fallback.append(doseNotice(message, null, null, true));
      rejectedPerson = undefined;
    }
    latestSwitch = undefined;
    pauseDashboardActions(false);
    reportSwitch(feedback.dataset.shown.replace('%{name}', () => result.view.identity.querySelector('strong').textContent));
  }

  function requestSwitch(url, traverse = false) {
    if (retired) return;
    if (historyMove) {
      historyMove.choice = url;
      return;
    }
    latestSwitch?.controller.abort();
    failedSwitch = undefined;
    const person = url.searchParams.get('dashboard_person_id');
    const grouping = url.searchParams.get('dashboard_grouping') === 'time' ? 'time' : 'person';
    const unchanged = traverse
      ? url.search === confirmedUrl.search && !saving
      : person === selector.dataset.selectedPerson && grouping === dashboard.dataset.dashboardGrouping;
    if (unchanged) {
      const wasSwitching = !!latestSwitch;
      latestSwitch = undefined;
      if (traverse) {
        if (url.hash !== confirmedUrl.hash && historyIndex() == null && Number.isSafeInteger(confirmedIndex)) {
          history.replaceState({ ...history.state, dashboardIndex: confirmedIndex + 1 }, '');
        }
        confirmedUrl = url;
        confirmedIndex = historyIndex();
      } else if (todayUrl().search !== confirmedUrl.search) {
        if (moveInHistory(confirmedIndex)) return;
        showSwitchFailure({ url: todayUrl(), replace: true });
        return;
      }
      pauseDashboardActions(false);
      reportSwitch(wasSwitching ? feedback.dataset.shown.replace('%{name}', () => summary.querySelector('strong').textContent) : '');
      return;
    }
    const intent = { url, replace: traverse, index: historyIndex(), controller: new AbortController() };
    latestSwitch = intent;
    pauseDashboardActions(true);
    reportSwitch(feedback.dataset.switching, true);
    void runSwitch(intent);
  }

  if (selector && summary && feedback && retry && typeof AbortSignal.any === 'function') {
    if (historyIndex() == null) history.replaceState({ ...history.state, dashboardIndex: 0 }, '');
    confirmedIndex = historyIndex();
    setSelectorOpen(selector, selector.open);
    selectDashboardPerson = option => {
      const url = new URL(option.href);
      if (url.origin !== confirmedUrl.origin || url.pathname !== confirmedUrl.pathname) return false;
      requestSwitch(url);
      return true;
    };
    retry.addEventListener('click', () => {
      if (!failedSwitch || historyMove) return;
      if (failedSwitch.replace && moveInHistory(failedSwitch.index)) return;
      requestSwitch(failedSwitch.url, failedSwitch.replace);
    });
    window.addEventListener('popstate', () => {
      const url = todayUrl();
      const move = historyMove;
      historyMove = undefined;
      if (url.pathname !== confirmedUrl.pathname) return;
      if (move?.choice) requestSwitch(move.choice);
      else if (move?.failure && url.href === confirmedUrl.href && historyIndex() === confirmedIndex) showSwitchFailure(move.failure);
      else requestSwitch(url, true);
    });
    window.addEventListener('pagehide', event => {
      retired = true;
      latestSwitch?.controller.abort();
      if (event.persisted) dashboard.hidden = true;
    });
    window.addEventListener('pageshow', event => {
      if (!event.persisted) return;
      const restored = writeAttempted ? todayUrl() : new URL(location.href);
      navigateDashboard(restored.pathname === confirmedUrl.pathname ? restored : confirmedUrl, true);
    });
  }

  document.addEventListener('submit', async event => {
    const form = event.target.closest('#record-dose-dialog form[data-dose-form]');
    if (!form || !dashboard.contains(form) || event.defaultPrevented) return;
    event.preventDefault();
    const button = form.querySelector('button[type=submit]');
    if (retired || saving || latestSwitch || historyMove || unconfirmedDose || button.disabled || button.hidden) return;
    const submittedFrom = new URL(location.href);
    const selectionKeys = ['dashboard_person_id', 'dashboard_grouping'];
    if (submittedFrom.pathname !== confirmedUrl.pathname ||
        selectionKeys.some(key => submittedFrom.searchParams.get(key) !== confirmedUrl.searchParams.get(key))) return;
    const url = todayUrl(submittedFrom);
    saving = true;
    writeAttempted = true;
    rejectedPerson = undefined;
    button.disabled = true;
    form.setAttribute('aria-busy', 'true');
    const dialog = form.closest('dialog');
    const pending = dialog.querySelector('[data-dashboard-dose-saving]');
    pending.textContent = dashboard.dataset.doseSaving;
    const closers = [...dialog.querySelectorAll('[data-dialog-close]:not(:disabled)')];
    for (const closer of closers) closer.disabled = true;
    const preventDismissal = event => event.preventDefault();
    dialog.addEventListener('cancel', preventDismissal);
    const announcement = dashboard.querySelector('[data-dashboard-dose-announcement]');
    fallback.classList.remove('dashboard-dose-fallback-inline');
    fallback.replaceChildren();
    announcement.textContent = '';
    let committed;

    function finishRecording() {
      retireDoseDialog(dialog);
      if (!latestSwitch && location.href === submittedFrom.href) {
        confirmedUrl = url;
        history.replaceState(history.state, '', url);
      }
    }

    try {
      const response = await fetch(form.action, {
        method: 'POST',
        body: new URLSearchParams(new FormData(form)),
        redirect: 'manual',
        signal: AbortSignal.timeout(15000),
        headers: { Accept: 'text/html', 'X-MedTracker-Dashboard-Dose': '1' },
      });

      if (retired) return;
      if (dashboardAccessChanged(response)) {
        navigateDashboard(latestSwitch?.url || url, latestSwitch?.replace);
        return;
      }
      const receipt = response.headers.get('x-medtracker-dose-recorded');
      if (response.status !== 204 || !receipt) {
        if (!response.ok && response.headers.get('content-type')?.includes('text/html')) {
          const page = new DOMParser().parseFromString(await response.text(), 'text/html');
          if (retired) return;
          const view = dashboardView(page);
          if (accessChanged(view)) {
            navigateDashboard(latestSwitch?.url || url, latestSwitch?.replace);
            return;
          }
          const rejected = sameView(view, url, selector.dataset.selectedPerson) &&
            view.dialog?.hasAttribute('data-dashboard-dose-rejected') && view.dialog;
          if (rejected) {
            if (latestSwitch) {
              rejectedPerson = selector.dataset.selectedPerson;
              fallback.classList.add('dashboard-dose-fallback-inline');
              fallback.append(doseNotice(dashboard.dataset.doseRejected, null, null, true));
              return;
            }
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
        throw new Error('Dashboard dose outcome unconfirmed');
      }

      committed = receipt;
      const refresh = latestSwitch ? {} : await updatedDashboard(url).catch(() => ({}));
      if (retired) return;
      if (!latestSwitch && (refresh.navigate || accessChanged(refresh.view))) {
        navigateDashboard(url);
        return;
      }
      const view = !latestSwitch && sameView(refresh.view, url, selector.dataset.selectedPerson) && !refresh.view.dialog
        ? refresh.view : null;
      const current = dashboard.querySelector('[data-dashboard-dose-content]');
      const focusNotice = !latestSwitch && (dialog.open || current.contains(document.activeElement));
      const scroll = { left: window.scrollX, top: window.scrollY, behavior: 'instant' };
      finishRecording();

      const notice = doseNotice(
        view ? dashboard.dataset.doseRecorded : dashboard.dataset.doseRefreshRequired,
        view ? null : url,
        dashboard.dataset.refreshToday,
      );
      if (!view) blockStaleDoseActions();
      if (view) {
        replaceDashboard(view);
        const row = [...view.content.querySelectorAll('[data-medication-take-id]')]
          .find(element => element.dataset.medicationTakeId === committed);
        row?.querySelector('.dashboard-row-content').append(notice);
      }
      window.scrollTo(scroll);
      if (!notice.isConnected || !fullyVisibleAboveTray(notice, dashboard, header, dock)) fallback.append(notice);
      window.scrollTo(scroll);
      if (focusNotice) notice.focus({ preventScroll: true });
      else {
        fallback.classList.add('dashboard-dose-fallback-inline');
        announcement.textContent = view ? dashboard.dataset.doseRecorded : dashboard.dataset.doseRefreshRequired;
      }
    } catch {
      if (retired) return;
      blockStaleDoseActions();
      if (committed) {
        finishRecording();
        const notice = doseNotice(dashboard.dataset.doseRefreshRequired, url, dashboard.dataset.refreshToday);
        fallback.replaceChildren(notice);
        if (!latestSwitch) notice.focus({ preventScroll: true });
        return;
      }
      unconfirmedDose = url;
      button.setAttribute('hidden', '');
      const notice = doseNotice(dashboard.dataset.doseUnconfirmed, url, dashboard.dataset.refreshToday, true);
      if (dialog.open && !latestSwitch) {
        dialog.querySelector('.modal-box').prepend(notice);
        notice.focus();
        dialog.addEventListener('close', () => {
          if (!dialog.isConnected || retired) return;
          fallback.append(notice);
          notice.focus({ preventScroll: true });
        }, { once: true });
      } else showUnconfirmedDose();
    } finally {
      dialog.removeEventListener('cancel', preventDismissal);
      for (const closer of closers) closer.disabled = false;
      pending.textContent = '';
      form.removeAttribute('aria-busy');
      saving = false;
      if (latestSwitch) void runSwitch(latestSwitch);
    }
  });
});
