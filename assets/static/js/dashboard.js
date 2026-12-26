const dashboardDoseActions = '[data-dashboard-action], a[data-dashboard-skip]';

function retireDoseDialog(dialog) {
  if (dialog.open) dialog.close('recorded');
  dialog.remove();
}

function doseNotice(message, refresh, refreshLabel, error = false) {
  const notice = document.createElement('div');
  notice.dataset.dashboardDoseNotice = '';
  notice.tabIndex = -1;
  if (error) notice.className = 'alert alert-error alert-soft mt-3';
  else if (refresh) notice.className = 'alert alert-success alert-soft';
  else notice.className = 'w-fit text-sm font-medium';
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

function dashboardScrollOffset(element, dashboard, header, dock) {
  const bounds = element.getBoundingClientRect();
  const overlay = dashboard.querySelector('.dashboard-next-action-backdrop');
  const tray = dashboard.querySelector('[data-dashboard-has-tray="true"] [data-dashboard-next-action]');
  const bottom = [overlay, tray, dock].reduce((bottom, region) => {
    const rect = region?.getBoundingClientRect();
    return rect?.height ? Math.min(bottom, rect.top) : bottom;
  }, window.innerHeight) - 4;
  const top = (header?.getBoundingClientRect().bottom ?? 0) + 4;
  return Math.min(bounds.top - top, Math.max(0, bounds.bottom - bottom));
}

function focusDoseNotice(notice, dashboard, header, dock) {
  const offset = dashboardScrollOffset(notice, dashboard, header, dock);
  if (offset) window.scrollBy({ top: offset, behavior: 'instant' });
  notice.focus({ preventScroll: true });
}

function dashboardAccessChanged(response) {
  return [401, 403, 404].includes(response.status) || response.type === 'opaqueredirect';
}

function doseActionUrl(action) {
  return action.dataset.doseFormUrl || action.href;
}

function affectedDoseAction(action, medicine, stock, base, skippedKey) {
  const target = action.dataset.doseFormUrl;
  if (skippedKey) return target
    ? new URL(target, base).searchParams.get('record_occurrence_key') === skippedKey
    : action.closest('[data-occurrence-key]')?.dataset.occurrenceKey === skippedKey;
  return !target || new URL(target, base).searchParams.get('record_medication_id') === medicine ||
    !!action.dataset.doseStock?.split(',').includes(stock);
}

function fadeOutgoingNextDose(current, next, occurrence) {
  if (!occurrence || current?.dataset.occurrenceKey !== occurrence ||
      current.dataset.rowId === next?.dataset.rowId || !current.getClientRects().length ||
      window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  return current.animate([{ opacity: 1 }, { opacity: 0 }], {
    duration: 180, easing: 'ease-in', fill: 'forwards',
  });
}

function dashboardView(page, doseUpdate = false) {
  const root = page.querySelector('#dashboard');
  const selector = root?.querySelector('[data-dashboard-selector]');
  const options = selector?.querySelector('[data-dashboard-options]');
  const identity = selector?.querySelector('[data-dashboard-selected-identity]');
  const selected = doseUpdate ? root?.querySelector('[data-dashboard-selected]')?.dataset.dashboardSelected : selector?.dataset.selectedPerson;
  const content = root?.querySelector('[data-dashboard-dose-content]');
  const date = root?.querySelector('[data-dashboard-date]');
  const jump = root?.querySelector('[data-dashboard-next-dose-jump]');
  if (!root?.dataset.dashboardViewer || !content || !date || !jump || !selected) return;
  if (!doseUpdate && (!options || !identity?.querySelector('strong') ||
      options.querySelector('a[aria-current="true"]')?.dataset.personId !== selected)) return;
  return {
    root, options, identity, selected, content, date, jump,
    dialog: root.querySelector('#record-dose-dialog')
  };
}

async function streamedDoseUpdate(response) {
  const html = await response.text().catch(() => '');
  const page = new DOMParser().parseFromString(html, 'text/html');
  if (page.querySelector('[data-dashboard-access-changed]')) return { navigate: true };
  return { view: dashboardView(page, true) };
}

async function updatedDashboard(url, signal = AbortSignal.timeout(15000)) {
  const response = await fetch(url, {
    redirect: 'manual',
    cache: 'no-store',
    headers: { Accept: 'text/html', 'X-MedTracker-Dashboard-Fragment': '1' },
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
  let inlineDose = false;
  const nextRow = () => dashboard.querySelector('.dashboard-tray-duplicate')?.closest('[data-dashboard-task]');
  jump?.addEventListener('click', event => {
    if (!ordinaryClick(event)) return;
    const dose = inlineDose ? nextRow()?.querySelector('h3 a') : dashboard.querySelector('#dashboard-next-dose');
    if (!dose?.getClientRects().length) return;
    event.preventDefault();
    dose.focus({ preventScroll: true });
    if (inlineDose) dose.scrollIntoView({ block: 'start', behavior: 'instant' });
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
    dashboard.style.setProperty('--dashboard-dock-height', Math.ceil(dock?.getBoundingClientRect().height ?? 0) + 'px');
    if (header) dashboard.style.setProperty('--dashboard-header-height', Math.ceil(header.getBoundingClientRect().height) + 'px');
    const content = dashboard.querySelector('[data-dashboard-next-action] .dashboard-row-content');
    const overflow = !!content && content.scrollHeight > content.clientHeight;
    const height = overflow ? 0 : Math.ceil(tray?.getBoundingClientRect().height ?? 0);
    dashboard.style.setProperty('--dashboard-tray-height', height + 'px');
    const active = document.activeElement;
    if (tray) dashboard.dataset.dashboardHasTray = String(!overflow);
    else delete dashboard.dataset.dashboardHasTray;
    if (inlineDose === overflow) return;
    inlineDose = overflow;
    const row = nextRow();
    const source = inlineDose ? tray : row?.querySelector('.dashboard-tray-duplicate');
    if (!source?.contains(active)) return;
    const selector = active.matches('[data-dashboard-action]') ? '[data-dashboard-action]'
      : active.matches('[data-dashboard-skip]') ? '[data-dashboard-skip]' : 'h3 a';
    (inlineDose ? row : tray)?.querySelector(selector)?.focus();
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
      if (action.matches('[data-dashboard-action]')) action.disabled = true;
      action.removeAttribute('href');
      action.setAttribute('aria-disabled', 'true');
      action.classList.add('btn-disabled');
    }
  }

  const selector = dashboard.querySelector('[data-dashboard-selector]');
  const summary = selector?.querySelector('summary');
  observePersonSelector(selector);
  const feedback = dashboard.querySelector('[data-dashboard-switch-feedback]');
  const switchStatus = feedback?.querySelector('[role="status"]');
  const retry = feedback?.querySelector('button');
  let confirmedUrl = new URL(location.href);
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
  let saving;
  let updateVersion = 0;
  let staleAfterSave = false;
  let retired = false;
  let unconfirmedDose;
  let openingDose;

  function skipHeaders(key) {
    return {
      'X-MedTracker-Dashboard-Skip': key,
      'X-MedTracker-Dashboard-Viewer': dashboard.dataset.dashboardViewer,
    };
  }

  function cancelDoseFormRequest() {
    if (!openingDose) return;
    openingDose.controller.abort();
    openingDose.opener.removeAttribute('aria-busy');
    openingDose = undefined;
  }

  dashboard.addEventListener('click', async event => {
    const opener = event.target.closest(dashboardDoseActions);
    const skip = opener?.matches('a[data-dashboard-skip]');
    const key = skip && opener.closest('[data-occurrence-key]')?.dataset.occurrenceKey;
    if (skip) {
      if (!key || !ordinaryClick(event) || typeof AbortSignal.any !== 'function') return;
      event.preventDefault();
    }
    if (!opener || opener.disabled || opener.inert || saving || retired || latestSwitch || historyMove || unconfirmedDose) return;
    if (openingDose?.opener === opener) return;
    cancelDoseFormRequest();
    const request = { opener, controller: new AbortController() };
    openingDose = request;
    opener.setAttribute('aria-busy', 'true');
    fallback.replaceChildren();
    try {
      const response = await fetch(doseActionUrl(opener), {
        redirect: 'manual',
        cache: 'no-store',
        headers: { Accept: 'text/html', ...(skip && skipHeaders(key)) },
        signal: AbortSignal.any([request.controller.signal, AbortSignal.timeout(15000)]),
      });
      if (openingDose !== request || retired) return;
      if (dashboardAccessChanged(response)) {
        navigateDashboard(confirmedUrl, true);
        return;
      }
      if (!response.ok || !response.headers.get('content-type')?.includes('text/html')) throw new Error();
      const page = new DOMParser().parseFromString(await response.text(), 'text/html');
      const dialog = page.querySelector('dialog#record-dose-dialog');
      if (openingDose !== request || !request.opener.isConnected) return;
      if (skip) {
        if (dialog?.querySelector('form[data-outcome-action=not_taken] input[name=key]')?.value !== key) throw new Error();
      } else if (!dialog?.querySelector('form[data-dose-form]')) throw new Error();
      dashboard.append(dialog);
      dialog.addEventListener('close', () => {
        if (dialog.returnValue !== 'recorded' && dialog.isConnected && !retired) {
          if (unconfirmedDose) {
            showUnconfirmedDose();
            fallback.firstElementChild?.focus({ preventScroll: true });
          } else if (document.activeElement === document.body || dialog.contains(document.activeElement)) {
            const visible = action => action.getClientRects().length && getComputedStyle(action).visibility === 'visible';
            const visibleOpener = visible(opener) ? opener
              : [...dashboard.querySelectorAll(dashboardDoseActions)].find(action =>
                doseActionUrl(action) === doseActionUrl(opener) && visible(action));
            visibleOpener?.focus({ preventScroll: visibleOpener === opener });
          }
        }
        dialog.remove();
      }, { once: true });
      dialog.showModal();
    } catch {
      if (openingDose !== request) return;
      if (skip) {
        location.assign(opener.href);
        return;
      }
      const notice = doseNotice(dashboard.dataset.doseOpenFailed, null, null, true);
      fallback.classList.remove('dashboard-dose-fallback-inline');
      fallback.replaceChildren(notice);
    } finally {
      if (openingDose === request) {
        request.opener.removeAttribute('aria-busy');
        openingDose = undefined;
      }
    }
  });

  function showUnconfirmedDose(previousView = false) {
    const message = previousView ? unconfirmedDose.previous : unconfirmedDose.message;
    const label = previousView ? dashboard.dataset.refreshPrevious : dashboard.dataset.refreshToday;
    fallback.classList.add('dashboard-dose-fallback-inline');
    fallback.replaceChildren(doseNotice(message, unconfirmedDose.url, label, true));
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
    if (!paused && staleAfterSave) {
      blockStaleDoseActions();
      fallback.classList.add('dashboard-dose-fallback-inline');
      fallback.replaceChildren(doseNotice(staleAfterSave, confirmedUrl, dashboard.dataset.refreshToday));
    }
    if (!paused) content.hidden = false;
    if (paused) content.setAttribute('aria-busy', 'true');
    else content.removeAttribute('aria-busy');
    for (const action of content.querySelectorAll(dashboardDoseActions)) action.inert = paused || action.hasAttribute('data-pending-dose');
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
    if (view.options) {
      view.options.inert = !selector.open;
      selector.querySelector('[data-dashboard-selected-identity]').replaceWith(view.identity);
      options.replaceWith(view.options);
      selector.dataset.selectedPerson = view.selected;
    }
    dashboard.dataset.dashboardGrouping = view.root.dataset.dashboardGrouping;
    dashboard.querySelector('[data-dashboard-date]').textContent = view.date.textContent;
    current.replaceWith(view.content);
    if (openingDose) {
      const replacement = [...view.content.querySelectorAll(dashboardDoseActions)]
        .find(action => doseActionUrl(action) === doseActionUrl(openingDose.opener));
      if (replacement) {
        openingDose.opener = replacement;
        replacement.setAttribute('aria-busy', 'true');
      } else cancelDoseFormRequest();
    }
    jump?.replaceChildren(...view.jump.childNodes);
    if (unconfirmedDose) blockStaleDoseActions();
    watchTray();
    if (restoreFocus) summary.focus({ preventScroll: true });
    window.scrollTo(scroll);
  }

  function navigateDashboard(url, replace = false) {
    retired = true;
    cancelDoseFormRequest();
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
    const mismatched = new URL(location.href).search !== confirmedUrl.search;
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
      if (new URL(location.href).search !== confirmedUrl.search && moveInHistory(confirmedIndex, intent)) return;
      showSwitchFailure(intent);
      return;
    }
    if (intent.replace) history.replaceState(history.state, '', intent.url);
    else history.pushState({ ...history.state, dashboardIndex: (historyIndex() ?? 0) + 1 }, '', intent.url);
    confirmedIndex = historyIndex();
    confirmedUrl = intent.url;
    ++updateVersion;
    replaceDashboard(result.view);
    staleAfterSave = false;
    dashboard.querySelector('[data-dashboard-dose-announcement]').textContent = '';
    fallback.replaceChildren();
    if (unconfirmedDose) showUnconfirmedDose(unconfirmedDose.url.search !== confirmedUrl.search);
    else if (rejectedPerson) {
      const message = rejectedPerson.id === result.view.selected ? rejectedPerson.message : rejectedPerson.previous;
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
      } else if (new URL(location.href).search !== confirmedUrl.search) {
        if (moveInHistory(confirmedIndex)) return;
        showSwitchFailure({ url: new URL(location.href), replace: true });
        return;
      }
      pauseDashboardActions(false);
      reportSwitch(wasSwitching ? feedback.dataset.shown.replace('%{name}', () => summary.querySelector('strong').textContent) : '');
      return;
    }
    cancelDoseFormRequest();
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
    personSelectionHandlers.set(selector, option => {
      const url = new URL(option.href);
      if (url.origin !== confirmedUrl.origin || url.pathname !== confirmedUrl.pathname) return false;
      requestSwitch(url);
      return true;
    });
    retry.addEventListener('click', () => {
      if (!failedSwitch || historyMove) return;
      if (failedSwitch.replace && moveInHistory(failedSwitch.index)) return;
      requestSwitch(failedSwitch.url, failedSwitch.replace);
    });
    window.addEventListener('popstate', () => {
      const url = new URL(location.href);
      const move = historyMove;
      historyMove = undefined;
      if (url.pathname !== confirmedUrl.pathname) return;
      if (move?.choice) requestSwitch(move.choice);
      else if (move?.failure && url.href === confirmedUrl.href && historyIndex() === confirmedIndex) showSwitchFailure(move.failure);
      else requestSwitch(url, true);
    });
    window.addEventListener('pagehide', event => {
      retired = true;
      cancelDoseFormRequest();
      latestSwitch?.controller.abort();
      if (event.persisted) dashboard.hidden = true;
    });
    window.addEventListener('pageshow', event => {
      if (!event.persisted) return;
      const restored = new URL(location.href);
      navigateDashboard(restored.pathname === confirmedUrl.pathname ? restored : confirmedUrl, true);
    });
  }

  document.addEventListener('submit', async event => {
    const form = event.target.closest('#record-dose-dialog form:is([data-dose-form], [data-outcome-action=not_taken])');
    if (!form || !dashboard.contains(form) || event.defaultPrevented) return;
    event.preventDefault();
    const button = form.querySelector('button[type=submit]');
    if (retired || saving || latestSwitch || historyMove || unconfirmedDose || button.disabled || button.hidden) return;
    const url = new URL(location.href);
    const selectionKeys = ['dashboard_person_id', 'dashboard_grouping'];
    if (url.pathname !== confirmedUrl.pathname ||
        selectionKeys.some(key => url.searchParams.get(key) !== confirmedUrl.searchParams.get(key))) return;
    saving = form;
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
    const skip = form.dataset.outcomeAction === 'not_taken';
    const refreshRequired = skip ? dashboard.dataset.skipRefreshRequired : dashboard.dataset.doseRefreshRequired;
    fallback.classList.remove('dashboard-dose-fallback-inline');
    fallback.replaceChildren();
    announcement.textContent = '';
    let committed;
    let receiptFocus;
    let receiptScrollY;
    const restoreReceiptFocus = () => receiptFocus && window.scrollY === receiptScrollY && (
      document.activeElement === receiptFocus || (receiptFocus.inert && document.activeElement === document.body)
    );

    try {
      const body = new URLSearchParams(new FormData(form));
      const skippedKey = skip && body.get('key');
      const response = await fetch(form.action, {
        method: 'POST',
        body,
        redirect: 'manual',
        signal: AbortSignal.timeout(15000),
        headers: { Accept: 'text/html', ...(skippedKey
          ? skipHeaders(skippedKey)
          : { 'X-MedTracker-Dashboard-Dose': '1' }) },
      });

      if (retired) return;
      const receipt = skippedKey ? response.status === 204 && skippedKey : response.headers.get('x-medtracker-dose-recorded');
      if (!response.ok || !receipt) {
        if (!response.ok && response.headers.get('content-type')?.includes('text/html')) {
          const page = new DOMParser().parseFromString(await response.text(), 'text/html');
          if (retired) return;
          const rejected = page.querySelector('dialog#record-dose-dialog[data-dashboard-dose-rejected]');
          if (rejected) {
            if (latestSwitch) {
              rejectedPerson = {
                id: selector.dataset.selectedPerson,
                message: skip ? dashboard.dataset.skipRejected : dashboard.dataset.doseRejected,
                previous: skip ? dashboard.dataset.previousSkipRejected : dashboard.dataset.previousDoseRejected,
              };
              fallback.classList.add('dashboard-dose-fallback-inline');
              fallback.append(doseNotice(rejectedPerson.message, null, null, true));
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
        if (dashboardAccessChanged(response)) {
          navigateDashboard(latestSwitch?.url || url, latestSwitch?.replace);
          return;
        }
        throw new Error('Dashboard dose outcome unconfirmed');
      }

      committed = receipt;
      const version = ++updateVersion;
      const focusNotice = !latestSwitch && dialog.open;
      retireDoseDialog(dialog);
      if (latestSwitch) {
        staleAfterSave = refreshRequired;
        return;
      }
      if (focusNotice) receiptFocus = document.activeElement;
      receiptScrollY = window.scrollY;
      announcement.textContent = skippedKey ? dashboard.dataset.doseSkipped : dashboard.dataset.doseRecorded;
      const stock = body.get('taken_from_medication_id');
      const medicine = new URL(form.action).pathname.split('/').pop();
      for (const action of dashboard.querySelectorAll(dashboardDoseActions)) {
        if (affectedDoseAction(action, medicine, stock, location.href, skippedKey)) {
          action.inert = true;
          action.dataset.pendingDose = '';
        }
      }
      saving = undefined;

      const result = skippedKey
        ? await updatedDashboard(url, AbortSignal.timeout(15000)).catch(() => ({}))
        : await streamedDoseUpdate(response);
      if (retired || version !== updateVersion || unconfirmedDose) return;
      if (result.navigate) {
        navigateDashboard(latestSwitch?.url || url, true);
        return;
      }
      if (latestSwitch) {
        staleAfterSave = refreshRequired;
        return;
      }
      const update = result.view;
      if (accessChanged(update)) {
        navigateDashboard(url);
        return;
      }
      const view = sameView(update, url, selector.dataset.selectedPerson) && !update.dialog
        ? update : null;
      if (view) {
        const occurrence = skippedKey || body.get('record_occurrence_key');
        const wasNext = occurrence && tray?.dataset.occurrenceKey === occurrence;
        const next = view.content.querySelector('[data-dashboard-next-action]');
        const departure = inlineDose ? undefined : fadeOutgoingNextDose(tray, next, occurrence);
        if (departure) {
          await departure.finished.catch(() => {});
          departure.cancel();
          if (retired || version !== updateVersion || unconfirmedDose) return;
          if (latestSwitch) {
            staleAfterSave = refreshRequired;
            return;
          }
        }
        const restoreFocus = restoreReceiptFocus();
        replaceDashboard(view);
        staleAfterSave = false;
        if (restoreFocus) {
          const context = wasNext && !inlineDose ? next?.querySelector('#dashboard-next-dose') : undefined;
          if (context?.getClientRects().length) {
            context.focus({ preventScroll: true });
          } else {
            const row = [...view.content.querySelectorAll('[data-dashboard-task]')]
              .find(element => (skippedKey ? element.dataset.occurrenceKey : element.dataset.medicationTakeId) === committed);
            const candidates = [summary, row?.querySelector('h3 a[href]'),
              ...view.content.querySelectorAll('h3 a[href], summary')];
            const destination = candidates.find(element =>
              element?.getClientRects().length && !dashboardScrollOffset(element, dashboard, header, dock));
            destination?.focus({ preventScroll: true });
          }
        }
      } else {
        const restoreFocus = restoreReceiptFocus();
        blockStaleDoseActions();
        const notice = doseNotice(refreshRequired, url, dashboard.dataset.refreshToday);
        fallback.classList.add('dashboard-dose-fallback-inline');
        fallback.append(notice);
        if (restoreFocus) focusDoseNotice(notice, dashboard, header, dock);
        else announcement.textContent = refreshRequired;
      }
    } catch {
      if (retired) return;
      blockStaleDoseActions();
      if (committed) {
        const restoreFocus = !latestSwitch && restoreReceiptFocus();
        retireDoseDialog(dialog);
        const notice = doseNotice(refreshRequired, url, dashboard.dataset.refreshToday);
        fallback.classList.add('dashboard-dose-fallback-inline');
        fallback.replaceChildren(notice);
        if (restoreFocus) focusDoseNotice(notice, dashboard, header, dock);
        else announcement.textContent = refreshRequired;
        return;
      }
      unconfirmedDose = {
        url,
        message: skip ? dashboard.dataset.skipUnconfirmed : dashboard.dataset.doseUnconfirmed,
        previous: skip ? dashboard.dataset.previousSkipUnconfirmed : dashboard.dataset.previousDoseUnconfirmed,
      };
      button.setAttribute('hidden', '');
      const notice = doseNotice(unconfirmedDose.message, url, dashboard.dataset.refreshToday, true);
      if (dialog.open && !latestSwitch) {
        dialog.querySelector('.modal-box').prepend(notice);
        notice.focus();
      } else showUnconfirmedDose();
    } finally {
      dialog.removeEventListener('cancel', preventDismissal);
      for (const closer of closers) closer.disabled = false;
      pending.textContent = '';
      form.removeAttribute('aria-busy');
      if (saving === form) {
        saving = undefined;
        if (latestSwitch) void runSwitch(latestSwitch);
      }
    }
  });
});
