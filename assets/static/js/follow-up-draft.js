(() => {
  const privateView = document.querySelector('[data-private-follow-up]');
  if (!privateView) return;

  window.addEventListener('pagehide', () => {
    privateView.hidden = true;
  });
  window.addEventListener('pageshow', (event) => {
    if (event.persisted) window.location.reload();
  });

  const form = privateView.querySelector('[data-follow-up-draft]');
  if (!form) return;

  const status = form.querySelector('[data-draft-status]');
  const retry = form.querySelector('[data-draft-retry]');
  const review = form.querySelector('[data-draft-review]');
  const optional = ['visit_on', 'visit_ref', 'source', 'responsibility', 'known_date', 'tracking_from'];
  let revision = Number(form.dataset.revision);
  let timer;
  let saving = false;
  let pending = false;
  let activeIntent;
  let queued;
  let snapshot;
  let conflicted = false;

  const collect = () => {
    const content = Object.fromEntries(new FormData(form));
    const { authenticity_token, viewer_id } = content;
    delete content.authenticity_token;
    delete content.viewer_id;
    for (const field of optional) content[field] ||= null;
    content.tracking_rows = content.tracking_rows ? Number(content.tracking_rows) : null;
    return { authenticity_token, viewer_id, content };
  };
  const snapshotForm = ({ authenticity_token, viewer_id, content }, intent) => JSON.stringify({
      authenticity_token, viewer_id,
      draft: { id: form.dataset.draftId, revision, content },
      request_id: crypto.randomUUID(),
      intent,
  });

  const setReviewing = (value) => {

    for (const field of form.querySelectorAll('fieldset')) field.disabled = value;
    for (const button of review.querySelectorAll('button')) button.disabled = value;
  };

  const save = async () => {
    if (saving || conflicted || (!pending && !snapshot && !queued)) return;
    if (!snapshot) {
      activeIntent = queued?.intent;
      snapshot = snapshotForm(queued?.form ?? collect(), activeIntent);
      queued = undefined;
      pending = false;
    }
    saving = true;
    retry.hidden = true;
    status.textContent = 'Saving…';
    try {
      const response = await fetch(form.action, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        cache: 'no-store',
        signal: AbortSignal.timeout(15000),
        body: snapshot,
      });
      if (response.status === 409) {
        conflicted = true;
        status.textContent = 'This draft changed in another tab. Copy your changes before reloading.';
        setReviewing(false);
        return;
      }
      if (response.status === 422) {
        snapshot = undefined;
        setReviewing(false);
        if (activeIntent) {
          pending = true;
          clearTimeout(timer);
          timer = setTimeout(save, 350);
        }
        status.textContent = activeIntent
          ? 'Enter wording and choose who will act to confirm an action.'
          : 'Check the draft fields before saving again.';
        return;
      }
      if (!response.ok) throw new Error('Draft save failed');
      const saved = await response.json();
      revision = saved.revision;
      if (activeIntent) {
        for (const [field, value] of Object.entries(saved.content)) {
          if (form.elements[field]) form.elements[field].value = value ?? '';
        }
        form.querySelector('[data-draft-editing]').hidden = !saved.editing;
        form.querySelector('[data-restore-wording]').hidden = !saved.editing;
        setReviewing(false);
      }
      snapshot = undefined;
      if (!pending && !queued) status.textContent = 'Saved';
    } catch {
      status.textContent = 'Couldn’t save. Retry to keep your changes.';
      retry.hidden = false;
    } finally {
      saving = false;
    }
    if ((pending || queued) && !snapshot) void save();
  };

  form.addEventListener('input', () => {
    if (conflicted) return;
    pending = true;
    status.textContent = 'Saving…';
    clearTimeout(timer);
    timer = setTimeout(save, 350);
  });
  form.addEventListener('submit', (event) => event.preventDefault());
  retry.addEventListener('click', save);
  window.addEventListener('beforeunload', (event) => {
    if (!conflicted && !pending && !snapshot && !queued) return;
    event.preventDefault();
    event.returnValue = true;
  });
  review.addEventListener('click', (event) => {
    if (!(event.target instanceof HTMLButtonElement)) return;
    if (conflicted) return;
    queued = { intent: event.target.value, form: collect() };
    setReviewing(true);
    clearTimeout(timer);
    void save();
  });
})();
