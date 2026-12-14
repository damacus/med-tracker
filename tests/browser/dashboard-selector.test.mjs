import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import test from 'node:test';

const source = readFileSync('assets/static/js/dashboard.js', 'utf8');
const template = readFileSync('assets/views/dashboard/show.html', 'utf8');

test('dose cards link directly to history without a disclosure', () => {
  const actions = readFileSync('assets/views/dashboard/actions.html', 'utf8');
  const skip = readFileSync('assets/views/dashboard/skip-action.html', 'utf8');
  assert.doesNotMatch(actions, /<details/);
  assert.match(actions, /row.can_record_outcome %}{% include "dashboard\/skip-action.html"/);
  assert.match(skip, /href="{{ row.history_url }}"/);
});

test('dashboard only presents actionable insights and a single menu chevron', () => {
  assert.doesNotMatch(template, /⌃⌄/);
  assert.match(template, /if insights\.insights \| length > 0/);
});

test('location stock distinguishes zero from untracked and retains authorised moves', () => {
  const location = readFileSync('assets/views/locations/show.html', 'utf8');
  assert.doesNotMatch(location, /Stock is not tracked/);
  assert.match(location, /medication.quantity != null/);
  assert.match(location, /aria-label="Breadcrumb"/);
  assert.match(location, /aria-current="page"/);
  assert.match(location, /if can_manage[^]*?\/move\?filter_location_id/);
});

function picker(onSelect) {
  const listeners = {};
  const selector = { open: true, dataset: { selectedPerson: '1' }, contains() { return true; } };
  const document = { querySelectorAll() { return [selector]; }, addEventListener(name, fn) { listeners[name] = fn; } };
  runInNewContext(source + (onSelect ? '\nselectDashboardPerson = onSelect;' : ''), { document, onSelect });
  return { selector, listeners };
}

test('people and Everyone are native links with no Show button or script-only fallback', () => {
  assert.match(template, /href="\/households\/{{ slug }}\/dashboard\?dashboard_person_id={{ person.id }}&amp;dashboard_grouping={{ grouping }}"/);
  assert.match(template, /href="\/households\/{{ slug }}\/dashboard\?dashboard_person_id=all&amp;dashboard_grouping={{ grouping }}"/);
  assert.doesNotMatch(template, /data-selector-fallback|role="radio"|data-dashboard-selector[^>]*hidden/);
  assert.doesNotMatch(template, /person_selector\.show\b|<select\b/);
});

test('selecting another person intercepts ordinary navigation for an in-place switch', () => {
  const choices = [];
  const { selector, listeners } = picker(option => { choices.push(option.dataset.personId); return true; });
  selector.querySelector = () => ({ focus() {} });
  const option = { dataset: { personId: 'all' }, closest() { return selector; } };
  let prevented = false;
  listeners.click({ target: { closest(query) { return query === '[data-person-id]' ? option : null; } }, preventDefault() { prevented = true; } });
  assert.equal(prevented, true);
  assert.deepEqual(choices, ['all']);
});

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

test('dose confirmation visibility includes the sticky header and the tray without its backdrop', () => {
  const { fullyVisibleAboveTray } = runInNewContext(source + '\n({ fullyVisibleAboveTray })', {
    document: { addEventListener() {} },
    window: { innerHeight: 654 },
  });
  const region = (top, bottom) => ({
    getBoundingClientRect() { return { top, bottom, height: bottom - top }; },
  });
  const dashboard = { querySelector: selector => selector.includes('backdrop') ? region(0, 0) : region(410, 585) };
  const header = region(0, 56);
  const dock = region(585, 654);
  assert.equal(fullyVisibleAboveTray(region(35, 74), dashboard, header, dock), false);
  assert.equal(fullyVisibleAboveTray(region(400, 445), dashboard, header, dock), false);
  assert.equal(fullyVisibleAboveTray(region(82, 126), dashboard, header, dock), true);
});
