import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import test from 'node:test';

function openDialog(url, id, opener = null) {
  const events = {};
  const closed = {};
  class Dialog {
    constructor() { this.id = id; }
    showModal() {}
    addEventListener(name, handler) { closed[name] = handler; }
    querySelector() { return null; }
  }
  const dialog = new Dialog();
  const window = { location: new URL(url) };
  const document = {
    addEventListener(name, handler) { events[name] = handler; },
    getElementById() { return null; },
    querySelector() { return opener; },
    querySelectorAll(selector) { return selector === 'dialog[data-dialog-auto-open]' ? [dialog] : []; },
  };
  runInNewContext(readFileSync('assets/static/js/interaction.js', 'utf8'), {
    document, window, URL, URLSearchParams, HTMLDialogElement: Dialog,
  });
  events.DOMContentLoaded();
  closed.close?.();
  return window.location;
}

test('other automatic dialogs retain their URL state', () => {
  const url = 'https://example.test/households/synthetic/medications/74001?refill=true';
  assert.equal(openDialog(url, 'refill-inventory-dialog').href, url);
});

test('same-page automatic dose dialogs still return focus to their opener', () => {
  let focused = false;
  const opener = { focus() { focused = true; } };
  const url = 'https://example.test/households/synthetic/medications/74001?lang=es';
  assert.equal(openDialog(url, 'record-dose-dialog', opener).href, url);
  assert.equal(focused, true);
});
