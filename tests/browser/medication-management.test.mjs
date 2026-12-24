import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import test from 'node:test';

test('medicine panels accept only the current medicine and destination creation routes', async () => {
  const { medicationUrl } = await import('../../assets/static/js/medication-management.js');
  const medicine = new URL('https://example.test/households/home/medications/12');
  for (const suffix of ['', '/edit', '/move', '/dosage_options', '/dosage_options/3/edit', '/dosage_options/3/destroy']) {
    assert.ok(medicationUrl(medicine.pathname + suffix, medicine));
  }
  for (const path of ['/households/other/medications/12/edit', '/households/home/medications/13/edit', '/platform/users', 'https://other.test/households/home/medications/12/edit', '/households/home/medications/12/../../people']) {
    assert.equal(medicationUrl(path, medicine), null);
  }
  assert.ok(medicationUrl('/households/home/locations/new', medicine));
  assert.ok(medicationUrl('/households/home/locations', medicine));
});

test('a failed medicine edit keeps the draft and allows one explicit retry', async () => {
  const listeners = new Map();
  const alerts = [];
  const submissions = [];
  const url = new URL('https://example.test/households/home/medications/12');
  const submit = { disabled: false };
  const cancel = { disabled: false };
  const unavailable = { disabled: true };
  const form = { method: 'post', action: url.href, draft: 'Edited medicine' };
  const target = {
    contains: element => element === form,
    querySelector: () => ({}),
    querySelectorAll: () => [submit, cancel, unavailable],
    setAttribute() {},
    removeAttribute() {},
    replaceChildren() {},
    append: element => alerts.push(element),
  };
  const host = {
    dataset: { medicationManagement: url.pathname, cancel: 'Cancel', uncertain: 'Check whether your changes were saved.' },
    addEventListener: (type, listener) => listeners.set(type, listener),
    querySelector: selector => ({
      '[data-medication-inline]': target,
      '[data-medication-options]': {},
      '[data-medication-move-dialog]': { contains: () => false, addEventListener() {} },
      '[data-medication-status]': {},
    })[selector],
  };
  const redirects = [];
  let receipt = url.pathname;
  const modes = [];
  const response = (status, href) => ({
    status,
    url: href,
    ok: status === 200,
    headers: new Headers({ 'content-type': 'text/html' }),
    text: async () => 'private server details',
  });
  const source = readFileSync(new URL('../../assets/static/js/medication-management.js', import.meta.url), 'utf8');
  runInNewContext(source.replaceAll('export function', 'function'), {
    URL, URLSearchParams, AbortController,
    location: { origin: url.origin, href: url.href, replace: href => redirects.push(href) },
    window: { addEventListener() {} },
    document: {
      documentElement: { lang: 'en' },
      querySelector: () => host,
      createElement: () => ({ setAttribute() {}, focus() { this.focused = true; } }),
    },
    DOMParser: class {
      parseFromString() { return { querySelector: () => ({ querySelector: () => null, querySelectorAll: () => [] }) }; }
    },
    FormData: class { constructor(draftForm) { return [['medicine[name]', draftForm.draft]]; } },
    fetch: async (href, options) => {
      if (options.method !== 'POST') return response(200, href.href);
      submissions.push(options.body.get('medicine[name]'));
      modes.push([options.redirect, options.headers['X-MedTracker-Medication-Save']]);
      if (submissions.length === 1) return response(503, href.href);
      if (typeof receipt === 'number') return response(receipt, href.href);
      return { status: 204, url: href.href, headers: new Headers(receipt === null ? {} : { Location: receipt }) };
    },
  });
  const link = {
    href: url.href + '/edit',
    dataset: { medicationPanel: 'edit' },
    closest: () => null,
    hasAttribute: () => false,
    setAttribute() {},
  };
  const settle = () => new Promise(resolve => setImmediate(resolve));
  listeners.get('click')({ button: 0, target: { closest: selector => selector === 'a[href]' ? link : null }, preventDefault() {} });
  await settle();
  const save = () => listeners.get('submit')({ target: form, preventDefault() {} });

  save();
  assert.equal(submit.disabled, true);
  assert.equal(cancel.disabled, true);
  await settle();
  assert.deepEqual(submissions, ['Edited medicine']);
  assert.equal(alerts.length, 1);
  assert.equal(alerts[0].textContent, host.dataset.uncertain);
  assert.equal(alerts[0].focused, true);
  assert.equal(form.draft, 'Edited medicine');
  assert.equal(submit.disabled, false);
  assert.equal(cancel.disabled, false);
  assert.equal(unavailable.disabled, true);

  save();
  await settle();
  assert.deepEqual(submissions, ['Edited medicine', 'Edited medicine']);
  assert.deepEqual(modes, [['manual', '1'], ['manual', '1']]);
  assert.deepEqual(redirects, [url.href]);
  for (receipt of [0, 200, null, '', '/login', url.pathname + '/edit', 'https://other.test' + url.pathname, '/households/elsewhere/medications/12']) {
    const before = alerts.length;
    save();
    await settle();
    assert.equal(alerts.length, before + 1);
    assert.deepEqual(redirects, [url.href]);
    assert.equal(alerts.at(-1).textContent, host.dataset.uncertain);
  }
});
