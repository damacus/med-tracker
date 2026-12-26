import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import test from 'node:test';

const source = ['person-selector', 'dashboard']
  .map(name => readFileSync(`assets/static/js/${name}.js`, 'utf8')).join('\n');
const template = ['show', 'panel'].map(name => readFileSync('assets/views/dashboard/' + name + '.html', 'utf8')).join('\n');

test('dose cards link directly to history without a disclosure', () => {
  const actions = readFileSync('assets/views/dashboard/actions.html', 'utf8');
  const skip = readFileSync('assets/views/dashboard/skip-action.html', 'utf8');
  assert.doesNotMatch(actions, /<details/);
  assert.match(actions, /row.can_record_outcome %}{% include "dashboard\/skip-action.html"/);
  assert.match(skip, /href="{{ row.history_url }}"/);
});

test('Give fetches a dose form from a button with no navigation fallback', () => {
  const actions = readFileSync('assets/views/dashboard/actions.html', 'utf8');
  assert.match(actions, /<button type="button"[^>]*data-dashboard-action[^>]*data-dose-form-url=/);
  assert.doesNotMatch(actions, /<a[^>]*data-dashboard-action/);
  assert.doesNotMatch(template, /include "medications\/record-dose-dialog.html"/);
});

test('dashboard omits insights and presents a single menu chevron', () => {
  assert.doesNotMatch(template, /⌃⌄/);
  assert.doesNotMatch(template, /insights/);
  assert.doesNotMatch(source, /await updatedDashboard\(url\)/);
});

test('the dashboard marks timeline progress independently of dose outcomes', () => {
  const row = readFileSync('assets/views/dashboard/timeline-row.html', 'utf8');
  const now = readFileSync('assets/views/dashboard/now.html', 'utf8');
  assert.match(row, /{% if not now_shown %}dashboard-timeline-elapsed{% endif %}/);
  assert.match(now, /aria-current="time"/);
  assert.match(row, /row\.outcome == 'taken'[^]*timeline_taken/);
  assert.match(row, /row\.outcome == 'not_taken'[^]*timeline_skipped/);
  assert.match(row, /row\.missed[^]*timeline_missed/);
});

test('location stock distinguishes zero from untracked and retains authorised moves', () => {
  const location = readFileSync('assets/views/locations/show.html', 'utf8');
  assert.doesNotMatch(location, /Stock is not tracked/);
  assert.match(location, /medication.quantity != null/);
  assert.match(location, /if can_manage[^]*?\/move\?filter_location_id/);
});

function picker() {
  const listeners = {};
  const selector = { open: true, dataset: { selectedPerson: '1' }, contains() { return true; } };
  const document = { querySelectorAll() { return [selector]; }, addEventListener(name, fn) { listeners[name] = fn; } };
  runInNewContext(source, { document });
  return { selector, listeners };
}

test('selecting the current person closes the menu and restores summary focus without a reload', () => {
  const { selector, listeners } = picker();
  let focused = false;
  selector.querySelector = () => ({ focus() { focused = true; } });
  const option = { dataset: { personId: '1' }, closest() { return selector; } };
  let prevented = false;
  listeners.click({ target: { closest(query) { return query === '[data-person-id]' ? option : null; } }, preventDefault() { prevented = true; } });
  assert.equal(prevented, true);
  assert.equal(selector.open, false);
  assert.equal(focused, true);
});

test('modified current-person clicks retain native new-tab behaviour', () => {
  const { selector, listeners } = picker();
  const option = { dataset: { personId: '1' }, closest() { return selector; } };
  let prevented = false;
  listeners.click({ ctrlKey: true, target: { closest() { return option; } }, preventDefault() { prevented = true; } });
  assert.equal(prevented, false);
});

test('Escape restores focus to the picker summary', () => {
  const { selector, listeners } = picker();
  let focused = false;
  selector.querySelector = () => ({ focus() { focused = true; } });
  listeners.keydown({ key: 'Escape', target: { closest() { return selector; } }, preventDefault() {} });
  assert.equal(selector.open, false);
  assert.equal(focused, true);
});

test('arrow keys move focus between native links and leave Enter to the browser', () => {
  const { selector, listeners } = picker();
  let focused = false;
  const first = { closest() { return selector; } };
  const last = { focus() { focused = true; } };
  selector.querySelectorAll = () => [first, last];
  listeners.keydown({ key: 'ArrowDown', target: { closest(query) { return query.startsWith('details') ? selector : first; } }, preventDefault() {} });
  assert.equal(focused, true);
});

