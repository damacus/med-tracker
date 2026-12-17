import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';

const read = path => readFileSync(path, 'utf8');

test('personal timeline removes clinical rows before browser restore and requests a fresh document', () => {
  const events = new Map();
  let rows = ['Fictional private row'];
  let reloads = 0;
  const state = {};
  const root = {
    querySelector: () => null,
    addEventListener: () => {},
    replaceChildren() { rows = []; },
  };
  const document = {
    activeElement: null,
    addEventListener() {},
    querySelector: selector => selector.includes('template') ? null : root,
    getElementById: () => null,
  };
  const window = { addEventListener: (event, listener) => events.set(event, listener) };
  const code = read('assets/static/js/care-history-restore.js');
  runInNewContext(code, {
    document,
    window,
    history: { state, replaceState: () => {} },
    location: { hash: '', reload() { reloads++; } },
  });
  events.get('pagehide')?.({});
  assert.deepEqual(rows, [], 'the stored document must contain no clinical rows');
  events.get('pageshow')?.({ persisted: true });
  assert.equal(reloads, 1);
  assert.deepEqual(rows, []);
});

test('personal timeline mounts a delayed response only after its current authority is confirmed', async () => {
  const code = read('assets/static/js/care-history-restore.js');
  for (const status of [204, 403]) {
    let answer;
    let requests = 0;
    const shell = {
      dataset: { timelineCheck: '/profile/care-history/1/timeline/authority', timelineState: 'original' },
      addEventListener() {},
      contains: () => false,
      replaceChildren(...nodes) { this.nodes = nodes; },
      nodes: [],
    };
    const template = {
      content: {
        cloneNode: () => 'Fictional private row',
        replaceChildren() {},
      },
      remove() {},
    };
    const document = {
      addEventListener() {},
      querySelector: selector => selector.includes('template') ? template :
        selector === '[data-private-care-history]' ? shell : null,
      getElementById: () => null,
    };
    runInNewContext(code, {
      window: { addEventListener() {} },
      document, AbortController,
      history: {}, location: { hash: '' },
      fetch: () => { requests++; return new Promise(resolve => { answer = resolve; }); },
    });
    assert.equal(requests, 1, 'first paint requires a fresh server check');
    assert.deepEqual(shell.nodes, []);
    answer({ status });
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(shell.nodes.includes('Fictional private row'), status === 204);
  }
});

test('shared chrome links to canonical Profile and has one Administration entry', () => {
  const links = read('assets/views/components/shell-links.html');
  const sidebar = read('assets/views/components/app-sidebar.html');
  const shell = read('src/controllers/shell.rs');
  assert.match(links, /href="\/profile" data-section="profile"/);
  assert.match(sidebar, /class="app-sidebar-person" href="\/profile"/);
  assert.doesNotMatch(links, /platform_url|platform_administration/);
  assert.doesNotMatch(shell, /"\/platform\/users"/);
});

test('household chrome requires the complete authorised shell rather than a slug', () => {
  const base = read('assets/views/layouts/base.html');
  assert.doesNotMatch(base, /{% if slug(?: %}| or standalone_navigation)/);
  assert.match(base, /{% if shell %} class="app-household"/);
  assert.match(base, /{% if shell %}{% include "components\/app-sidebar.html" %}/);
  const navigation = read('assets/views/components/app-navigation.html');
  assert.doesNotMatch(navigation, /{% if slug %}<a[^>]+data-global-search-trigger/);
  const support = read('src/controllers/platform/support.rs').split('fn render_read(')[1].split('\nfn ')[0];
  assert.doesNotMatch(support, /data\["slug"\]/);
});

test('optional shell decoration classifies authority failures without swallowing unavailable errors', () => {
  const source = read('src/controllers/shell.rs');
  const fallback = source.split('fn optional_shell_error<T>(')[1]?.split('\npub(crate) struct ShellView')[0];
  assert.ok(fallback, 'typed optional-shell classification is missing');
  for (const denial of ['Unauthenticated', 'Forbidden', 'NotFound', 'InsufficientScope']) {
    assert.ok(fallback.includes(`AuthenticationError::${denial}`), `${denial} is unclassified`);
  }
  assert.match(fallback, /=> Ok\(None\)/);
  assert.match(fallback, /AuthenticationError::Unavailable => Err\(Box::new\(authentication_error\(error\)\)\)/);
  assert.doesNotMatch(fallback, /_\s*=>\s*Ok\(None\)|\.status\(\)/);
  const strictLoad = source.split('pub(super) async fn load(')[1].split('\nasync fn load_authorized(')[0];
  assert.match(strictLoad, /begin\(ctx, session, slug, request_id\)[\s\S]*map_err\(authentication_error\)/);
});

test('shared sidebar and shortcut administration URLs retain the validated page language suffix', () => {
  const render = read('src/controllers/shell.rs').split('impl ViewRenderer for ShellView')[1];
  assert.match(render, /data\s*\.get\("language_suffix"\)/);
  assert.match(render, /link\.id == "administration"[\s\S]*link\.href\.push_str\(language_suffix\)/);
  assert.ok(render.indexOf('link.href.push_str(language_suffix)') < render.indexOf('let sidebar ='));
  assert.doesNotMatch(render, /query\(\)|parts\.uri/);
});

test('profile reader dispatch retains its selected presentation when optional frame authentication fails', () => {
  const shell = read('src/controllers/shell.rs');
  const accessor = shell.split('fn profile_presentation(')[1].split('\n    pub(crate) fn profile_destination')[0];
  assert.match(accessor, /self\.presentation\.as_ref\(\)/);
  assert.doesNotMatch(accessor, /self\.flow/);
  const frame = read('src/controllers/profile/dialogs.rs').split('pub(crate) async fn load(')[1].split('pub(crate) fn render(')[0];
  assert.match(frame, /Result<Option<Self>, Box<Response>>/);
  assert.match(frame, /AuthenticationError::Unauthenticated[\s\S]*return Ok\(None\)/);
  assert.match(frame, /Err\(error @ AuthenticationError::Unavailable\)\s*=>\s*\{?\s*return Err\(Box::new\(authentication_error\(error\)\)\)/);
  assert.doesNotMatch(frame, /Err\(_\).*Ok\(None\)/);
  const history = read('src/controllers/profile/account_profile/history.rs');
  assert.match(history, /Err\(error\) => return refused\(ctx, None, request_id, authentication_error\(error\)\)\.await/);
  assert.match(history, /deny_personal_history/);
});
