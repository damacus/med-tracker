import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import vm from 'node:vm';

test('the app uses a shared wordmark for the web shell and installable app', async () => {
  const layout = await readFile('assets/views/layouts/base.html', 'utf8');
  assert.ok(layout.includes('{{ wordmark }}'));
  const report = await readFile('assets/views/reports/pdf_base.html', 'utf8');
  assert.ok(report.includes('labels.app.name'));
  const sidebar = await readFile('assets/views/components/app-sidebar.html', 'utf8');
  assert.ok(!sidebar.includes('>M</span>'));
  const manifest = JSON.parse(await readFile('assets/pwa/manifest.webmanifest.template', 'utf8'));
  assert.equal(manifest.name, 'PRODUCT_WORDMARK');
  assert.equal(manifest.short_name, 'PRODUCT_SHORT_NAME');
});

test('the public shell advertises an account-neutral standalone application', async () => {
  const layout = await readFile('assets/views/layouts/base.html', 'utf8');
  assert.match(layout, /rel="manifest"[^>]*href="\/manifest\.webmanifest"/);
  const manifest = JSON.parse(await readFile('assets/pwa/manifest.webmanifest.template', 'utf8'));
  assert.equal(manifest.id, '/');
  assert.equal(manifest.start_url, '/');
  assert.equal(manifest.scope, '/');
  assert.equal(manifest.display, 'standalone');
  for (const size of ['192x192', '512x512']) {
    assert.ok(manifest.icons.some(icon => icon.sizes === size && icon.type === 'image/png'));
  }
  assert.ok(manifest.icons.some(icon => icon.purpose === 'maskable'));
});

test('offline recovery is limited to failed page navigations', async () => {
  const handlers = new Map();
  const self = { addEventListener: (type, listener) => handlers.set(type, listener), location: { origin: 'https://example.test' } };
  const context = { self, URL, Response, fetch: async () => { throw new TypeError('offline'); } };
  const worker = await readFile('assets/pwa/profile-push-worker.js.template', 'utf8');
  vm.runInNewContext(worker.replaceAll('PRODUCT_WORDMARK', 'The Medicine Tin'), context);
  const handler = handlers.get('fetch');
  assert.equal(typeof handler, 'function');
  let result;
  handler({ request: { method: 'GET', mode: 'navigate', url: 'https://example.test/households/one' }, respondWith: promise => { result = promise; } });
  assert.match(await (await result).text(), /Connect to the internet to use The Medicine Tin/);
  result = undefined;
  handler({ request: { method: 'POST', mode: 'cors', url: 'https://example.test/api/v1/doses' }, respondWith: promise => { result = promise; } });
  assert.equal(result, undefined);
  let apiOptions;
  context.fetch = async (_, options) => { apiOptions = options; return new Response('Forbidden', { status: 403 }); };
  handler({ request: { method: 'GET', mode: 'navigate', url: 'https://example.test/api/v1/doses' }, respondWith: promise => { result = promise; } });
  assert.equal((await result).status, 403);
  assert.equal(apiOptions.cache, 'no-store');
  context.fetch = async (_, options) => { assert.equal(options.cache, 'no-store'); return new Response('Forbidden', { status: 403 }); };
  handler({ request: { method: 'GET', mode: 'navigate', url: 'https://example.test/households/one' }, respondWith: promise => { result = promise; } });
  assert.equal((await result).status, 403);
});
