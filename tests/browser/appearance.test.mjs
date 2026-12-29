import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import test from 'node:test';

const source = () => readFileSync('assets/static/js/appearance.js', 'utf8');
const classes = new Set();

function searchControls(platform, translated, existingSidebarHint = false) {
  class Element {
    constructor(text = '') { this.text = text; this.attributes = {}; this.children = []; this.listeners = {}; }
    get textContent() { return this.text + this.children.map(child => child.textContent).join(''); }
    set textContent(text) { this.text = text; this.children = []; }
    setAttribute(name, value) { this.attributes[name] = value; }
    getAttribute(name) { return this.attributes[name]; }
    addEventListener(name, listener) { this.listeners[name] = listener; }
    append(...children) { this.children.push(...children); }
    querySelector(selector) { return this.children.find(child => child.tag === selector); }
  }
  const triggers = [new Element('Search'), new Element('Search')];
  if (existingSidebarHint) {
    const spacing = readFileSync('assets/views/components/app-sidebar.html', 'utf8').match(/<\/span>(\s*)<kbd/)?.[1] || '';
    for (const trigger of triggers) {
      const hint = new Element('Ctrl K');
      hint.tag = 'kbd';
      trigger.append(new Element(spacing), hint);
    }
  }
  for (const trigger of triggers) trigger.setAttribute('aria-label', 'Open global search');
  const fields = new Map();
  const panel = new Element();
  panel.dataset = { labelsReady: translated ? 'false' : 'true', household: 'synthetic' };
  panel.querySelector = selector => {
    if (!fields.has(selector)) fields.set(selector, new Element());
    return fields.get(selector);
  };
  panel.querySelectorAll = () => [];
  const document = {
    querySelector() { return panel; },
    querySelectorAll() { return triggers; },
    createElement(tag) { const node = new Element(); node.tag = tag; return node; },
    createTextNode(text) { return new Element(text); },
    addEventListener() {},
  };
  runInNewContext(readFileSync('assets/static/js/global-search.js', 'utf8'), {
    document, Element, navigator: { platform },
    fetch: async () => ({ ok: true, json: async () => ({ locale: 'es', labels: translated }) }),
  });
  return { triggers, panel, fields };
}

test('existing server sidebar hints keep words separated in the accessible search name', () => {
  for (const [platform, hint] of [['MacIntel', '⌘K'], ['Win32', 'Ctrl+K']]) {
    for (const trigger of searchControls(platform, undefined, true).triggers) {
      assert.equal(trigger.attributes['aria-label'], `Open global search — Search ${hint}`);
    }
  }
});

for (const [platform, hint, shortcut] of [['MacIntel', '⌘K', 'Meta+K'], ['Win32', 'Ctrl+K', 'Control+K']]) {
  test(`search keeps descriptive names separate from ${platform} shortcut hints`, () => {
    for (const trigger of searchControls(platform).triggers) {
      assert.equal(trigger.attributes['aria-label'], `Open global search — Search ${hint}`);
      assert.equal(trigger.attributes['aria-keyshortcuts'], shortcut);
      assert.equal(trigger.querySelector('kbd').textContent, hint);
      assert.equal(trigger.querySelector('kbd').attributes['aria-hidden'], 'true');
    }
  });
}

test('search retains fetched descriptive names after shortcut hints refresh', async () => {
  const translated = { open: 'Abrir búsqueda global', open_short: 'Buscar', input_label: 'Buscar en el hogar',
    placeholder: 'Buscar personas, medicamentos y ubicaciones', keyboard_hint: '↑/↓ para seleccionar', results: {}, types: {} };
  const { triggers, panel, fields } = searchControls('MacIntel', translated);
  await new Promise(setImmediate);
  assert.equal(panel.dataset.labelsReady, 'true');
  assert.equal(fields.get('#global_search_query').placeholder, translated.open_short);
  assert.equal(fields.get('label[for="global_search_query"]').textContent, translated.input_label);
  assert.equal(fields.get('#global_search_keyboard_hint').textContent, translated.keyboard_hint);
  for (const trigger of triggers) {
    assert.equal(trigger.attributes['aria-label'], `${translated.open} — Buscar ⌘K`);
    assert.equal(trigger.textContent, 'Buscar ⌘K');
    assert.equal(trigger.attributes['aria-keyshortcuts'], 'Meta+K');
    assert.equal(trigger.querySelector('kbd').attributes['aria-hidden'], 'true');
  }
});

