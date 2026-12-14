function announceDoseReady(form) {
  const status = form.querySelector('[data-dose-availability]');
  status.hidden = false;
  status.textContent = status.dataset.readyLabel;
}

document.addEventListener('click', event => {
  const opener = event.target.closest('[data-dialog-open]');
  const closer = event.target.closest('[data-dialog-close]');
  const latest = event.target.closest('[data-refill-use-latest]');
  const updatedDose = event.target.closest('[data-dose-confirm-current]');
  if (latest) {
    const dialog = latest.closest('dialog');
    const stockForm = dialog?.querySelector('[data-stock-operation]:not([hidden])');
    (stockForm || dialog)?.querySelector('input[name="etag"]')?.setAttribute('value', latest.dataset.refillUseLatest);
    latest.disabled = true;
  }
  if (updatedDose) {
    const form = updatedDose.closest('form[data-dose-form]');
    const previous = form.querySelector('[name="expected_dose_amount"]').value;
    const actual = form.querySelector('[name="actual_dose_amount"]');
    const unitChanged = form.querySelector('[name="dose_unit"]').value !== updatedDose.dataset.doseUnit;
    if (unitChanged) actual.value = '';
    else if (actual.value === previous) actual.value = updatedDose.dataset.doseAmount;
    form.querySelector('[data-dose-unit-changed]').hidden = !unitChanged;
    form.querySelector('[data-actual-dose-unit]').textContent = updatedDose.dataset.doseUnit;
    form.querySelector('[name="dose_amount"]').value = updatedDose.dataset.doseAmount;
    form.querySelector('[name="expected_dose_amount"]').value = updatedDose.dataset.doseAmount;
    form.querySelector('[name="dose_unit"]').value = updatedDose.dataset.doseUnit;
    updatedDose.remove();
    form.querySelector('[data-dose-stale-alert]')?.setAttribute('hidden', '');
    announceDoseReady(form);
    const submit = form.querySelector('[type="submit"]');
    submit.disabled = form.dataset.doseCurrentAvailable !== 'true';
    if (!submit.disabled) submit.focus();
  }
  if (opener) {
    const dialog = document.getElementById(opener.dataset.dialogOpen);
    if (!(dialog instanceof HTMLDialogElement)) return;
    dialog.showModal();
    dialog.addEventListener('close', () => opener.focus(), { once: true });
  }
  if (closer) closer.closest('dialog')?.close();
});

document.addEventListener('change', async event => {
  const input = event.target.closest('form[data-dose-form] :is(input[name="taken_at"], select[name="taken_at_offset"])');
  if (!input) return;
  const form = input.form;
  const choice = form.querySelector('[data-dose-offset-choice]');
  const offset = choice.querySelector('select');
  if (input.name === 'taken_at') {
    offset.value = '';
    offset.disabled = true;
    choice.hidden = true;
  }
  const status = form.querySelector('[data-dose-availability]');
  const submit = form.querySelector('[type="submit"]');
  const updatedDose = form.querySelector('[data-dose-confirm-current]');
  const sequence = Number(form.dataset.dosePreviewSequence || 0) + 1;
  form.dataset.dosePreviewSequence = String(sequence);
  submit.disabled = true;
  if (updatedDose) updatedDose.disabled = true;
  form.querySelector('[data-dose-stale-alert]')?.setAttribute('hidden', '');
  status.hidden = false;
  status.textContent = status.dataset.checkingLabel;
  const params = new URLSearchParams({
    source_type: form.querySelector('[name="source_type"]').value,
    source_id: form.querySelector('[name="source_id"]').value,
    taken_at: form.querySelector('[name="taken_at"]').value,
    taken_at_offset: offset.value
  });
  try {
    const response = await fetch(`${form.dataset.dosePreviewUrl}?${params}`, { headers: { Accept: 'application/json' } });
    if (!response.ok) throw new Error('Dose preview unavailable');
    const preview = await response.json();
    if (form.dataset.dosePreviewSequence !== String(sequence)) return;
    if (preview.offsets) {
      const labels = [offset.dataset.firstLabel, offset.dataset.secondLabel];
      const options = preview.offsets.map((value, index) => new Option(`${labels[index]} (UTC${value})`, value));
      offset.replaceChildren(offset.options[0], ...options);
      choice.hidden = false;
      offset.disabled = false;
      status.textContent = offset.options[0].textContent;
      return;
    }
    if (!preview.available || !preview.amount || !preview.unit || !preview.label) {
      form.dataset.doseCurrentAvailable = 'false';
      updatedDose?.remove();
      status.textContent = status.dataset.notScheduledLabel;
      return;
    }
    form.dataset.doseCurrentAvailable = 'true';
    updatedDose?.remove();
    const previous = form.querySelector('[name="expected_dose_amount"]').value;
    const actual = form.querySelector('[name="actual_dose_amount"]');
    const unitChanged = form.querySelector('[name="dose_unit"]').value !== preview.unit;
    if (unitChanged) actual.value = '';
    else if (actual.value === previous) actual.value = preview.amount;
    form.querySelector('[data-dose-unit-changed]').hidden = !unitChanged;
    form.querySelector('[data-actual-dose-unit]').textContent = preview.unit;
    form.querySelector('[name="dose_amount"]').value = preview.amount;
    form.querySelector('[name="expected_dose_amount"]').value = preview.amount;
    form.querySelector('[name="dose_unit"]').value = preview.unit;
    form.querySelector('[data-dose-label]').textContent = preview.label;
    announceDoseReady(form);
    submit.disabled = false;
  } catch {
    if (form.dataset.dosePreviewSequence !== String(sequence)) return;
    status.textContent = status.dataset.unavailableLabel;
  }
});