test('modified picker navigation leaves native browser shortcuts available', () => {
  const { selector, listeners } = picker();
  let moved = false;
  const first = { closest() { return selector; } };
  const last = { focus() { moved = true; } };
  selector.querySelectorAll = () => [first, last];
  for (const modifier of ['altKey', 'ctrlKey', 'metaKey', 'shiftKey']) {
    let prevented = false;
    listeners.keydown({
      key: 'ArrowLeft',
      [modifier]: true,
      target: { closest(query) { return query.startsWith('details') ? selector : first; } },
      preventDefault() { prevented = true; },
    });
    assert.equal(prevented, false, modifier);
    assert.equal(moved, false, modifier);
    assert.equal(selector.open, true, modifier);
  }
});

function trayLayout(observed = true) {
  const listeners = {};
  const values = {};
  let trayHeight = 156;
  let resized;
  let changed;
  let focusedInside = false;
  const panel = { open: true, contains() { return focusedInside; } };
  const media = { matches: false, addEventListener(_, callback) { changed = callback; } };
  const tray = { getBoundingClientRect() { return { height: trayHeight }; } };
  const dock = { getBoundingClientRect() { return { height: 64 }; } };
  const jump = { addEventListener(name, callback) { listeners[`jump:${name}`] = callback; } };
  const dose = {
    getClientRects() { return [{}]; },
    focus(options) { values.preventScroll = options.preventScroll; },
  };
  const root = {
    dataset: {},
    addEventListener(name, callback) { listeners[`dashboard:${name}`] = callback; },
    querySelector(selector) {
      if (selector === '[data-dashboard-next-action]') return tray;
      if (selector === '[data-dashboard-next-dose-jump]') return jump;
      if (selector === '#dashboard-next-dose') return dose;
      return null;
    },
    querySelectorAll() { return [panel]; },
    style: { setProperty(name, value) { values[name] = value; } },
  };
  const document = {
    addEventListener(name, callback) { listeners[name] = callback; },
    querySelector(selector) { return selector === '#dashboard' ? root : selector === '[data-mobile-shortcuts]' ? dock : null; },
  };
  const window = {
    matchMedia() { return media; },
    addEventListener(name, callback) { listeners[`window:${name}`] = callback; },
  };
  class Observer {
    constructor(callback) { resized = callback; }
    observe() {}
  }
  runInNewContext(source, { document, window, location: new URL('https://example.test/households/fixture/dashboard'), URL, ResizeObserver: observed ? Observer : undefined });
  listeners.DOMContentLoaded?.();
  return { values, panel, media, listeners, grow() { trayHeight = 248; resized?.(); }, change() { changed?.(); }, focusPanel() { focusedInside = true; document.activeElement = {}; } };
}

test('the next dose jump prevents default navigation and requests focus with preventScroll', () => {
  const { listeners, values } = trayLayout();
  let prevented = false;
  listeners['jump:click']?.({
    button: 0,
    preventDefault() { prevented = true; },
  });
  assert.equal(values.preventScroll, true);
  assert.equal(prevented, true);
});

test('tray clearance follows wrapped content while preserving a manually opened disclosure', () => {
  const layout = trayLayout();
  assert.equal(layout.values['--dashboard-tray-height'], '156px');
  assert.equal(layout.values['--dashboard-dock-height'], '64px');
  assert.equal(layout.panel.open, false);
  layout.panel.open = true;
  layout.grow();
  assert.equal(layout.values['--dashboard-tray-height'], '248px');
  assert.equal(layout.panel.open, true);
});

test('responsive supporting panels follow desktop transitions with a resize fallback', () => {
  const layout = trayLayout(false);
  assert.equal(typeof layout.listeners['window:resize'], 'function');
  layout.media.matches = true;
  layout.change();
  assert.equal(layout.panel.open, true);
  layout.media.matches = false;
  layout.change();
  assert.equal(layout.panel.open, false);
});

test('crossing to mobile keeps a supporting panel open while it contains focus', () => {
  const layout = trayLayout();
  layout.media.matches = true;
  layout.change();
  layout.focusPanel();
  layout.media.matches = false;
  layout.change();
  assert.equal(layout.panel.open, true);
});

