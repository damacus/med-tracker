(() => {
  const privateSection = document.querySelector('[data-gp-private]');
  if (!privateSection) return;
  const access = document.querySelector('[data-gp-access]');
  const confirmation = document.querySelector('[data-gp-review] [name="patient_review"]');
  if (confirmation) confirmation.checked = false;
  const form = document.querySelector('[data-gp-draft]');
  const fields = form?.elements;
  const controls = form?.querySelector('[data-gp-fields]');
  const guidance = form?.querySelector('#gp-date-guidance');
  const instruction = form?.querySelector('#gp-preview-instruction');
  const status = form?.querySelector('[role="status"]');
  const retry = form?.querySelector('[data-gp-retry]');
  const preview = form?.querySelector('[data-gp-preview]');
  let timer;
  let dirty = false;
  let saving = false;
  let pending;
  let revoked = false;
  let checkingAccess = false;
  let invalid = false;
  let check = 0;

  function doseDateError() {
    if (!fields.include_takes.checked) return '';
    const start = fields.start_date;
    const end = fields.end_date;
    if (!start.value || !end.value) return 'Choose both dates to include recorded doses.';
    if (start.value.length !== 10 || end.value.length !== 10) return 'Use years from 0001 to 9999.';
    const days = (end.valueAsNumber - start.valueAsNumber) / 86400000;
    if (days < 0) return 'Choose an end date on or after the start date.';
    if (days > 366) return 'Choose an end date within 366 days of the start date.';
    return '';
  }

  function refreshPreview() {
    if (!preview) return;
    const error = doseDateError();
    if (guidance.textContent !== error) guidance.textContent = error;
    const reasonMissing = !fields.why_here.value.trim();
    instruction.textContent = reasonMissing ? 'Add why you’re here to preview the saved brief.' : '';
    preview.disabled = revoked || dirty || saving || Boolean(pending) || Boolean(error)
      || fields.revision.value === '0' || reasonMissing;
  }

  function hide() {
    check += 1;
    if (controls) controls.disabled = true;
    privateSection.hidden = true;
  }

  async function recheck() {
    if (revoked || document.hidden || !navigator.onLine) return;
    hide();
    checkingAccess = true;
    const current = check;
    access.hidden = false;
    access.textContent = 'Checking access to GP appointment preparation…';
    try {
      const response = await fetch(location.href, {
        method: 'HEAD',
        credentials: 'same-origin',
        cache: 'no-store',
        redirect: 'manual',
        headers: { 'X-MedTracker-Draft-Viewer': privateSection.dataset.viewer },
      });
      if (current !== check || revoked) return;
      if ([401, 403, 404].includes(response.status) || response.type === 'opaqueredirect') {
        deny();
        return;
      }
      const back = document.querySelector('[data-gp-back]');
      if (response.status === 409 && back) {
        location.replace(back.href);
        return;
      }
      if (!response.ok) throw new Error('Access check unavailable');
      if (!form) {
        location.reload();
        return;
      }
      access.hidden = true;
      controls.disabled = false;
      privateSection.hidden = false;
    } catch {
      if (current === check && !revoked) access.textContent = 'Access could not be checked. Reconnect to continue.';
    } finally {
      if (current === check) {
        checkingAccess = false;
        if (!privateSection.hidden && dirty) save();
      }
    }
  }

  function draftContent() {
    const content = {};
    for (const field of form.querySelectorAll('textarea, input[type="date"], input[type="checkbox"]')) {
      if (field.type === 'checkbox') content[field.name] = field.checked;
      else if (field.type === 'date') content[field.name] = field.value || null;
      else content[field.name] = field.value;
    }
    return content;
  }

  function deny() {
    revoked = true;
    privateSection.replaceChildren();
    privateSection.hidden = true;
    access.hidden = false;
    access.textContent = 'This draft is unavailable.';
    pending = null;
  }

  async function save() {
    if (saving || revoked || invalid || checkingAccess || privateSection.hidden || (!dirty && !pending)) return;
    if (!pending) {
      pending = {
        authenticity_token: fields.authenticity_token.value,
        viewer_id: Number(fields.viewer_id.value),
        person_id: Number(fields.person_id.value),
        id: fields.id.value,
        revision: Number(fields.revision.value),
        content: draftContent(),
      };
      dirty = false;
    }
    saving = true;
    retry.hidden = true;
    status.textContent = 'Saving draft…';
    try {
      const response = await fetch(form.action, {
        method: 'POST',
        credentials: 'same-origin',
        cache: 'no-store',
        redirect: 'manual',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(pending),
      });
      if (revoked) return;
      if ([401, 403, 404].includes(response.status) || response.type === 'opaqueredirect') {
        deny();
        return;
      }
      if (response.status === 409) {
        status.textContent = 'This draft changed elsewhere. Copy any unsaved text before reopening.';
        return;
      }
      if (response.status === 422) {
        pending = null;
        invalid = !dirty;
        dirty = true;
        if (invalid) status.textContent = 'Draft could not be saved. Edit the text or dates and try again.';
        else timer = setTimeout(save, 0);
        return;
      }
      if (!response.ok) throw new Error('Draft unavailable');
      const saved = await response.json();
      fields.revision.value = saved.revision;
      privateSection.querySelector('[data-gp-new]').hidden = false;
      pending = null;
      const url = new URL(location.href);
      url.searchParams.delete('new');
      url.searchParams.set('draft_id', fields.id.value);
      history.replaceState(history.state, '', url);
      if (dirty) timer = setTimeout(save, 0);
      else status.textContent = 'Draft saved';
    } catch {
      status.textContent = 'Draft could not be saved.';
      retry.hidden = false;
    } finally {
      saving = false;
      refreshPreview();
    }
  }

  form?.addEventListener('submit', (event) => {
    event.preventDefault();
    if (preview.disabled) return;
    const url = new URL(location.href);
    url.searchParams.set('draft_id', fields.id.value);
    url.searchParams.set('review_revision', fields.revision.value);
    location.assign(url);
  });
  form?.addEventListener('input', () => {
    dirty = true;
    invalid = false;
    status.textContent = 'Saving draft…';
    refreshPreview();
    clearTimeout(timer);
    timer = setTimeout(save, 300);
  });
  retry?.addEventListener('click', save);
  window.addEventListener('beforeunload', (event) => {
    if (revoked || (!dirty && !pending)) return;
    event.preventDefault();
    event.returnValue = '';
  });
  window.addEventListener('pagehide', hide);
  window.addEventListener('blur', hide);
  window.addEventListener('focus', () => {
    if (privateSection.hidden) recheck();
  });
  window.addEventListener('offline', hide);
  window.addEventListener('online', recheck);
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) hide();
    else recheck();
  });
  window.addEventListener('pageshow', (event) => {
    if (event.persisted) recheck();
  });
  refreshPreview();
  if (form) {
    form.querySelector('[data-gp-loading]').hidden = true;
    if (document.hidden || !navigator.onLine) hide();
    else controls.disabled = false;
  }
})();
