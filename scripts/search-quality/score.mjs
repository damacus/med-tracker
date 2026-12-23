function requireValid(value) {
  if (!value) throw new Error("Invalid search quality measurement");
}

const identity = ["id", "actor", "household", "size", "split", "locale", "role", "family",
  "usage", "weight", "state", "critical"];

function metadata(task) {
  return Object.fromEntries(identity.map(field => [field, task[field] ?? null]));
}

export function score(task, observation) {
  const { surface, results, status, enter, selected, retrieved, distinguishable, focusCorrect,
    firstPrefix, keystrokes } = observation;
  const { acceptable, relevant, forbidden, conflicts = [], state, critical } = task;
  const unique = state === "positive";
  const ambiguous = state === "ambiguous";
  const positive = unique || ambiguous;
  const negative = state === "negative";
  const browser = surface === "desktop" || surface === "mobile";
  const ok = status === "ok";
  requireValid(positive || negative || state === "failure");
  requireValid(browser || surface === "json" || surface === "html");
  requireValid(ok || status === "error" || status === "cancelled");
  requireValid(Array.isArray(results) && results.every(key => typeof key === "string" && key.length));
  requireValid(positive ? acceptable.length && acceptable.every(key => relevant.includes(key))
    : !acceptable.length && !relevant.length);
  requireValid([firstPrefix, keystrokes].every(n => n == null || Number.isSafeInteger(n) && n >= 0));
  requireValid([distinguishable, focusCorrect, retrieved].every(v => v == null || typeof v === "boolean"));

  const destinations = [...results, enter, selected];
  const stale = destinations.includes("unknown");
  const disclosure = stale || destinations.some(key => forbidden.includes(key));
  const visible = ok ? results.slice(0, 12) : [];
  const rank = visible.findIndex(key => acceptable.includes(key)) + 1;
  const total = new Set(relevant).size;
  const found = new Set(visible.filter(key => relevant.includes(key))).size;
  const conflicting = conflicts.includes(visible[0]);
  const command = key => key.startsWith("command:");
  const cause = disclosure ? "access"
    : !ok ? status
    : !positive || rank === 1 ? null
    : retrieved === false ? "retrieval"
    : rank ? "ranking" : "absent";

  return {
    ...metadata(task), surface, cause,
    error: Number(status === "error"), cancelled: Number(status === "cancelled"),
    disclosure: Number(disclosure), stale: Number(stale),
    duplicates: results.length - new Set(results).size,
    overflow: Number(results.length > 12),
    first: unique ? Number(rank === 1) : null,
    acceptableFirst: ambiguous ? Number(rank === 1) : null,
    distinguishable: ambiguous && distinguishable != null ? Number(found > 1 && distinguishable) : null,
    top3: positive ? Number(rank > 0 && rank <= 3) : null,
    reciprocalRank: positive ? rank ? 1 / rank : 0 : null,
    recall: positive ? found / total : null,
    ceiling: positive ? Math.min(total, 12) / total : null,
    coverage: positive ? found / Math.min(total, 12) : null,
    miss: positive ? Number(!found) : null,
    correctEmpty: negative ? Number(ok && !results.length) : null,
    falsePositive: negative ? Number(results.some(key => !command(key))) : null,
    unrelatedCommand: negative ? Number(results.some(command)) : null,
    wrongIdentifier: unique && critical === "identifier" ? Number(visible.length > 0 && rank !== 1) : null,
    wrongStrength: unique && critical === "strength" ? Number(conflicting) : null,
    wrongPerson: unique && critical === "person" ? Number(conflicting) : null,
    enter: browser && unique ? Number(ok && acceptable.includes(enter)) : null,
    completion: browser && positive ? Number(ok && acceptable.includes(selected)) : null,
    focus: browser && focusCorrect != null ? Number(ok && focusCorrect) : null,
    firstPrefix: firstPrefix ?? null, keystrokes: keystrokes ?? null,
  };
}

export function checkCoverage(tasks, rows, surface) {
  const expected = new Map(tasks.map(task => [task.id, task]));
  requireValid(expected.size === tasks.length && tasks.length > 0);
  for (const row of rows.filter(row => row.surface === surface)) {
    const task = expected.get(row.id);
    requireValid(task && identity.every(key => (task[key] ?? null) === row[key]));
    expected.delete(row.id);
  }
  requireValid(!expected.size);
}

