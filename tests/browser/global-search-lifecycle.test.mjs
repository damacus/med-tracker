import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import test from 'node:test';

function fixture({ native = true, enhanced = true, fetchResult, timers = { setTimeout, clearTimeout } } = {}) {
  let document;
  const queued = [];
  const searches = [];
  class Element {
    dataset = {};
    constructor() { this.children = []; this.attributes = new Map(); this.listeners = new Map(); this.textContent = ''; }
    setAttribute(name, value) { this.attributes.set(name, String(value)); }
    getAttribute(name) { return this.attributes.get(name) ?? null; }
    hasAttribute(name) { return this.attributes.has(name); }
    removeAttribute(name) { this.attributes.delete(name); }
    addEventListener(name, listener) { this.listeners.set(name, [...(this.listeners.get(name) || []), listener]); }
    dispatch(name, extra = {}) {
      for (const listener of this.listeners.get(name) || []) listener({ preventDefault() {}, currentTarget: this, ...extra });
    }
    focus(options) { document.activeElement = this; this.focusOptions = options; }
    getClientRects() { return [{}]; }
    querySelector() { return null; }
    querySelectorAll() { return []; }
    closest() { return null; }
    append(...children) { this.children.push(...children); }
    replaceChildren() { this.children = []; }
  }
  const search = new Element();
  search.textContent = 'Search';
  search.setAttribute('aria-label', 'Open global search');
  const hint = new Element();
  search.querySelector = selector => selector === 'kbd' ? hint : null;
  const summary = new Element();
  summary.setAttribute('aria-expanded', 'false');
  const disclosure = new Element();
  disclosure.open = false;
  disclosure.querySelector = selector => selector.includes('summary') ? summary : null;
  summary.click = () => { disclosure.open = !disclosure.open; };
  const navigation = new Element();
  navigation.id = 'sidebar-households';
  navigation.closest = selector => native && selector === 'details' ? disclosure : null;
  let navigationCloses = 0;
  if (enhanced || !native) navigation.close = () => {
    navigationCloses += 1;
    disclosure.open = false;
    navigation.removeAttribute('open');
    navigation.dispatch('close');
  };
  const panel = new Element();
  panel.dataset = { labelsReady: 'true', household: 'synthetic-household', loading: "Loading", error: "Search unavailable", retry: "Retry", noResults: "No results", searchUrl: '/households/synthetic-household/search.json' };
  panel.open = false;
  panel.showModal = () => { panel.open = true; };
  panel.close = () => { panel.open = false; queued.push(() => panel.dispatch('close')); };
  const input = new Element();
  const results = new Element();
  const status = new Element();
  const form = new Element();
  const close = new Element();
  panel.querySelector = selector => ({ '#global_search_query': input, '[data-global-search-results]': results, '[data-global-search-status]': status, '[data-global-search-form]': form })[selector];
  panel.querySelectorAll = () => [close];
  const events = new Element();
  document = {
    addEventListener: events.addEventListener.bind(events),
    dispatch(name, extra) { events.dispatch(name, { ...extra, currentTarget: document }); },
  };
  document.createElement = () => new Element();
  document.querySelector = () => panel;
  document.querySelectorAll = selector => {
    if (selector === '[data-global-search-trigger]') return [search];
    if (selector === '.app-navigation-panel') return [navigation];
    if (selector === '.app-navigation-panel[open]') return navigation.hasAttribute('open') ? [navigation] : [];
    if (selector.startsWith('[aria-controls=')) return selector.includes('aria-expanded="true"') && summary.getAttribute('aria-expanded') !== 'true' ? [] : [summary];
    return [];
  };
  runInNewContext(readFileSync('assets/static/js/global-search.js', 'utf8'), {
    document, Element, navigator: { platform: 'Linux' }, ...timers,
    AbortController, URL, location: { origin: 'https://example.test' },
    async fetch(url, { signal }) {
      searches.push({ url, signal });
      if (fetchResult) return fetchResult(signal);
      return { ok: true, json: async () => ({ results: [] }) };
    },
  });
  return {
    search, summary, disclosure, navigation, panel, input, document, searches, results, status,
    openSearch() { document.dispatch('keydown', { key: 'k', ctrlKey: true, currentTarget: document }); },
    escapeSearch() { panel.dispatch('cancel'); },
    deliverQueuedClose() { const callback = queued.shift(); assert.ok(callback, 'search close event was not queued'); callback(); },
    navigationCloses() { return navigationCloses; },
  };
}

test('Health commands reach personal history and referrals for this household', async () => {
  const paths = ['/profile/care-history/123', '/profile/care-history/123/referrals?household=synthetic-household&locale=en'];
  const results = [...paths, '/profile/care-history/123/referrals?household=other&locale=en', '/profile/security']
    .map(path => ({ type: 'command', path }));
  const ui = fixture({ fetchResult: () => ({ ok: true, json: async () => ({ results }) }) });
  ui.panel.dataset.typeCommand = 'Commands';
  ui.openSearch();
  await new Promise(setImmediate);
  assert.deepEqual(ui.results.children[0].children.slice(1).map(link => link.href), paths);
});

