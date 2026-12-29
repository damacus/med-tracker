const tablist = document.querySelector('[data-profile-tabs]');
function updateDisplayName(toggle) {
  const input = document.getElementById('account-display-name');
  if (!input) return;
  document.getElementById('profile-display-name').hidden = !toggle.checked;
  input.required = toggle.checked;
}
const displayNameToggle = document.getElementById('use-display-name');
if (displayNameToggle) updateDisplayName(displayNameToggle);
document.addEventListener('change', event => {
  if (event.target.id === 'use-display-name') updateDisplayName(event.target);
});
const appearanceSummaries = document.querySelectorAll('[data-profile-appearance]');
if (appearanceSummaries.length) {
  const updateSummary = () => {
    for (const summary of appearanceSummaries) summary.textContent = summary.dataset[document.documentElement.dataset.appearance] || '';
    const palette = document.querySelector('[data-palette-choice][aria-pressed="true"]');
    for (const summary of document.querySelectorAll('[data-profile-palette]')) summary.textContent = palette?.textContent.trim() || '';
  };
  updateSummary();
  new MutationObserver(updateSummary).observe(document.documentElement, { attributes: true, attributeFilter: ['data-appearance', 'data-theme'] });
}
if (tablist) {
  const tabs = [...tablist.querySelectorAll('[data-profile-tab]')];
  const panels = [...document.querySelectorAll('[data-profile-panel]')];
  tablist.setAttribute('role', 'tablist');
  tabs.forEach(tab => {
    tab.setAttribute('role', 'tab');
    tab.setAttribute('aria-controls', tab.dataset.profileTab);
  });
  panels.forEach(panel => panel.setAttribute('role', 'tabpanel'));
  function selectTab(id, focus = false) {
    const selected = tabs.find(tab => tab.dataset.profileTab === id) || tabs[0];
    tabs.forEach(tab => {
      const active = tab === selected;
      tab.setAttribute('aria-selected', String(active));
      tab.tabIndex = active ? 0 : -1;
    });
    panels.forEach(panel => { panel.hidden = panel.id !== selected.dataset.profileTab; });
    if (focus) selected.focus();
  }
  tablist.addEventListener('click', event => {
    const tab = event.target.closest('[data-profile-tab]');
    if (!tab) return;
    event.preventDefault();
    history.replaceState(null, '', `#${tab.dataset.profileTab}`);
    selectTab(tab.dataset.profileTab);
  });
  tablist.addEventListener('keydown', event => {
    const current = tabs.indexOf(event.target);
    if (current < 0) return;
    let next;
    if (event.key === 'ArrowRight') next = (current + 1) % tabs.length;
    if (event.key === 'ArrowLeft') next = (current + tabs.length - 1) % tabs.length;
    if (event.key === 'Home') next = 0;
    if (event.key === 'End') next = tabs.length - 1;
    if (next === undefined) return;
    event.preventDefault();
    history.replaceState(null, '', `#${tabs[next].dataset.profileTab}`);
    selectTab(tabs[next].dataset.profileTab, true);
  });
  window.addEventListener('hashchange', () => selectTab(location.hash.slice(1)));
  selectTab(location.hash.slice(1));
  const linkNotice = document.querySelector('[data-link-notice]');
  if (linkNotice && location.hash === '#security') {
    window.addEventListener('pageshow', () => linkNotice.focus(), { once: true });
  }
}

let pendingProfileSaves = 0;
let needsDockRefresh = false;
let profileRevision = 0;

