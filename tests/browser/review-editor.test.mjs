import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';

test('accepting the current review version moves focus to the enabled Save button', () => {
  let acceptVersion;
  let focused;
  const etag = { value: 'old-version' };
  const button = {
    dataset: { currentEtag: 'current-version' },
    addEventListener(type, listener) {
      assert.equal(type, 'click');
      acceptVersion = listener;
    },
    remove() { if (focused === this) focused = null; },
  };
  const save = {
    disabled: true,
    focus() {
      assert.equal(this.disabled, false);
      focused = this;
    },
  };
  const form = {
    addEventListener() {},
    elements: { namedItem: name => name === 'etag' ? etag : null },
    querySelector: selector => selector === '[type=submit]' ? save : null,
  };
  const editor = {
    dataset: { expiresAt: '2099-01-01T00:00:00Z' },
    querySelector: selector => ({
      '[data-review-form]': form,
      '[data-accept-version]': button,
    })[selector],
  };
  runInNewContext(readFileSync(new URL('../../assets/static/js/review-editor.js', import.meta.url), 'utf8'), {
    document: { querySelector: () => editor },
    window: { setInterval() {} },
  });

  focused = button;
  acceptVersion({ currentTarget: button });
  assert.equal(etag.value, 'current-version');
  assert.equal(save.disabled, false);
  assert.ok(focused === save, 'Save should receive focus after the version button is removed');
});
