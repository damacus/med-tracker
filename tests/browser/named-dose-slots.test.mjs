import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';

test('schedule settings offer labelled slot choices and a person-specific time editor', async () => {
  const template = await readFile(new URL('../../assets/views/treatments/form.html', import.meta.url), 'utf8');
  assert.ok(template.includes('name="slot_{{ slot.name }}"'));
  assert.ok(template.includes('/people/{{ person_id }}/dose-slots'));
});

test('onboarding shows one aligned time field for every named slot', async () => {
  const template = await readFile(new URL('../../assets/views/medications/wizard.html', import.meta.url), 'utf8');
  assert.match(template, /data-dose-slot-row/);
  assert.match(template, /data-slot-time[^>]+aria-labelledby=/);
  assert.doesNotMatch(template, /data-missing-slot/);
});
