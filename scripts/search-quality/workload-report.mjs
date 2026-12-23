import { readFileSync } from "node:fs";
import { windows } from "./replay.mjs";

function check(condition) {
  if (!condition) throw new Error("Invalid workload observation");
}

const count = value => Number.isSafeInteger(value) && value >= 0;
const measured = value => Number.isFinite(value) && value >= 0;
const ratio = (value, denominator) => denominator ? value / denominator : null;
const sum = (rows, field) => rows.reduce((total, row) => total + row[field], 0);
const scenarios = ["central", "light", "heavy", "burst"];

function verify(row, plan, partial) {
  check(measured(row.cpuMs) && measured(row.wallMs) && row.wallMs > 0 && row.seconds > 0);
  check(row.starts.length > 0 && Array.isArray(row.metrics));
  if (!partial) {
    check(row.seconds === plan.seconds && row.starts.length === plan.starts.length);
    check(row.wallMs >= plan.seconds * 1000 - 5 && row.metrics.length);
    const requests = sum(row.starts, "requests") + sum(row.starts, "labels");
    const failed = row.starts.filter(start => start.outcome === "failure").length;
    check(row.metrics.length >= requests - sum(row.starts, "cancelled") - failed &&
      row.metrics.length <= requests);
    for (const surface of ["desktop", "mobile", "http"]) {
      check(row.starts.filter(s => s.surface === surface).length ===
        plan.starts.filter(s => s.surface === surface).length);
    }
  }
  for (const start of row.starts) {
    check(["desktop", "mobile", "http"].includes(start.surface));
    check(["intended", "wrong", "empty", "failure", "abandoned"].includes(start.outcome));
    check(count(start.requests) && count(start.labels) && count(start.cancelled));
    check(start.cancelled <= start.requests);
    check(start.elapsed == null || measured(start.elapsed));
    check(measured(start.lateMs));
  }
  for (const { server, db, calls, errors } of row.metrics) {
    check(measured(server) && measured(db) && count(calls) && count(errors));
  }
}

function distribution(field, samples) {
  samples.sort((a, b) => a - b);
  const p = fraction => samples[Math.ceil(samples.length * fraction) - 1] ?? null;
  return { [field + "N"]: samples.length, [field + "P50"]: p(0.5), [field + "P95"]: p(0.95) };
}

function summarise(rows) {
  const starts = rows.flatMap(row => row.starts);
  const metrics = rows.flatMap(row => row.metrics);
  const n = starts.length;
  const outcome = kind => starts.filter(s => s.outcome === kind).length;
  const completions = n - outcome("failure") - outcome("abandoned");
  const wallMs = sum(rows, "wallMs");
  const result = {
    repetitions: rows.length, starts: n, completions,
    intended: outcome("intended"), wrong: outcome("wrong"), empty: outcome("empty"),
    failures: outcome("failure"), abandoned: outcome("abandoned"), successRate: outcome("intended") / n,
    measuredResponses: metrics.length, dbErrors: sum(metrics, "errors"), wallMs,
    offeredPerSecond: n / sum(rows, "seconds"), achievedPerSecond: n * 1000 / wallMs,
    ...distribution("server", metrics.map(m => m.server)),
    ...distribution("db", metrics.map(m => m.db)),
    ...distribution("lateMs", starts.map(s => s.lateMs)),
  };
  for (const surface of ["desktop", "mobile", "http"]) {
    const samples = starts.filter(s => s.surface === surface && s.elapsed != null &&
      s.outcome !== "abandoned" && s.outcome !== "failure");
    Object.assign(result, distribution(surface, samples.map(s => s.elapsed)));
  }
  const totals = {
    requests: sum(starts, "requests") + sum(starts, "labels"), labels: sum(starts, "labels"),
    cancelled: sum(starts, "cancelled"), retries: 0,
    calls: sum(metrics, "calls"), cpuMs: sum(rows, "cpuMs"), dbMs: sum(metrics, "db"),
  };
  for (const [name, value] of Object.entries(totals)) {
    result[name] = value;
    result[name + "PerStart"] = value / n;
    result[name + "PerCompletion"] = ratio(value, completions);
  }
  return result;
}

export function report(before, after, partial = false) {
  const plans = new Map(windows().map(plan => [plan.name, plan]));
  const result = {};
  if (partial) result.warning = "Incomplete workload. Do not infer a performance or adoption decision.";
  check(before.length > 0 && before.length === after.length);
  const groups = rows => {
    const byWindow = Map.groupBy(rows, row => row.name);
    if (!partial) check([...plans.keys()].every(name => byWindow.has(name)));
    for (const row of rows) {
      check(plans.has(row.name));
      verify(row, plans.get(row.name), partial);
    }
    return byWindow;
  };
  const left = groups(before), right = groups(after);
  for (const [name, rows] of left) {
    check(right.get(name)?.length === rows.length);
    for (const [i, row] of rows.entries()) {
      const paired = right.get(name)[i];
      check(paired.seconds === row.seconds && paired.starts.length === row.starts.length);
    }
  }
  for (const scenario of scenarios) {
    const matches = row => row.name.startsWith(scenario);
    if (!before.some(matches)) continue;
    const a = summarise(before.filter(matches)), b = summarise(after.filter(matches));
    if (!partial && scenario === "central") {
      for (const arm of [a, b]) check(arm.desktopN >= 100 && arm.mobileN >= 100);
    }
    result[scenario] = {};
    for (const [key, value] of Object.entries(a)) {
      const delta = value == null || b[key] == null ? null : b[key] - value;
      result[scenario][key] = {
        before: value, after: b[key], delta, percent: delta == null ? null : ratio(delta * 100, value),
      };
    }
  }
  return result;
}

if (import.meta.main) {
  try {
    const args = process.argv.slice(2);
    const partial = args.at(-1) === "--partial";
    if (partial) args.pop();
    check(args.length === 2);
    const read = path => readFileSync(path, "utf8").trim().split("\n").map(line => JSON.parse(line));
    console.log(JSON.stringify(report(read(args[0]), read(args[1]), partial)));
  } catch {
    console.error("Cannot compare workload. Supply matched before.jsonl after.jsonl [--partial].");
    process.exitCode = 1;
  }
}