test('navigation leaves standalone validation pages without a household drawer intact', async () => {
  const listeners = {};
  const header = { querySelector() { throw Error('standalone header must not be replaced'); } };
  const document = {
    querySelector(selector) { return selector === '.shell-header' ? header : null; },
    querySelectorAll() { return []; },
    getElementById() { return {}; },
    addEventListener(name, listener) { listeners[name] = listener; },
  };
  runInNewContext(readFileSync('assets/static/js/app-navigation.js', 'utf8'), {
    document, window: { addEventListener() {} }, navigator: {}, sessionStorage: { getItem() { return null; } },
  });
  await Promise.resolve();
  assert.equal(listeners['app-navigation'], undefined);
});

test('login keeps the packaged brand and benefit artwork', () => {
  const sprite = readFileSync('assets/static/auth-icons.svg', 'utf8');
  const symbols = [...sprite.matchAll(/<symbol id="([^"]+)"/g)].map(match => match[1]);
  assert.deepEqual(symbols, [...new Set(symbols)]);
  assert.ok(symbols.length >= 5, 'expected logo and benefit icons in the auth sprite');
  for (const match of sprite.matchAll(/<path d="([^"]+)"/g)) {
    assert.ok(match[1].length > 10, 'auth sprite contains a truncated icon path');
  }
});

test('person avatars package each glyph with a readable colour pair', () => {
  const expected = ['forest', 'flower', 'sun', 'paw', 'rabbit', 'bird', 'rocket', 'sailing-boat', 'bicycle', 'everyone'];
  const sprite = readFileSync('assets/static/person-avatars.svg', 'utf8');
  const symbols = [...sprite.matchAll(/<symbol id="([^"]+)"[^>]*>\s*<path d="[^"]+"/g)].map(match => match[1]);
  assert.deepEqual(symbols.toSorted(), expected.toSorted());
  assert.match(readFileSync('assets/static/person-avatars.LICENSE.txt', 'utf8'), /Apache License\s+Version 2\.0/);

  function luminance(hex) {
    const linear = hex.match(/../g).map(pair => {
      const channel = parseInt(pair, 16) / 255;
      return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
    });
    return linear[0] * 0.2126 + linear[1] * 0.7152 + linear[2] * 0.0722;
  }

  const css = readFileSync('assets/static/css/person-avatars.css', 'utf8');
  const palettes = [...css.matchAll(/\[data-avatar-key="([^"]+)"\]\s*\{\s*--avatar-background: #([0-9a-f]{6});\s*--avatar-foreground: #([0-9a-f]{6});/g)];
  assert.deepEqual(palettes.map(match => match[1]).toSorted(), expected.toSorted());
  for (const [, key, background, foreground] of palettes) {
    const brightness = [luminance(background), luminance(foreground)];
    const contrast = (Math.max(...brightness) + 0.05) / (Math.min(...brightness) + 0.05);
    assert.ok(contrast >= 4.5, `${key} glyph contrast is ${contrast.toFixed(2)}:1`);
  }
});

test('shortcut changes fetch only after profile saving and follow the selected page language', async () => {
  for (const language of ['es', 'en', '', undefined]) {
    const listeners = {};
    let request;
    const document = {
      documentElement: { lang: language },
      addEventListener(name, listener) { listeners[name] = listener; },
    };
    runInNewContext(readFileSync('assets/static/js/mobile-shortcuts.js', 'utf8'), {
      document,
      location: { pathname: '/households/persistence-fixture/admin', origin: 'http://localhost' },
      navigator: { language: 'cy' },
      async fetch(url, options) { request = { url, options }; return { ok: false }; },
    });
    assert.equal(request, undefined);
    assert.equal(listeners.DOMContentLoaded, undefined);
    await listeners['profile-saved']();
    assert.equal(request.url, '/profile/households/persistence-fixture/navigation');
    assert.equal(request.options.headers.Accept, 'application/json');
    assert.equal(request.options.cache, 'no-store');
    assert.equal(request.options.headers['Accept-Language'], language || undefined);
  }
});

test('dashboard reuses shared symbols without duplicating the profile sprite', () => {
  const symbols = file => [...readFileSync(file, 'utf8').matchAll(/<symbol id="([^"]+)"/g)].map(match => match[1]);
  const shared = new Set(symbols('assets/static/profile-icons.svg'));
  const duplicated = symbols('assets/static/dashboard-icons.svg').filter(id => shared.has(id));
  assert.deepEqual(duplicated, []);
});