test('dose confirmation scrolls just clear of the header and the tray without its backdrop', () => {
  const { dashboardScrollOffset } = runInNewContext(source + '\n({ dashboardScrollOffset })', {
    document: { addEventListener() {} },
    window: { innerHeight: 654 },
  });
  const region = (top, bottom) => ({
    getBoundingClientRect() { return { top, bottom, height: bottom - top }; },
  });
  const dashboard = { querySelector: selector => selector.includes('backdrop') ? region(0, 0) : region(410, 585) };
  const header = region(0, 56);
  const dock = region(585, 654);
  assert.equal(dashboardScrollOffset(region(35, 74), dashboard, header, dock), -25);
  assert.equal(dashboardScrollOffset(region(400, 445), dashboard, header, dock), 39);
  assert.equal(dashboardScrollOffset(region(82, 126), dashboard, header, dock), 0);
});

test('a confirmed dose only pauses related Give buttons while the response finishes', () => {
  const { affectedDoseAction } = runInNewContext(source + '\n;({ affectedDoseAction })', {
    document: { addEventListener() {} }, URL
  });
  const affected = (id, stock) => affectedDoseAction({ dataset: {
    doseFormUrl: '/dashboard/dose-form?record_medication_id=' + id, doseStock: stock
  } }, '7', '11', 'https://example.test');
  assert.equal(affected('7', '12'), true);
  assert.equal(affected('9', '10,11'), true);
  assert.equal(affected('9', '110,12'), false);
});

test('a confirmed skip pauses Take for the same occurrence during refresh', () => {
  const { affectedDoseAction } = runInNewContext(source + '\n;({ affectedDoseAction })', {
    document: { addEventListener() {} }, URL
  });
  const affected = key => affectedDoseAction({
    dataset: { doseFormUrl: '/dashboard/dose-form?record_medication_id=7&record_occurrence_key=' + key },
  }, 'not_taken', null, 'https://example.test', 'first');
  assert.equal(affected('first'), true);
  assert.equal(affected('second'), false);
});

test('the visible outgoing next dose fades only when its occurrence changes and motion is enabled', () => {
  let reducedMotion = false;
  const { fadeOutgoingNextDose } = runInNewContext(source + '\n;({ fadeOutgoingNextDose })', {
    document: { addEventListener() {} },
    window: { matchMedia: () => ({ matches: reducedMotion }) },
  });
  let animations = 0;
  let visible = true;
  const animation = { finished: Promise.resolve() };
  const current = {
    dataset: { occurrenceKey: 'occurrence', rowId: 'first' },
    getClientRects: () => visible ? [{}] : [],
    animate(keyframes) {
      assert.equal(keyframes[0].opacity, 1);
      assert.equal(keyframes[1].opacity, 0);
      animations++;
      return animation;
    },
  };
  const next = id => ({ dataset: { rowId: id } });
  assert.equal(fadeOutgoingNextDose(current, next('second'), 'unrelated'), undefined);
  assert.equal(fadeOutgoingNextDose(current, next('first'), 'occurrence'), undefined);
  assert.equal(fadeOutgoingNextDose(current, next('second'), 'occurrence'), animation);
  visible = false;
  assert.equal(fadeOutgoingNextDose(current, next('second'), 'occurrence'), undefined);
  visible = true;
  reducedMotion = true;
  assert.equal(fadeOutgoingNextDose(current, null, 'occurrence'), undefined);
  assert.equal(animations, 1);
});

test('a save update must identify its selected person and include timeline, date and tray', () => {
  const { dashboardView } = runInNewContext(source + '\n;({ dashboardView })', {
    document: { addEventListener() {} }
  });
  const fields = {
    '[data-dashboard-selected]': { dataset: { dashboardSelected: '42' } },
    '[data-dashboard-dose-content]': {}, '[data-dashboard-date]': {}, '[data-dashboard-next-dose-jump]': {}
  };
  const root = { dataset: { dashboardViewer: 'viewer' }, querySelector: name => fields[name] };
  const page = { querySelector: () => root };
  assert.equal(dashboardView(page, true).selected, '42');
  assert.equal(dashboardView(page), undefined);
  delete fields['[data-dashboard-dose-content]'];
  assert.equal(dashboardView(page, true), undefined);
});

test('a save uses submitted stock and protects stale views on access or switch failure', () => {
  assert.ok(source.includes("body.get('taken_from_medication_id')"));
  assert.ok(source.includes("if (!paused && staleAfterSave)"));
  assert.match(source, /data-dashboard-access-changed/);
});
