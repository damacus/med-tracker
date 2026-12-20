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

test('only closed referrals submit a closure reason and wording', () => {
  const closure = { hidden: false, disabled: false };
  const status = { value: 'planned', addEventListener(_, listener) { this.change = listener; } };
  const form = { elements: { status, closure } };
  runInNewContext(readFileSync('assets/static/js/referrals.js', 'utf8'), {
    document: { querySelector: () => form },
    window: { addEventListener() {} },
  });
  assert.ok(closure.hidden && closure.disabled);
  status.value = 'closed';
  status.change();
  assert.ok(!closure.hidden && !closure.disabled);
  status.value = 'attended';
  status.change();
  assert.ok(closure.hidden && closure.disabled);
});

test('returning to a private referral form requests a fresh page without replaying a submission', () => {
  const listeners = {};
  const visits = [];
  let cleared = false;
  const form = {
    elements: { status: { addEventListener() {} }, closure: {} },
    action: 'https://example.test/referrals?locale=en',
    closest: () => ({ replaceChildren() { cleared = true; } }),
  };
  runInNewContext(readFileSync('assets/static/js/referrals.js', 'utf8'), {
    document: { querySelector: () => form },
    window: { addEventListener(event, callback) { listeners[event] = callback; } },
    location: { replace(url) { visits.push(url); } },
  });
  listeners.pageshow({ persisted: false });
  assert.deepEqual(visits, []);
  listeners.pagehide();
  assert.ok(cleared);
  listeners.pageshow({ persisted: true });
  assert.deepEqual(visits, ['https://example.test/referrals?locale=en&form=true']);
});
