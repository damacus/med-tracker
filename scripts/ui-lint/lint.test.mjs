import assert from "node:assert/strict";
import { mkdir, mkdtemp, rm, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { collectWarnings, decodeDaisyWarnings } from "./lint.mjs";

async function fixture(t) {
  const root = await mkdtemp(join(tmpdir(), "medtracker-ui-lint-"));
  t.after(() => rm(root, { recursive: true, force: true }));
  const css = join(root, "assets/static/css");
  const views = join(root, "assets/views");
  await Promise.all([mkdir(css, { recursive: true }), mkdir(views, { recursive: true })]);
  return { root, css, views };
}

test("reports CSS overrides and template convention warnings from an alternate checkout", async (t) => {
  const { root, css, views } = await fixture(t);
  await writeFile(join(css, "sample.css"), [
    ".shell-header .btn { min-height: 4rem; }",
    ".breadcrumbs li + li::before { content: none; }",
    ".unapproved { color: #c00 !important; }",
    ".btn { margin-inline: 1rem; }",
    ".btn-medtracker { padding: 1rem; }",
  ].join("\n"));
  await writeFile(join(css, "themes.css"), ":root { --palette: #c00; }");
  await writeFile(join(css, "compiled.css"), ".btn { height: 9rem; }");
  await symlink(join(css, "sample.css"), join(css, "linked.css"));
  await symlink(css, join(css, "nested"), "dir");
  await writeFile(join(views, "sample.html"), [
    "{% if show %}<button class='btn btn-outline'>{{ label }}</button>{% endif %}",
    '<select class="select select-bordered"></select>',
    '<button class="btn btn-medtracker">OK</button>',
    '<button class="btn btn-soft btn-primary">Save</button>',
  ].join("\n"));

  const warnings = await collectWarnings(root, "all");
  assert.deepEqual(warnings.map(({ file, line, rule }) => [file, line, rule]), [
    ["assets/static/css/sample.css", 1, "rule-selector-property-disallowed-list"],
    ["assets/static/css/sample.css", 2, "rule-selector-property-disallowed-list"],
    ["assets/static/css/sample.css", 3, "color-no-hex"],
    ["assets/static/css/sample.css", 3, "declaration-no-important"],
    ["assets/views/sample.html", 1, "@html-eslint/no-restricted-attr-values"],
    ["assets/views/sample.html", 2, "daisyui-lint/RETIRED_CLASS"],
    ["assets/views/sample.html", 2, "daisyui-lint/UNKNOWN_CLASS"],
  ]);
  assert.ok(warnings.every(({ message }) => message.length > 0));
});

test("fails on malformed source and incomplete DaisyUI output", async (t) => {
  const { root, css } = await fixture(t);
  await writeFile(join(css, "bad.css"), ".btn {");
  await assert.rejects(collectWarnings(root, "css"), /CssSyntaxError/);
  assert.throws(() => decodeDaisyWarnings(root, "bad output"), /daisyui-lint/i);
  assert.throws(() => decodeDaisyWarnings(root, "[{}]"), /daisyui-lint/i);
});

test("rejects a symlink in the source directory path", async (t) => {
  const { root, css, views } = await fixture(t);
  await rm(views, { recursive: true });
  await symlink(css, views, "dir");
  await assert.rejects(collectWarnings(root, "templates"), /Expected a regular source directory/);
});