function profileShortcuts(response, result, slug) {
  const url = new URL(response.url);
  const profile = result.querySelector('[data-avatar-profile-session]')?.dataset;
  const dock = result.querySelector('[data-mobile-shortcuts]');
  const label = dock?.getAttribute('aria-label');
  if (url.origin !== location.origin || url.pathname !== '/profile'
      || response.status !== 200 || !response.headers.get('content-type')?.startsWith('text/html')
      || !/(?:^|,)\s*no-store\s*(?:,|$)/i.test(response.headers.get('cache-control') || '')
      || !profile?.avatarProfileSession
      || profile.avatarProfileSession !== document.querySelector('[data-avatar-profile-session]')?.dataset.avatarProfileSession
      || profile.profileHousehold !== slug || profile.profileLanguage !== document.documentElement.lang
      || !label || dock.children.length > 3) return null;
  const links = [];
  for (const anchor of dock.children) {
    const icon = anchor.querySelector('svg use')?.getAttribute('href');
    const id = icon?.match(/^\/static\/profile-icons\.svg#([a-z_]+)$/)?.[1];
    const href = anchor.getAttribute('href');
    const label = anchor.getAttribute('aria-label');
    const link = { id, href, label };
    if (!shortcutTarget(link, slug)) return null;
    links.push(link);
  }
  return { links, label };
}

function updateProfileSummaries(result) {
  for (const summary of result.querySelectorAll('[data-profile-summary][id]')) {
    document.getElementById(summary.id)?.replaceWith(summary);
  }
  const personalDetails = '[data-testid="profile-personal-info-card"] dl';
  const details = result.querySelector(personalDetails);
  if (details) document.querySelector(personalDetails)?.replaceWith(details);
}

async function refreshProfileDock(slug, revision) {
  try {
    const response = await fetch(`/profile?household=${encodeURIComponent(slug)}`, {
      cache: 'no-store', headers: { Accept: 'text/html', 'Accept-Language': document.documentElement.lang },
    });
    const template = document.createElement('template');
    template.innerHTML = await response.text();
    if (revision !== profileRevision || document.body.dataset.navigationHousehold !== slug) return;
    const detail = profileShortcuts(response, template.content, slug);
    if (!detail) return location.reload();
    updateProfileSummaries(template.content);
    needsDockRefresh = false;
    document.dispatchEvent(new CustomEvent('profile-saved', { detail }));
  } catch {
    if (revision === profileRevision) location.reload();
  }
}

async function prepareAvatarUpload(body, labels) {
  const file = body.get('avatar');
  if (!file) return;
  if (!['image/png', 'image/jpeg', 'image/webp'].includes(file.type)) return labels.unsupported;
  const limit = 5 * 1024 * 1024;
  if (typeof createImageBitmap !== 'function') return file.size > limit ? labels.tooLarge : undefined;
  let image;
  try { image = await createImageBitmap(file); }
  catch { return labels.unreadable; }
  try {
    const longest = Math.max(image.width, image.height);
    if (longest <= 4096 && file.size <= limit) return;
    const scale = Math.min(1, 1024 / longest);
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(image.width * scale));
    canvas.height = Math.max(1, Math.round(image.height * scale));
    canvas.getContext('2d').drawImage(image, 0, 0, canvas.width, canvas.height);
    const resized = await new Promise(resolve => canvas.toBlob(resolve, 'image/png'));
    if (!resized) return labels.resize;
    if (resized.size > limit) return labels.tooLarge;
    body.set('avatar', resized, 'avatar.png');
  } catch {
    return labels.resize;
  } finally {
    image.close();
  }
}

