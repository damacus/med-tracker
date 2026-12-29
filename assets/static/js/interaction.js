function updateDoseReadiness(form) {
  if (form.dataset.doseCurrentAvailable !== 'true' || form.querySelector('[data-dose-confirm-current]') ||
      form.getAttribute('aria-busy') === 'true') return;
  const submit = form.querySelector('[type="submit"]');
  if (submit.hidden) return;
  const amount = form.querySelector('[name="actual_dose_amount"]');
  const unitNotice = form.querySelector('[data-dose-unit-changed]');
  if (!amount.validity.valueMissing || amount.validity.badInput) unitNotice.hidden = true;
  const offset = form.querySelector('[name="taken_at_offset"]');
  const ready = amount.validity.valid && form.querySelector('[name="taken_at"]').validity.valid &&
    (offset.disabled || offset.validity.valid);
  const status = form.querySelector('[data-dose-availability]');
  submit.disabled = !ready;
  const reason = unitNotice.hidden ? amount.validationMessage : '';
  const message = ready ? status.dataset.readyLabel : reason;
  status.hidden = !message;
  if (status.textContent !== message) status.textContent = message;
}

document.addEventListener('input', event => {
  const actual = event.target.closest('form[data-dose-preview-url] input[name="actual_dose_amount"]');
  if (actual) updateDoseReadiness(actual.form);
});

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
    if (unitChanged) form.querySelector('[data-dose-unit-changed]').hidden = false;
    form.querySelector('[data-actual-dose-unit]').textContent = updatedDose.dataset.doseUnit;
    form.querySelector('[name="dose_amount"]').value = updatedDose.dataset.doseAmount;
    form.querySelector('[name="expected_dose_amount"]').value = updatedDose.dataset.doseAmount;
    form.querySelector('[name="dose_unit"]').value = updatedDose.dataset.doseUnit;
    updatedDose.remove();
    form.querySelector('[data-dose-stale-alert]')?.setAttribute('hidden', '');
    updateDoseReadiness(form);
    const submit = form.querySelector('[type="submit"]');
    if (!actual.validity.valid) actual.focus();
    else if (!submit.disabled) submit.focus();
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
  form.dataset.doseCurrentAvailable = 'false';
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
    if (unitChanged) form.querySelector('[data-dose-unit-changed]').hidden = false;
    form.querySelector('[data-actual-dose-unit]').textContent = preview.unit;
    form.querySelector('[name="dose_amount"]').value = preview.amount;
    form.querySelector('[name="expected_dose_amount"]').value = preview.amount;
    form.querySelector('[name="dose_unit"]').value = preview.unit;
    form.querySelector('[data-dose-label]').textContent = preview.label;
    updateDoseReadiness(form);
  } catch {
    if (form.dataset.dosePreviewSequence !== String(sequence)) return;
    status.textContent = status.dataset.unavailableLabel;
  }
});

function measurementPreference(key, value) {
  try {
    if (value === undefined) return localStorage.getItem(key);
    localStorage.setItem(key, value);
  } catch {
    return null;
  }
}

function updateMeasurementUnit(group) {
  const unit = group.querySelector('[data-measurement-unit]');
  for (const compound of group.querySelectorAll('[data-compound]')) {
    const selected = compound.dataset.compound === unit.value;
    compound.hidden = !selected;
    const input = compound.querySelector('input');
    input.disabled = !selected;
    input.required = selected;
  }
}

function previewMeasurementType(form, kind) {
  form.querySelector('[data-measurement-kind]').value = kind;
  for (const group of form.querySelectorAll('[data-measurement-fields]')) {
    const selected = group.dataset.measurementFields === kind;
    group.disabled = !selected;
    group.hidden = !selected;
    if (!selected) continue;
    const unit = group.querySelector('[data-measurement-unit]');
    if (unit && !form.hasAttribute('data-preserve-units')) {
      const saved = measurementPreference('measurement-unit:' + form.dataset.viewer + ':' + kind);
      if (Array.from(unit.options).some(option => option.value === saved)) unit.value = saved;
    }
    updateMeasurementUnit(group);
  }
}