function boot(saved, dark = false, allowPalette = true, throws = false) {
  classes.clear();
  const listeners = {};
  const root = { dataset: { allowPalette: String(allowPalette), appearanceMode: allowPalette ? 'saved' : 'system' }, classList: { toggle(name, value) { value ? classes.add(name) : classes.delete(name); }, add(name) { classes.add(name); }, remove(name) { classes.delete(name); }, [Symbol.iterator]() { return classes.values(); } } };
  const media = { matches: dark, addEventListener(name, fn) { listeners[name] = fn; } };
  const storage = new Map(Object.entries(saved));
  const controller = { value: '', checked: false };
  const document = { documentElement: root, querySelector(selector) { return selector === '.theme-controller' ? controller : null; }, querySelectorAll() { return []; }, addEventListener(name, fn) { listeners[name] = fn; } };
  const window = { matchMedia() { return media; } };
  runInNewContext(source(), { document, window, localStorage: { getItem(key) { if (throws) throw Error('blocked'); return storage.get(key) ?? null; }, setItem(key, value) { if (throws) throw Error('blocked'); storage.set(key, value); } } });
  return { root, media, listeners, storage, window, document, controller };
}

test('households keep independent colour palettes while using personal dark mode', () => {
  const state = boot({ 'med-tracker-theme': 'warm-earth', 'med-tracker-appearance': 'dark' });
  const household = slug => {
    state.document.body = { dataset: { navigationHousehold: slug } };
    state.listeners.DOMContentLoaded();
  };
  const choose = paletteChoice => state.listeners.click({
    target: { closest(selector) { return selector === '[data-palette-choice]' ? { dataset: { paletteChoice } } : null; } },
  });
  household('willow');
  choose('deep-lavender');
  household('oak');
  assert.equal(state.root.dataset.theme, 'warm-earth-dark');
  choose('serene-sage');
  household('willow');
  assert.equal(state.root.dataset.theme, 'deep-lavender-dark');
  household('oak');
  assert.equal(state.root.dataset.theme, 'serene-sage-dark');
  household('');
  assert.equal(state.root.dataset.theme, 'warm-earth-dark');
});

test('saved palette and system appearance apply before document readiness', () => {
  const state = boot({ 'med-tracker-theme': 'warm-earth', 'med-tracker-appearance': 'system' }, true);
  assert.equal(state.root.dataset.theme, 'warm-earth-dark');
  assert.equal(state.root.dataset.appearance, 'system');
  assert.equal(state.controller.value, 'warm-earth-dark');
  assert.equal(state.controller.checked, true);
  state.media.matches = false;
  state.listeners.change();
  assert.equal(state.root.dataset.theme, 'warm-earth-light');
  assert.equal(state.storage.get('med-tracker-theme'), 'warm-earth');
});

test('signed-out pages follow the device without changing saved preferences', () => {
  const state = boot({ 'med-tracker-theme': 'warm-earth', 'med-tracker-appearance': 'dark' }, false, false);
  assert.equal(state.root.dataset.theme, 'neutral-light');
  assert.equal(state.root.dataset.appearance, 'system');
  state.media.matches = true;
  state.listeners.change();
  assert.equal(state.root.dataset.theme, 'neutral-dark');
  assert.equal(state.storage.get('med-tracker-theme'), 'warm-earth');
  assert.equal(state.storage.get('med-tracker-appearance'), 'dark');
  assert.equal(boot(Object.fromEntries(state.storage), false).root.dataset.theme, 'warm-earth-dark');
});

test('storage restrictions and unknown values fall back without losing rendering', () => {
  assert.equal(boot({}, false, true, true).root.dataset.theme, 'default-light');
  assert.equal(boot({ 'med-tracker-theme': '<script>', 'med-tracker-appearance': 'bad' }).root.dataset.theme, 'default-light');
  assert.equal(boot({ 'med-tracker-theme': 'minimalist-monochrome' }).root.dataset.theme, 'minimalist-monochrome-light');
});

test('daisyUI export preserves application border colour separately from thickness', () => {
  const css = readFileSync('assets/static/css/themes.css', 'utf8');
  assert.match(css, /@plugin "daisyui\/theme"/);
  assert.match(css, /--border-color:/);
  assert.match(css, /--border: 1px/);
  for (const palette of ['default', 'serene-sage', 'modern-clinical', 'warm-earth', 'deep-lavender', 'forest-care', 'sunset-support', 'tech-indigo', 'soft-rose', 'minty-fresh', 'minimalist-monochrome', 'neutral']) {
    for (const appearance of ['light', 'dark']) assert.ok(css.includes(`name: "${palette}-${appearance}"`));
  }
});

test('local font families ship woff2 assets and carry their licences', () => {
  const families = readdirSync('assets/static/fonts', { withFileTypes: true })
    .filter(entry => entry.isDirectory())
    .map(entry => entry.name);
  assert.ok(families.length > 0);
  for (const family of families) {
    const files = readdirSync(`assets/static/fonts/${family}`);
    assert.ok(files.some(name => name.endsWith('.woff2')), `font family has no woff2 assets: ${family}`);
    assert.match(readFileSync(`assets/static/fonts/${family}/OFL.txt`, 'utf8'), /SIL OPEN FONT LICENSE Version 1\.1/);
  }
});


