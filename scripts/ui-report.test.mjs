import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('./ui-report.mjs', import.meta.url));
const finding = {
  file: 'assets/views/example.html',
  line: 4,
  rule: 'attr-lowercase',
  message: 'Attribute name must be lowercase',
};

function report(t, findings, baseFindings) {
  const dir = mkdtempSync(join(tmpdir(), 'ui-report-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const current = join(dir, 'current.json');
  const base = join(dir, 'base.json');
  const summary = join(dir, 'summary.md');
  writeFileSync(current, JSON.stringify(findings));
  writeFileSync(summary, '');
  const args = [script, current];
  if (baseFindings !== undefined) {
    writeFileSync(base, JSON.stringify(baseFindings));
    args.push(base);
  }
  const result = spawnSync(process.execPath, args, {
    encoding: 'utf8',
    env: { ...process.env, GITHUB_STEP_SUMMARY: summary },
  });
  return { ...result, summary: readFileSync(summary, 'utf8') };
}

test('PR reports match existing findings across changes in line numbers and count duplicates', (t) => {
  const shifted = { ...finding, line: 9 };
  const newDuplicate = { ...finding, line: 12 };
  const resolved = { ...finding, rule: 'tagname-lowercase' };
  const result = report(t, [shifted, newDuplicate], [finding, resolved]);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.summary, /\| attr-lowercase \| 1 \| 1 \| 0 \|/);
  assert.match(result.summary, /\| tagname-lowercase \| 0 \| 0 \| 1 \|/);
  assert.equal(result.stdout, '::warning file=assets/views/example.html,line=12,title=attr-lowercase::Attribute name must be lowercase\n');
});

test('a standalone report summarises all current findings and emits no annotations', (t) => {
  const namespaced = { ...finding, rule: '@html-eslint/no-restricted-attr-values' };
  const upstream = { ...finding, rule: 'component_invalid' };
  const result = report(t, [finding, namespaced, upstream]);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.summary, /\| attr-lowercase \| 1 \|/);
  assert.match(result.summary, /\| @html-eslint\/no-restricted-attr-values \| 1 \|/);
  assert.match(result.summary, /\| component_invalid \| 1 \|/);
  assert.equal(result.stdout, '');
});

test('an unchanged occurrence keeps its line when a duplicate is introduced above it', (t) => {
  const result = report(t, [{ ...finding, line: 2 }, finding], [finding]);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /line=2,/);
  assert.doesNotMatch(result.stdout, /line=4,/);
});

test('annotation properties and messages escape workflow command syntax', (t) => {
  const special = {
    ...finding,
    file: 'assets/views/a,b:c%.html',
    message: '100%\n::error::text\r',
  };
  const result = report(t, [special], []);
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout, '::warning file=assets/views/a%2Cb%3Ac%25.html,line=4,title=attr-lowercase::100%25%0A::error::text%0D\n');
});

test('invalid or out-of-scope report entries fail before producing output', (t) => {
  const result = report(t, [{ ...finding, file: 'assets/views/../../outside.html' }], []);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /Invalid finding/);
  assert.equal(result.summary, '');
  assert.equal(result.stdout, '');
});