test('Ctrl+K closes a native household disclosure before its queued toggle updates mirrored state', () => {
  const ui = fixture();
  ui.summary.click();
  assert.equal(ui.navigation.hasAttribute('open'), false);
  assert.equal(ui.summary.getAttribute('aria-expanded'), 'false');
  ui.openSearch();
  assert.equal(ui.disclosure.open, false);
  assert.equal(ui.navigationCloses(), 1);
  assert.equal(ui.panel.open, true);
  assert.equal(ui.document.activeElement, ui.input);
  assert.equal(ui.searches[0].url.pathname, '/households/synthetic-household/search.json');
  assert.equal(ui.searches[0].url.searchParams.get('q'), '');
  ui.escapeSearch();
  assert.equal(ui.searches[0].signal.aborted, true);
  assert.equal(ui.document.activeElement, ui.summary);
  assert.equal(ui.summary.focusOptions.preventScroll, true);
});

test('a queued search close cannot close reopened search or move focus away from its input', () => {
  const ui = fixture();
  ui.search.focus();
  ui.openSearch();
  ui.escapeSearch();
  assert.equal(ui.panel.open, false);
  assert.equal(ui.document.activeElement, ui.search);
  ui.summary.click();
  ui.openSearch();
  assert.equal(ui.disclosure.open, false);
  ui.deliverQueuedClose();
  assert.equal(ui.panel.open, true);
  assert.equal(ui.document.activeElement, ui.input);
  ui.escapeSearch();
  assert.equal(ui.document.activeElement, ui.summary);
});

test('a closed native disclosure ignores a stale mirrored open marker', () => {
  const ui = fixture();
  ui.navigation.setAttribute('open', '');
  ui.summary.setAttribute('aria-expanded', 'true');
  ui.search.focus();
  ui.openSearch();
  assert.equal(ui.navigationCloses(), 0);
  ui.escapeSearch();
  assert.equal(ui.document.activeElement, ui.search);
});

test('legacy open navigation panels retain their close and return-focus behaviour', () => {
  const ui = fixture({ native: false });
  ui.navigation.setAttribute('open', '');
  ui.summary.setAttribute('aria-expanded', 'true');
  ui.openSearch();
  assert.equal(ui.navigationCloses(), 1);
  ui.escapeSearch();
  assert.equal(ui.document.activeElement, ui.summary);
});

test('search closes native navigation even when the optional navigation enhancement is unavailable', () => {
  const ui = fixture({ enhanced: false });
  ui.summary.click();
  ui.openSearch();
  assert.equal(ui.disclosure.open, false);
  assert.equal(ui.panel.open, true);
  ui.escapeSearch();
  assert.equal(ui.document.activeElement, ui.summary);
});

test('search closes the fallback disclosure when its native dialog was never opened', () => {
  const ui = fixture({ enhanced: false });
  ui.navigation.close = () => {};
  ui.summary.click();
  ui.openSearch();
  assert.equal(ui.disclosure.open, false);
  assert.equal(ui.panel.open, true);
});

function controlledTimers() {
  const pending = new Map();
  let id = 0;
  return {
    pending,
    setTimeout(callback, delay) {
      pending.set(++id, { callback, delay });
      return id;
    },
    clearTimeout(handle) { pending.delete(handle); },
    fire(delay) {
      const match = [...pending].find(([, timer]) => timer.delay === delay);
      assert.ok(match, `expected a ${delay}ms timer`);
      pending.delete(match[0]);
      match[1].callback();
    },
  };
}

function untilAborted(signal) {
  return new Promise((_, reject) => {
    signal.addEventListener('abort', () => reject(signal.reason), { once: true });
  });
}

test('stalled search body times out and Retry keeps the query', async () => {
  const timers = controlledTimers();
  let requests = 0;
  const ui = fixture({ timers, fetchResult: signal => ({
    ok: true,
    json: () => ++requests === 2 ? untilAborted(signal) : { results: [] },
  }) });
  ui.openSearch();
  await new Promise(setImmediate);
  ui.input.value = 'synthetic query';
  ui.input.dispatch('input');
  timers.fire(150);
  await new Promise(setImmediate);
  timers.fire(15000);
  await new Promise(setImmediate);
  assert.equal(ui.status.textContent, 'Search unavailable');
  assert.equal(ui.input.value, 'synthetic query');
  assert.equal(timers.pending.size, 0);
  const retry = ui.results.children.at(-1);
  assert.equal(retry.textContent, 'Retry');
  retry.dispatch('click');
  await new Promise(setImmediate);
  assert.equal(ui.searches.at(-1).url.searchParams.get('q'), 'synthetic query');
  assert.equal(ui.status.textContent, 'No results');
  assert.equal(timers.pending.size, 0);
});

test('superseding and closing a stalled search clear its timeout without showing an error', async () => {
  const timers = controlledTimers();
  const late = [];
  const ui = fixture({ timers, fetchResult: () => ({
    ok: true,
    json: () => new Promise(resolve => late.push(resolve)),
  }) });
  ui.openSearch();
  await new Promise(setImmediate);
  ui.input.value = 'replacement';
  ui.input.dispatch('input');
  assert.equal(ui.searches[0].signal.aborted, true);
  assert.deepEqual([...timers.pending.values()].map(timer => timer.delay), [150]);

  timers.fire(150);
  await new Promise(setImmediate);
  late[0]({ results: [] });
  await new Promise(setImmediate);
  assert.equal(ui.status.textContent, 'Loading');
  assert.equal(timers.pending.size, 1);

  ui.escapeSearch();
  assert.equal(ui.searches[1].signal.aborted, true);
  assert.equal(timers.pending.size, 0);
  late[1]({ results: [] });
  await new Promise(setImmediate);
  assert.equal(ui.status.textContent, 'Loading');
  assert.equal(ui.results.children.length, 0);
});