document.addEventListener('change', event => {
  const form = event.target.closest('form[data-measurement-form]');
  if (!form) return;
  if (event.target.matches('[data-measurement-type]')) {
    previewMeasurementType(form, event.target.value);
  }
  if (event.target.matches('[data-measurement-unit]')) {
    const group = event.target.closest('[data-measurement-fields]');
    updateMeasurementUnit(group);
    measurementPreference(
      'measurement-unit:' + form.dataset.viewer + ':' + group.dataset.measurementFields,
      event.target.value
    );
  }
});

document.addEventListener('click', event => {
  const edit = event.target.closest('[data-edit-reading]');
  if (edit) {
    const form = edit.form;
    form.querySelector('[data-weight-check]').hidden = true;
    form.querySelector('[name="save_anyway"]').value = 'false';
    form.querySelector('[data-save-anyway]').textContent = form.querySelector('[data-save-anyway]').dataset.saveLabel;
    edit.hidden = true;
    form.querySelector('[data-measurement-fields="body_weight"] input').focus();
  }
});

function activateMeasurementCatalogue(catalogue) {
  const search = document.querySelector('[data-measurement-search]');
  const term = search.querySelector('input');
  search.hidden = false;
  const rows = Array.from(catalogue.children);
  const empty = document.querySelector('[data-measurement-empty]');
  const favourites = row => 'measurement-favourite:' + catalogue.dataset.viewer + ':' +
    catalogue.dataset.person + ':' + row.dataset.catalogueKind;

  function refresh() {
    const query = term.value.trim().toLocaleLowerCase();
    const matching = rows.filter(row => row.querySelector('a').textContent.toLocaleLowerCase().includes(query));
    const preferred = rows.filter(row => measurementPreference(favourites(row)) === 'yes');
    const order = new Set([...preferred, ...rows]);
    const focused = document.activeElement;
    for (const row of order) {
      const starred = preferred.includes(row);
      const button = row.querySelector('[data-measurement-favourite]');
      button.setAttribute('aria-pressed', String(starred));
      button.firstElementChild.textContent = starred ? '★' : '☆';
      row.hidden = !matching.includes(row);
      catalogue.append(row);
    }
    if (catalogue.contains(focused)) focused.focus();
    empty.hidden = matching.length > 0;
  }

  for (const row of rows) {
    const button = row.querySelector('[data-measurement-favourite]');
    button.hidden = false;
    button.addEventListener('click', () => {
      const key = favourites(row);
      measurementPreference(key, measurementPreference(key) === 'yes' ? 'no' : 'yes');
      refresh();
    });
  }
  term.addEventListener('input', refresh);
  refresh();
}

document.addEventListener('DOMContentLoaded', () => {
  for (const picker of document.querySelectorAll('[data-measurement-picker]')) {
    picker.hidden = false;
    const type = picker.querySelector('[data-measurement-type]');
    previewMeasurementType(type.form, type.value);
  }
  for (const catalogue of document.querySelectorAll('[data-measurement-catalogue]')) {
    activateMeasurementCatalogue(catalogue);
  }
  if (new URLSearchParams(window.location.search).get('refill') === 'true') {
    document.getElementById('refill-inventory-dialog')?.setAttribute('data-dialog-auto-open', '');
  }
  for (const dialog of document.querySelectorAll('dialog[data-dialog-auto-open]')) {
    if (dialog instanceof HTMLDialogElement) {
      dialog.showModal();
      const opener = document.querySelector('[data-dialog-open="' + dialog.id + '"]');
      dialog.addEventListener('close', () => opener?.focus(), { once: true });
      dialog.querySelector('[data-dialog-error-focus]')?.focus();
    }
  }
});