test('browser template families share the application frame and keep document adapters separate', () => {
  const families = new Set(['administration', 'conditions', 'people', 'person_carers', 'locations', 'dashboard', 'medications', 'dosage_options', 'treatments', 'health_events', 'dose_occurrences', 'reviews', 'reports', 'searches', 'profile', 'auth', 'identity_onboarding', 'home', 'invitations', 'oauth']);
  const documents = new Set(['reports/pdf_base.html', 'reports/gp_appointment_published.html', 'oauth/form_post.html']);
  const browserReports = new Set([
    'reports/index.html', 'reports/weekly-recap.html', 'reports/measurements.html',
    'reports/follow_up_draft.html', 'reports/follow_up_plan.html',
    'reports/follow_up_received.html', 'reports/follow_up_share.html',
    'reports/gp_appointment.html', 'reports/gp_appointment_preview.html',
  ]);
  const seen = new Set();
  function visit(directory, prefix = '') {
    for (const entry of readdirSync(directory, { withFileTypes: true })) {
      const relative = `${prefix}${entry.name}`;
      if (entry.isDirectory()) { visit(`${directory}/${entry.name}`, `${relative}/`); continue; }
      const content = readFileSync(`${directory}/${entry.name}`, 'utf8');
      const parent = content.match(/\{% extends "([^"]+)" %\}/)?.[1];
      if (parent && !relative.startsWith('layouts/')) {
        assert.ok(families.has(relative.split('/')[0]), `unclassified browser family: ${relative}`);
        seen.add(relative.split('/')[0]);
        if (relative.startsWith('reports/') && !browserReports.has(relative)) assert.equal(parent, 'reports/pdf_base.html');
        else assert.ok(['layouts/base.html', 'layouts/dashboard.html', 'auth/login.html'].includes(parent), `screen bypasses shared frame: ${relative}`);
      }
      if (/<!doctype/i.test(content) && relative !== 'layouts/base.html') assert.ok(documents.has(relative), `unframed document: ${relative}`);
    }
  }
  visit('assets/views');
  assert.deepEqual([...seen].sort(), [...families].sort());
  assert.doesNotMatch(readFileSync('assets/views/reports/pdf_base.html', 'utf8'), /app-sidebar|app-navigation/);
  assert.doesNotMatch(readFileSync('assets/views/oauth/form_post.html', 'utf8'), /app-sidebar|app-navigation/);
});


test("shared route selection preserves chooser Inventory and the most specific authorised section", () => {
  const context = { document: { addEventListener() {} } };
  runInNewContext(readFileSync("assets/static/js/mobile-shortcuts.js", "utf8"), context);
  const root = "/households/synthetic";
  const choices = [
    { id: "dashboard", href: `${root}/dashboard` },
    { id: "inventory", href: `${root}/medications` },
    { id: "finder", href: `${root}/medications/finder` },
    { id: "people", href: `${root}/people` },
  ];
  for (const [path, expected] of [
    ["medications/1/edit", "inventory"],
    ["medications/finder", "finder"],
    ["add-medication", "inventory"],
    ["add-medication/step", "inventory"],
    ["dose-occurrences/1", "inventory"],
    ["people/1/treatments", "people"],
    ["add-medication-other", undefined],
  ]) assert.equal(context.navigationSection(`${root}/${path}`, choices), expected, path);
  assert.equal(context.navigationSection("/households/foreign/add-medication", choices), undefined);
  assert.equal(context.navigationSection(`${root}/add-medication`, choices.filter(item => item.id !== "inventory")), undefined);
});

test('Appearance controls belong only to Profile settings', () => {
  for (const file of ['assets/views/layouts/base.html', 'assets/views/auth/login.html']) {
    assert.doesNotMatch(readFileSync(file, 'utf8'), /data-dialog-open="appearance-dialog"|include "components\/appearance.html"/);
  }
  assert.match(readFileSync('assets/views/profile/show.html', 'utf8'), /data-appearance-choice/);
});

test('private referral pages stay in Health while personal history stays in Profile', () => {
  const context = { document: { addEventListener() {} } };
  runInNewContext(readFileSync('assets/static/js/mobile-shortcuts.js', 'utf8'), context);
  const choices = [{ id: 'profile', href: '/profile' }, { id: 'health', href: '/households/example/health' }];
  const base = '/profile/care-history/123';
  assert.equal(context.navigationSection(base, choices), 'profile');
  assert.equal(context.navigationSection(base + '/referrals', choices), 'health');
  assert.equal(context.navigationSection(base + '/referrals/example', choices), 'health');
});
