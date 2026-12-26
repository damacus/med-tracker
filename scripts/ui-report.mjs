import { spawnSync } from 'node:child_process';
import { appendFileSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';

function readReport(path) {
  const findings = JSON.parse(readFileSync(path, 'utf8'));
  if (!Array.isArray(findings)) {
    throw new Error('Expected an array of UI lint findings');
  }
  for (const [index, finding] of findings.entries()) {
    const { file, line, rule, message } = finding ?? {};
    if (typeof file !== 'string' ||
        !/^assets\/(views\/.+\.html|static\/css\/.+\.css)$/u.test(file) ||
        file.split('/').some((part) => part === '..' || part === '.') ||
        /[\r\n\\]/u.test(file) ||
        !Number.isSafeInteger(line) || line < 1 ||
        typeof rule !== 'string' || !/^@?[a-z0-9][a-z0-9/_-]*$/iu.test(rule) ||
        typeof message !== 'string') {
      throw new Error(`Invalid finding at index ${index}`);
    }
  }
  return findings;
}

function groupByFinding(findings) {
  const groups = new Map();
  for (const finding of findings) {
    const key = JSON.stringify([finding.file, finding.rule, finding.message]);
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(finding);
  }
  return groups;
}

function readHunks(snapshot, file) {
  const diff = spawnSync('git', [
    'diff', '--no-index', '--no-ext-diff', '--no-textconv', '--no-color', '--text',
    '--unified=0', '--inter-hunk-context=0', '--', resolve(snapshot, file), file,
  ], { encoding: 'utf8' });
  if (diff.error) throw diff.error;
  if (diff.status !== 0 && diff.status !== 1) {
    throw new Error(`Could not compare ${file}: ${diff.stderr.trim()}`);
  }
  return [...diff.stdout.matchAll(/^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/gmu)]
    .map(([, oldStart, oldCount = '1', newStart, newCount = '1']) => ({
      before: Number(oldStart) + Number(oldCount === '0'),
      oldEnd: Number(oldStart) + Math.max(1, Number(oldCount)),
      newEnd: Number(newStart) + Math.max(1, Number(newCount)),
    }));
}

function unchangedLine(line, hunks) {
  let offset = 0;
  for (const { before, oldEnd, newEnd } of hunks) {
    if (line < before) break;
    if (line < oldEnd) return undefined;
    offset = newEnd - oldEnd;
  }
  return line + offset;
}

function compare(current, base, snapshot) {
  const existing = [];
  const introduced = [];
  const hunksByFile = new Map();
  const baseGroups = groupByFinding(base);
  for (const [key, findings] of groupByFinding(current)) {
    const previous = baseGroups.get(key) ?? [];
    let hunks = [];
    if (snapshot && previous.length && findings.length > previous.length) {
      const { file } = findings[0];
      if (!hunksByFile.has(file)) hunksByFile.set(file, readHunks(snapshot, file));
      hunks = hunksByFile.get(file);
    }
    const remaining = findings.filter((finding) => {
      const sameLine = previous.findIndex(({ line }) => unchangedLine(line, hunks) === finding.line);
      if (sameLine === -1) return true;
      previous.splice(sameLine, 1);
      existing.push(finding);
      return false;
    });
    const shifted = Math.min(remaining.length, previous.length);
    existing.push(...remaining.slice(0, shifted));
    introduced.push(...remaining.slice(shifted));
    previous.splice(0, shifted);
  }
  return { existing, introduced, resolved: [...baseGroups.values()].flat() };
}

function summarise(columns) {
  const headings = Object.keys(columns);
  const counts = new Map();
  for (const [index, findings] of Object.values(columns).entries()) {
    for (const { rule } of findings) {
      if (!counts.has(rule)) counts.set(rule, Array(headings.length).fill(0));
      counts.get(rule)[index] += 1;
    }
  }

  const rows = [
    ['Rule', ...headings],
    Array(headings.length + 1).fill('---'),
    ...[...counts.keys()].sort().map((rule) => [rule, ...counts.get(rule)]),
    ['**Total**', ...Object.values(columns).map((findings) => findings.length)],
  ];
  return '## UI lint warnings\n\n' +
    rows.map((row) => `| ${row.join(' | ')} |\n`).join('');
}

function escapeData(value) {
  return value.replaceAll('%', '%25').replaceAll('\r', '%0D').replaceAll('\n', '%0A');
}

function escapeProperty(value) {
  return escapeData(value).replaceAll(':', '%3A').replaceAll(',', '%2C');
}

function run([currentPath, basePath, snapshot, ...extra]) {
  if (!currentPath || extra.length) {
    throw new Error('Usage: node scripts/ui-report.mjs CURRENT.json [BASE.json [BASE_SNAPSHOT]]');
  }

  const current = readReport(currentPath);
  const comparison = basePath ? compare(current, readReport(basePath), snapshot) : undefined;
  const summary = comparison ? summarise({
    Existing: comparison.existing,
    New: comparison.introduced,
    Resolved: comparison.resolved,
  }) : summarise({ Findings: current });

  if (process.env.GITHUB_STEP_SUMMARY) {
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, summary);
    for (const { file, line, rule, message } of comparison?.introduced ?? []) {
      console.log(`::warning file=${escapeProperty(file)},line=${line},title=${escapeProperty(rule)}::${escapeData(message)}`);
    }
  } else {
    process.stdout.write(summary);
  }
}

try {
  run(process.argv.slice(2));
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
