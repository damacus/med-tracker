(() => {
  const root = document.querySelector('[data-medication-wizard]');
  if (!root) return;
  root.closest('dialog')?.addEventListener('close', () => {
    window.location.assign(root.querySelector('a.link').href);
  });
  const form = root.querySelector('form');
  const stages = [...root.querySelectorAll('[data-stage]')];
  const next = root.querySelector('[data-continue]');
  const back = root.querySelector('[data-back]');
  const save = root.querySelector('[data-save]');
  const scheduleReminders = root.querySelector('[data-schedule-reminders]');
  const errorSummary = root.querySelector('[data-dialog-error-focus]');
  const field = name => form.elements[name];
  const value = name => field(name)?.value || '';
  const personContext = root.querySelector('[data-wizard-person-context]');
  const plan = name => root.querySelector('[data-plan-input="' + name + '"]')?.value || '';
  let stage = Math.min(Math.max(Number(value('wizard_step')) || 0, 0), stages.length - 1);
  let reviewed = false;
  let savedEndDate = value('end_date');
  let defaultedEndDate = false;
  let previousScheduleType = value('schedule_type');
  const needsEndDate = kind => !['daily', 'multiple_daily', 'prn'].includes(kind);
  function updatePersonContext() {
    if (!personContext) return;
    personContext.querySelector('[data-wizard-draft-medicine]').textContent = value('name').trim();
    for (const group of personContext.querySelectorAll('[data-wizard-assignment-person]')) {
      group.hidden = group.dataset.wizardAssignmentPerson !== value('person_id');
    }
  }
  function show(focusTarget = stages[stage].querySelector('h2')) {
    stages.forEach((element, index) => { element.hidden = index !== stage; });
    root.querySelectorAll('.step').forEach((element, index) => {
      element.classList.toggle('step-primary', index <= stage);
      if (index === stage) element.setAttribute('aria-current', 'step');
      else element.removeAttribute('aria-current');
    });
    back.hidden = stage === 0;
    next.hidden = stage === stages.length - 1;
    save.hidden = stage !== stages.length - 1;
    field('wizard_step').value = String(stage);
    if (stage === 1) updatePersonContext();
    focusTarget.focus();
  }
  function shifted(time, hours) {
    const match = /^(\d{2}):(\d{2})$/.exec(time);
    if (!match) return '';
    const minutes = (Number(match[1]) * 60 + Number(match[2]) + hours * 60) % 1440;
    return String(Math.floor(minutes / 60)).padStart(2, '0') + ':' + String(minutes % 60).padStart(2, '0');
  }
  function schedule() {
    const kind = value('schedule_type');
    const subject = value('person_id');
    const daily = ['daily', 'multiple_daily'].includes(kind);
    const personalSchedule = daily && !['vitamin','mineral','supplement'].includes(value('category').toLowerCase());
    let slots = [];
    for (const group of root.querySelectorAll('[data-person-slots]')) {
      const active = personalSchedule && group.dataset.personSlots === subject;
      group.hidden = group.disabled = !active;
      if (!active) continue;
      slots = [...group.querySelectorAll('[data-dose-slot]:checked')];
      for (const row of group.querySelectorAll('[data-dose-slot-row]')) {
        const selected = row.querySelector('[data-dose-slot]').checked;
        const time = row.querySelector('[data-slot-time]');
        row.dataset.selected = String(selected);
        time.disabled = !selected;
        time.required = selected && !time.readOnly;
      }
    }
    const count = Math.min(Math.max(Number(plan('count')) || 2, 1), 12);
    const hours = Number(plan('hours')) || 12;
    const first = plan('first');
    const second = plan('second');
    const timing = {
      multiple_daily: { frequency: count === 1 ? 'Once daily' : count === 2 ? 'Twice daily' : count === 3 ? 'Three times daily' : count + ' times daily', max: String(count), hours: String(hours), cycle: 'daily', times: count === 1 ? [first] : count === 2 ? [first, second] : Array.from({ length: count }, (_, index) => shifted(first, hours * index)) },
      daily: { frequency: 'Once daily', max: '1', hours: '24', cycle: 'daily', times: [plan('daily-time')] },
      weekly: { frequency: 'Once weekly', max: '1', hours: '168', cycle: 'weekly', times: [plan('weekly-time')] },
      specific_dates: { frequency: 'Specific dates', max: '1', hours: '24', cycle: 'daily', times: [] },
      prn: { frequency: 'As needed', max: plan('prn-max'), hours: plan('prn-hours'), cycle: 'daily', times: [] },
      tapering: { frequency: 'Tapering schedule', max: '1', hours: '24', cycle: 'daily', times: [] }
    }[kind];
    if (slots.length) {
      timing.max = String(slots.length);
      timing.hours = '';
      timing.frequency = kind === 'daily' ? 'Once daily' : slots.length + ' times daily';
      timing.times = [];
    }
    field('frequency').value = timing.frequency;
    field('max_daily_doses').value = timing.max;
    field('min_hours_between_doses').value = timing.hours;
    field('dose_cycle').value = timing.cycle;
    field('times').value = timing.times.filter(Boolean).join(', ');
    for (const day of ['monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday', 'sunday']) {
      field('weekday_' + day).checked = kind === 'weekly' && day === plan('weekly-day');
    }
    if (kind !== 'specific_dates') field('dates').value = '';
    const endDate = field('end_date');
    const supplement = ['vitamin', 'mineral', 'supplement'].includes(value('category').toLowerCase());
    const createsSchedule = Boolean(value('person_id')) && kind !== 'prn' && !supplement;
    scheduleReminders.hidden = scheduleReminders.disabled = !createsSchedule;
    field('start_date').required = createsSchedule;
    endDate.required = createsSchedule && needsEndDate(kind);
    if (kind !== previousScheduleType) {
      if (kind === 'prn') {
        savedEndDate = endDate.value;
        endDate.value = '';
      } else if (previousScheduleType === 'prn') {
        endDate.value = savedEndDate;
      }
      if (needsEndDate(kind) && !endDate.value) {
        endDate.value = endDate.dataset.finiteDefault;
        defaultedEndDate = true;
      } else if (!needsEndDate(kind) && defaultedEndDate) {
        endDate.value = '';
        savedEndDate = '';
        defaultedEndDate = false;
      }
      previousScheduleType = kind;
    }
    root.querySelectorAll('[data-schedule-panel]').forEach(panel => { panel.hidden = panel.dataset.schedulePanel !== kind || slots.length > 0; });
    if (slots.length) {
      timing.times = slots.map(slot => {
        const label = slot.labels[0].textContent.trim();
        const time = slot.closest('[data-dose-slot-row]').querySelector('[data-slot-time]').value;
        return time ? `${label} (${time})` : label;
      });
    }
    return timing;
  }
  function valid() {
    for (const input of stages[stage].querySelectorAll('input,select,textarea')) {
      if (input.type === 'hidden' || input.closest('[data-schedule-panel]')?.hidden) continue;
      if (!input.reportValidity()) return false;
    }
    if (stage === 1 && !reviewed) {
      root.querySelector('[data-plan-summary]').textContent = root.dataset.reviewRequired;
      root.querySelector('[data-review-plan]').focus();
      return false;
    }
    return true;
  }
  function readOptions(input) {
    try {
      const parsed = JSON.parse(input || '[]');
      return Array.isArray(parsed) ? parsed.slice(0, 10) : [];
    } catch {
      return [];
    }
  }
  let extras = value('extra_options') ? readOptions(value('extra_options')) : readOptions(value('suggested_doses')).slice(1);
  function persistOptions() {
    extras = [...root.querySelectorAll('[data-extra-option]')].map((fieldset, index) => ({
      ...extras[index],
      amount: fieldset.querySelector('[data-option-field="amount"]').value,
      unit: fieldset.querySelector('[data-option-field="unit"]').value,
      frequency: fieldset.querySelector('[data-option-field="frequency"]').value,
      current_supply: fieldset.querySelector('[data-option-field="current_supply"]').value,
      reorder_threshold: fieldset.querySelector('[data-option-field="reorder_threshold"]').value
    }));
    field('extra_options').value = JSON.stringify(extras);
  }
  function renderOptions() {
    const container = root.querySelector('[data-extra-options]');
    container.replaceChildren();
    extras.forEach((option, index) => {
      const group = document.createElement('fieldset');
      group.dataset.extraOption = String(index);
      group.className = 'grid gap-2 rounded-box border border-base-300 p-4';
      const legend = document.createElement('legend');
      legend.textContent = root.dataset.extraOptionLabel.replace('%{number}', index + 2);
      group.append(legend);
      for (const [key, label, type] of [['amount', root.dataset.extraAmount, 'number'], ['unit', root.dataset.extraUnit, 'text'], ['frequency', root.dataset.extraFrequency, 'text'], ['current_supply', root.dataset.extraCurrentSupply, 'number'], ['reorder_threshold', root.dataset.extraReorderThreshold, 'number']]) {
        const id = 'extra-option-' + index + '-' + key;
        const caption = document.createElement('label');
        caption.htmlFor = id;
        caption.textContent = label;
        const input = document.createElement('input');
        input.id = id;
        input.dataset.optionField = key;
        input.type = type;
        input.className = 'input w-full';
        input.value = String(option[key] ?? '');
        if (type === 'number') { input.min = key === 'amount' ? '0.01' : '0'; input.step = '0.01'; }
        if (key === 'amount' || key === 'unit' || key === 'frequency') input.required = true;
        group.append(caption, input);
      }
      const remove = document.createElement('button');
      remove.type = 'button';
      remove.className = 'btn btn-ghost w-fit';
      remove.textContent = root.dataset.removeDoseOption.replace('%{number}', index + 2);
      remove.addEventListener('click', () => {
        persistOptions();
        extras.splice(index, 1);
        renderOptions();
        (container.querySelectorAll('[data-extra-option]')[Math.min(index, extras.length - 1)]?.querySelector('input') || root.querySelector('[data-add-option]')).focus();
      });
      group.append(remove);
      container.append(group);
    });
    field('extra_options').value = JSON.stringify(extras);
  }
  root.querySelector('[data-extra-options]').addEventListener('input', persistOptions);
  root.querySelector('[data-add-option]').addEventListener('click', () => {
    persistOptions();
    if (extras.length >= 10) return;
    extras.push({ amount: '', unit: value('dose_unit') || 'tablet', frequency: value('frequency') || root.dataset.asDirected, default_max_daily_doses: Number(value('max_daily_doses')) || 1, default_min_hours_between_doses: Number(value('min_hours_between_doses')) || 0, default_dose_cycle: value('dose_cycle') || 'daily', current_supply: '', reorder_threshold: '0' });
    renderOptions();
    root.querySelector('[data-extra-option]:last-child input')?.focus();
  });
  renderOptions();
  errorSummary?.addEventListener('click', event => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const link = event.target.closest('a[href^="#"]');
    if (!link) return;
    const target = document.getElementById(link.hash.slice(1));
    const targetStage = stages.findIndex(element => element.contains(target));
    if (targetStage === -1) return;
    event.preventDefault();
    stage = targetStage;
    show(target.closest('[data-schedule-panel]')?.hidden ? field('schedule_type') : target);
  });
  next.addEventListener('click', () => { if (valid()) { stage++; show(); } });
  back.addEventListener('click', () => { stage--; show(); });
  field('end_date').addEventListener('input', () => { defaultedEndDate = false; });
  stages[1].addEventListener('input', () => { reviewed = false; schedule(); });
  if (personContext) field('person_id').addEventListener('change', updatePersonContext);
  stages[1].addEventListener('change', () => { reviewed = false; schedule(); });
  root.querySelector('[data-review-plan]').addEventListener('click', () => {
    const timing = schedule();
    const person = field('person_id').selectedOptions[0]?.textContent;
    const weekly = value('schedule_type') === 'weekly';
    const weekday = weekly ? root.querySelector('[data-plan-input="weekly-day"]').selectedOptions[0]?.textContent : '';
    const frequency = weekly ? root.dataset.frequencyWeekly : field('schedule_type').selectedOptions[0]?.textContent;
    const dates = value('end_date') ? root.dataset.dateRange.replace('%{start}', value('start_date')).replace('%{end}', value('end_date')) : value('start_date');
    root.querySelector('[data-plan-summary]').textContent = [value('dose_amount') + ' ' + value('dose_unit'), frequency, weekday, timing.times.join(', '), person, dates].filter(Boolean).join(' · ');
    reviewed = true;
  });
  root.querySelector('[data-add-date]').addEventListener('click', () => {
    const date = plan('specific-date');
    if (!date) return;
    const dates = value('dates').split(',').map(item => item.trim()).filter(Boolean);
    if (!dates.includes(date)) dates.push(date);
    field('dates').value = dates.sort().join(', ');
    root.querySelector('[data-specific-dates-list]').textContent = dates.join(', ');
    root.querySelector('[data-plan-input="specific-date"]').value = '';
    reviewed = false;
  });
  form.addEventListener('submit', event => {
    schedule();
    persistOptions();
    if (stage !== 3 || !valid()) { event.preventDefault(); return; }
    for (const input of form.querySelectorAll('input,select,textarea')) {
      if (input.type === 'hidden' || input.closest('[data-schedule-panel]')?.hidden) continue;
      if (!input.checkValidity()) {
        event.preventDefault();
        stage = stages.findIndex(element => element.contains(input));
        show();
        input.reportValidity();
        return;
      }
    }
    save.disabled = true;
  });
  root.querySelector('[data-specific-dates-list]').textContent = value('dates');
  schedule();
  show(errorSummary ?? undefined);
  next.disabled = false;
})();