function pairs(before, after) {
  const key = row => JSON.stringify([row.surface, row.id]);
  const remaining = new Map(after.map(row => [key(row), row]));
  requireValid(before.length && before.length === after.length && remaining.size === after.length);
  return before.map(a => {
    const b = remaining.get(key(a));
    requireValid(b && identity.every(field => a[field] === b[field]));
    remaining.delete(key(a));
    return { a, b };
  });
}

// Sample whole households with replacement. Keep every paired observation in
// a sampled household together, including both viewports of a visible result.
function interval(clusters) {
  if (clusters.length < 2) return null;
  let seed = 1103;
  const samples = [];
  for (let replicate = 0; replicate < 2000; replicate++) {
    let difference = 0, weight = 0;
    for (let i = 0; i < clusters.length; i++) {
      seed = (Math.imul(1664525, seed) + 1013904223) >>> 0;
      const sample = clusters[Math.floor(seed / 4294967296 * clusters.length)];
      difference += sample.difference;
      weight += sample.weight;
    }
    samples.push(difference / weight);
  }
  samples.sort((a, b) => a - b);
  return [samples[49], samples[1949]];
}

function measure(rows, field, weighting) {
  const eligible = rows.filter(({ a, b }) => a[field] != null && b[field] != null);
  if (!eligible.length) return null;
  const users = new Map();
  for (const { a } of eligible) users.set(a.actor, 1 + (users.get(a.actor) ?? 0));
  const households = new Map();
  let before = 0, after = 0, denominator = 0, gained = 0, lost = 0;
  for (const { a, b } of eligible) {
    const weight = weighting === "usage" ? a.weight : weighting === "equalUser" ? 1 / users.get(a.actor) : 1;
    requireValid(Number.isFinite(weight) && weight >= 0 && Number.isFinite(a[field]) && Number.isFinite(b[field]));
    if (!weight) continue;
    const cluster = households.get(a.household) ?? { weight: 0, difference: 0 };
    cluster.weight += weight;
    cluster.difference += weight * (b[field] - a[field]);
    households.set(a.household, cluster);
    denominator += weight;
    before += weight * a[field];
    after += weight * b[field];
    gained += Number(b[field] > a[field]);
    lost += Number(b[field] < a[field]);
  }
  if (!denominator) return null;
  return {
    n: eligible.length, households: households.size, denominator, beforeSum: before, afterSum: after,
    before: before / denominator, after: after / denominator, delta: (after - before) / denominator,
    interval95: gained || lost ? interval([...households.values()]) : households.size > 1 ? [0, 0] : null,
    gained, lost, unchanged: eligible.length - gained - lost,
  };
}

function summary(rows, weighting) {
  const metrics = {};
  for (const field of Object.keys(rows[0].a)) {
    if (identity.includes(field) || ["surface", "cause"].includes(field)) continue;
    const result = measure(rows, field, weighting);
    if (result) metrics[field] = result;
  }
  return { n: rows.length, metrics };
}

function segment(rows) {
  const report = {
    overall: summary(rows), equalUser: summary(rows, "equalUser"), usageWeighted: summary(rows, "usage"),
  };
  const primary = rows.filter(({ a }) => a.critical === "identifier" && a.state === "positive");
  if (primary.length) report.primary = summary(primary);
  for (const field of ["family", "role", "size", "locale", "usage", "split"]) {
    report[field] = Object.fromEntries([...Map.groupBy(rows, ({ a }) => a[field])]
      .map(([key, group]) => [key, summary(group)]));
  }
  return report;
}

export function compare(before, after, change = () => {}) {
  const matched = pairs(before, after);
  const surfaces = Map.groupBy(matched, ({ a }) => a.surface);
  const report = {};
  for (const [surface, rows] of surfaces) {
    if (surface === "json" || surface === "html") requireValid(rows.some(({ a }) => a.state === "negative"));
    report[surface] = segment(rows);
    for (const { a, b } of rows) {
      change({ id: a.id, surface, cause: b.cause,
        first: a.first == null ? null : b.first - a.first,
        recall: a.recall == null ? null : b.recall - a.recall,
        enter: a.enter == null ? null : b.enter - a.enter });
    }
  }
  if (surfaces.has("desktop") && surfaces.has("mobile")) {
    const desktop = surfaces.get("desktop"), mobile = surfaces.get("mobile");
    checkCoverage(desktop.map(pair => pair.a), mobile.map(pair => pair.a), "mobile");
    report.visible = segment([...desktop, ...mobile]);
  }
  return report;
}