document.addEventListener('submit', async event => {
  const form = event.target.closest('form[data-profile-form]');
  const dialog = form?.closest('dialog');
  if (!form) return;
  event.preventDefault();
  const region = form.closest('[data-profile-form-region]');
  const avatarForm = region?.id === 'profile-avatar-controls';
  const profileStatus = document.querySelector('[data-profile-status]');
  const profileSession = document.querySelector('[data-avatar-profile-session]')?.dataset.avatarProfileSession;
  const pendingRegion = region || form;
  if (pendingRegion.dataset.submitting === 'true') return;
  if (profileStatus) profileStatus.textContent = '';
  if (avatarForm) {
    for (const notice of [document.querySelector('[data-avatar-save-status]'), region.querySelector('[data-avatar-inline-status]')]) {
      if (notice) notice.textContent = '';
    }
  }
  pendingRegion.dataset.submitting = 'true';
  const body = form.enctype === 'multipart/form-data' ? new FormData(form) : new URLSearchParams(new FormData(form));
  const controls = [...pendingRegion.querySelectorAll('button, input, select, textarea')].filter(control => !control.disabled);
  controls.forEach(control => { control.disabled = true; });
  const slug = document.body?.dataset.navigationHousehold;
  const revision = ++profileRevision;
  pendingProfileSaves++;
  const uploadLabels = form.id === 'profile-avatar-upload-form' && form.querySelector('#profile-avatar-formats')?.dataset;
  let avatarError;
  try {
    if (uploadLabels) {
      avatarError = await prepareAvatarUpload(body, uploadLabels);
      if (avatarError) throw new Error('Invalid photo');
    }
    const response = await fetch(form.action, { method: 'POST', body, headers: { Accept: 'text/html' }, cache: 'no-store' });
    const destination = new URL(response.url);
    if (destination.origin !== location.origin) throw new Error('Unexpected destination');
    if (destination.pathname === '/login') {
      location.assign(destination.href);
      return;
    }
    if ([401, 403, 404].includes(response.status)) {
      location.reload();
      return;
    }
    const avatarUnavailable = avatarForm && response.status === 503
      && ['profile-avatar-picker-form', 'profile-avatar-photo-form', 'profile-avatar-upload-form'].includes(form.id);
    if (uploadLabels && response.status === 413) {
      avatarError = uploadLabels.tooLarge;
      throw new Error('Photo too large');
    }
    if (!response.ok && response.status !== 422 && !avatarUnavailable) throw new Error('Setting unavailable');
    const responseTemplate = document.createElement('template');
    responseTemplate.innerHTML = await response.text();
    const documentResult = responseTemplate.content;
    const resultProfile = documentResult.querySelector('[data-avatar-profile-session]')?.dataset;
    const responseSession = resultProfile?.avatarProfileSession;
    const responseHousehold = resultProfile?.profileHousehold || undefined;
    if (avatarUnavailable || (uploadLabels && response.status === 422)) {
      if (profileSession && responseSession && responseSession !== profileSession) {
        location.reload();
        return;
      }
      if (profileSession && responseSession === profileSession && /(?:^|,)\s*no-store\s*(?:,|$)/i.test(response.headers.get('cache-control') || '')) {
        avatarError = documentResult.getElementById(region.id)?.querySelector('[data-dialog-error-focus][role="alert"]')?.textContent.trim();
      }
      throw new Error('Avatar setting unavailable');
    }
    if ((profileSession && responseSession !== profileSession)
        || (response.ok && (slug !== document.body?.dataset.navigationHousehold || slug !== responseHousehold))) {
      location.reload();
      return;
    }
    const replacement = (region ? documentResult.getElementById(region.id) : documentResult.getElementById(dialog?.id)?.querySelector('form'))?.cloneNode(true);
    if (!replacement) throw new Error('Missing setting response');
    const expanded = [...(region || form).querySelectorAll('details[open][id]')].map(element => element.id);
    (region || form).replaceWith(replacement);
    for (const id of expanded) replacement.querySelector(`#${CSS.escape(id)}`)?.setAttribute('open', '');
    const latest = revision === profileRevision;
    if (region?.id === 'profile-identity-form') {
      const toggle = document.getElementById('use-display-name');
      if (toggle) updateDisplayName(toggle);
    }
    if (response.status === 422) {
      if (latest) (dialog || replacement).querySelector('[data-dialog-error-focus]')?.focus();
      return;
    }
    if (latest || (!slug && !avatarForm)) updateProfileSummaries(documentResult);
    let avatarNotice = '';
    if (avatarForm) {
      const avatar = documentResult.querySelector('main [data-profile-avatar]');
      if (avatar) for (const current of document.querySelectorAll('[data-profile-avatar], [data-sidebar-avatar]')) current.replaceChildren(...avatar.cloneNode(true).childNodes);
      const submit = form.id && replacement.querySelector(`#${CSS.escape(form.id)} [type="submit"]`);
      if (latest) (submit || replacement.querySelector('.avatar-picker > summary'))?.focus();
      avatarNotice = documentResult.querySelector('[data-avatar-save-status]')?.textContent.trim() || '';
      const inlineStatus = form.id === 'profile-avatar-picker-form' && replacement.querySelector('[data-avatar-inline-status]');
      if (inlineStatus) inlineStatus.textContent = avatarNotice;
      const avatarStatus = document.querySelector('[data-avatar-save-status]');
      if (avatarStatus) {
        avatarStatus.classList.toggle('sr-only', Boolean(avatarNotice && inlineStatus));
        avatarStatus.textContent = avatarNotice;
      }
    } else if (dialog) dialog.close();
    else if (latest) replacement.querySelector('[type="submit"]')?.focus();
    if (profileStatus && latest && !avatarNotice) profileStatus.textContent = profileStatus.dataset.savedLabel;
    if (slug) {
      const detail = pendingProfileSaves === 1 && latest && !needsDockRefresh
        && profileShortcuts(response, documentResult, slug);
      if (detail) document.dispatchEvent(new CustomEvent('profile-saved', { detail }));
      else needsDockRefresh = true;
    }
  } catch {
    let error = form.querySelector('[data-profile-submit-error]');
    if (!error) {
      error = document.createElement('p');
      error.dataset.profileSubmitError = '';
      if (avatarForm) error.className = 'alert alert-error';
      error.setAttribute('role', 'alert');
      error.tabIndex = -1;
      form.prepend(error);
    }
    const labels = profileStatus?.dataset;
    error.textContent = (avatarForm ? avatarError || uploadLabels?.uncertain || labels?.avatarUncertain : labels?.failureLabel) || '';
    if (revision === profileRevision) error.focus();
  } finally {
    pendingProfileSaves--;
    if (!pendingProfileSaves && needsDockRefresh && slug === document.body?.dataset.navigationHousehold) {
      void refreshProfileDock(slug, profileRevision);
    }
    delete pendingRegion.dataset.submitting;
    controls.forEach(control => { control.disabled = false; });
  }
});
