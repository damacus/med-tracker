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
    document: { querySelectorAll: selector => selector === '[data-entry-form]' ? [form] : [] },
  });
  assert.equal(observation.disabled, true);
  assert.equal(contact.disabled, true);
  select.value = 'care_contact';
  select.change();
  assert.equal(observation.disabled, true);
  assert.equal(contact.disabled, false);
});

test('the dose summary follows the current selection on load, change and history restoration', () => {
  const events = {};
  const listen = (event, callback) => { events[event] = callback; };
  const select = { selectedOptions: [{ textContent: 'First <dose>' }], addEventListener: listen };
  const output = {};
  const form = { querySelector: selector => selector === 'select' ? select : output };
  runInNewContext(readFileSync('assets/static/js/health-episodes.js', 'utf8'), {
    document: { querySelectorAll: selector => selector === '[data-dose-form]' ? [form] : [] },
    window: { addEventListener: listen },
  });
  assert.equal(output.textContent, 'First <dose>');
  select.selectedOptions = [{ textContent: 'Second dose' }];
  events.change();
  assert.equal(output.textContent, 'Second dose');
  select.selectedOptions = [];
  events.pageshow();
  assert.equal(output.textContent, '');
});

function referralPage() {
  const listeners = {};
  const visits = [];
  const checks = [];
  const closure = {};
  const status = { value: 'planned', addEventListener(_, listener) { this.change = listener; } };
  const form = { elements: { status, closure } };
  const message = { hidden: true };
  const template = { content: { replaceChildren() { template.empty = true; } }, remove() {} };
  const content = {
    hidden: true, dataset: { check: '/owner-check', fresh: '/add?form=true', viewer: 'opaque-viewer' },
    replaceChildren(fragment) { this.visible = !!fragment; },
    querySelector(selector) { return selector === 'form' ? form : null; },
  };
  const document = {
    visibilityState: 'visible',
    querySelector(selector) {
      if (selector === '[data-referral-form]') return form;
      if (selector === '[data-referrals]') return content;
      if (selector === 'template[data-referrals-template]') return template;
      return message;
    },
    addEventListener(event, callback) { listeners[event] = callback; },
  };
  runInNewContext(readFileSync('assets/static/js/referrals.js', 'utf8'), {
    document, window: { addEventListener(event, callback) { listeners[event] = callback; } },
    location: { replace(url) { visits.push(url); } },
    fetch(url, options) {
      assert.equal(url, '/owner-check');
      assert.equal(options.cache, 'no-store');
      assert.equal(options.redirect, 'error');
      checks.viewer = options.headers?.['X-Referral-Viewer'];
      return new Promise(resolve => checks.push(status => resolve({ status })));
    },
  });
  return { document, listeners, checks, visits, closure, status, content, message, template };
}

test('the referral privacy check carries the viewer of the original page', () => {
  assert.equal(referralPage().checks.viewer, 'opaque-viewer');
});

test('only closed referrals submit a closure reason and wording', async () => {
  const { closure, status, checks } = referralPage();
  checks.shift()(204);
  await new Promise(setImmediate);
  assert.ok(closure.hidden && closure.disabled);
  status.value = 'closed';
  status.change();
  assert.ok(!closure.hidden && !closure.disabled);
  status.value = 'attended';
  status.change();
  assert.ok(closure.hidden && closure.disabled);
});

test('a late check cannot reveal an old owner’s evidence or form', async () => {
  const { document, listeners, checks, content, message, template } = referralPage();
  assert.ok(content.hidden);
  document.visibilityState = 'hidden';
  listeners.visibilitychange();
  document.visibilityState = 'visible';
  listeners.visibilitychange();
  checks[1](403);
  checks[0](204);
  await new Promise(setImmediate);
  assert.ok(content.hidden && template.empty && !message.hidden);
});

test('private drafts hide on tab switch and browser history never replays a POST', async () => {
  const { document, listeners, checks, visits, content } = referralPage();
  checks.shift()(204);
  await new Promise(setImmediate);
  assert.ok(content.visible && !content.hidden);
  document.visibilityState = 'hidden';
  listeners.visibilitychange();
  assert.ok(content.hidden);
  document.visibilityState = 'visible';
  listeners.visibilitychange();
  assert.ok(content.hidden);
  checks.shift()(401);
  await new Promise(setImmediate);
  assert.ok(!content.visible);
  listeners.pagehide();
  listeners.pageshow({ persisted: true });
  assert.deepEqual(visits, ['/add?form=true']);
});

test('Health trails keep their person and link to the expected parent', () => {
  const view = path => readFileSync('assets/views/' + path + '.html', 'utf8');
  for (const name of ['conditions/index', 'conditions/show', 'conditions/form', 'health_events/entry_form',
    'health_events/form', 'people/weight-entry', 'people/measurements', 'people/measurement-overview']) {
    assert.match(view(name), /labels\.breadcrumb\.health/, name);
    assert.match(view(name), /person\.id/, name);
  }
  assert.match(view('people/measurements'), /parent=.*trends\.title/);
  assert.match(view('reports/measurements'), /history_url/);
});

test('recording links retain real destinations when dialogs are unavailable', () => {
  for (const [file, path] of [['people/weight-trend', 'entry_url'], ['health_events/record_actions', 'health_events/new']]) {
    const view = readFileSync('assets/views/' + file + '.html', 'utf8');
    const links = view.match(/<a [^>]*data-health-record[^>]*>/g) || [];
    assert.equal(links.length, file.startsWith('people') ? 1 : 2);
    assert.ok(links.every(link => link.includes('href=') && link.includes(path)));
  }
});

test('referral links carry household context from Health through each step', () => {
  const view = name => readFileSync('assets/views/' + name + '.html', 'utf8');
  assert.match(view('health_events/overview'), /referrals[^"]*household=/);
  for (const step of ['list', 'detail', 'form', 'privacy']) {
    for (const link of view('profile/referrals/' + step).matchAll(/(?:href|data-fresh|action)="({{ (?:base|action) }}[^"]*)"/g)) {
      assert.match(link[1], /household_query/, step);
    }
  }
});
