import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import test from 'node:test';

test('only the selected entry kind contributes its fields', () => {
  const control = kind => ({ dataset: { entrySection: kind }, disabled: false });
  const observation = control('observation');
  const contact = control('care_contact');
  const select = { value: 'note', addEventListener(_, listener) { this.change = listener; } };
  const form = { querySelector: () => select, querySelectorAll: () => [observation, contact] };
  runInNewContext(readFileSync('assets/static/js/health-episodes.js', 'utf8'), {
    document: { querySelectorAll: () => [form] },
  });
  assert.equal(observation.disabled, true);
  assert.equal(contact.disabled, true);
  select.value = 'care_contact';
  select.change();
  assert.equal(observation.disabled, true);
  assert.equal(contact.disabled, false);
});