document.addEventListener('DOMContentLoaded', () => {
  if (new URLSearchParams(window.location.search).get('refill') === 'true') {
    document.getElementById('refill-inventory-dialog')?.setAttribute('data-dialog-auto-open', '');
  }
  for (const dialog of document.querySelectorAll('dialog[data-dialog-auto-open]')) {
    if (dialog instanceof HTMLDialogElement) {
      dialog.showModal();
      let opener = document.querySelector(`[data-dialog-open="${dialog.id}"]`);
      const url = new URL(window.location.href);
      const sourceKeys = ['record_medication_id', 'record_source_type', 'record_source_id', 'record_person_id'];
      const recordingKeys = [...sourceKeys, 'record_occurrence_key', 'record_occurrence_etag'];
      const dashboardRecording = dialog.id === 'record-dose-dialog' && url.searchParams.has('record_medication_id');
      dialog.addEventListener('close', () => {
        if (dashboardRecording && (dialog.returnValue === 'recorded' || !dialog.isConnected)) return;
        if (dashboardRecording) {
          const current = new URL(window.location.href);
          const dashboardKeys = ['dashboard_person_id', 'dashboard_grouping', ...recordingKeys];
          if (current.pathname !== url.pathname ||
              dashboardKeys.some(key => current.searchParams.get(key) !== url.searchParams.get(key))) return;
          for (const key of recordingKeys) current.searchParams.delete(key);
          window.history.replaceState(window.history.state, '', current);
          const matches = link => {
            if (!link) return false;
            const destination = new URL(link.href);
            return destination.origin === url.origin && destination.pathname === url.pathname &&
              sourceKeys.every(key => url.searchParams.has(key) && destination.searchParams.get(key) === url.searchParams.get(key)) &&
              destination.searchParams.get('record_occurrence_key') === url.searchParams.get('record_occurrence_key') &&
              link.getClientRects().length > 0;
          };
          const trayAction = document.querySelector('#dashboard [data-dashboard-next-action] a[data-dashboard-action][href]');
          opener = matches(trayAction) ? trayAction : Array.from(document.querySelectorAll('#dashboard a[data-dashboard-action][href]')).find(matches);
        }
        opener?.focus();
        if (dashboardRecording && !opener?.closest('[data-dashboard-next-action]')) opener?.scrollIntoView({ block: 'center' });
      }, { once: true });
      dialog.querySelector('[data-dialog-error-focus]')?.focus();
    }
  }
});
