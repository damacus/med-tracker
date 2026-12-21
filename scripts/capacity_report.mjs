import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const intervalMs = 5_000;
const warmupMs = 120_000;
const measurementMs = 600_000;
const levels = [10, 100, 250, 500];
const repetitions = 3;
const routeMix = [
  "dashboard_populated", "people", "dashboard_empty", "dashboard_populated",
  "medications", "person_detail", "dashboard_populated", "navigation",
  "episode_detail", "profile_implicit", "dashboard_populated", "people",
  "dashboard_empty", "dashboard_populated", "medications", "person_detail",
  "dashboard_populated", "navigation", "episode_detail", "profile_explicit",
];
const correctnessFailures = ["status", "redirect", "content"];
const failureReasons = [...correctnessFailures, "isolation", "timeout", "transport", "pool_timeout"];
const serverLimits = { p50: 50, p95: 150, p99: 300 };

class InvalidMeasurements extends Error {}

export function scheduledRoute(slot, activeSessions) {
  const user = slot % activeSessions;
  const period = Math.floor(slot / activeSessions);
  return routeMix[(user + period) % routeMix.length];
}

function requireMeasurement(condition, message) {
  if (!condition) throw new InvalidMeasurements(message);
}

function isMeasurement(value) {
  return Number.isFinite(value) && value >= 0;
}

function isCount(value) {
  return Number.isSafeInteger(value) && value >= 0;
}

function distribution(samples) {
  const sorted = [...samples].sort((a, b) => a - b);
  const percentile = fraction => sorted[Math.ceil(sorted.length * fraction) - 1] ?? null;
  return { samples: sorted.length, p50: percentile(0.5), p95: percentile(0.95), p99: percentile(0.99) };
}

function measurements() {
  return {
    offered: 0, sent: 0, failed: 0,
    reasons: Object.fromEntries(failureReasons.map(reason => [reason, 0])),
    server: [], client: [], scheduleDelay: [],
  };
}

function record(target, observation, reasons) {
  target.sent++;
  target.failed += Number(reasons.size > 0);
  for (const reason of reasons) target.reasons[reason]++;
  target.scheduleDelay.push(observation.delayMs);
  if (observation.serverMs !== undefined) target.server.push(observation.serverMs);
  if (observation.clientMs !== undefined) target.client.push(observation.clientMs);
}

function summarise(source) {
  const missed = source.offered - source.sent;
  const failed = source.failed + missed;
  return {
    counts: {
      offered: source.offered, sent: source.sent, missed, failed,
      succeeded: source.offered - failed, failureReasons: source.reasons,
    },
    failureRate: failed / source.offered,
    timingMs: {
      server: distribution(source.server),
      client: distribution(source.client),
      scheduleDelay: distribution(source.scheduleDelay),
    },
  };
}

function summariseRoute(source) {
  const summary = summarise(source);
  const server = summary.timingMs.server;
  const violations = [];
  if (!server.samples) violations.push("missing_server_samples");
  for (const [percentile, threshold] of Object.entries(serverLimits)) {
    if (server[percentile] >= threshold) violations.push("server_" + percentile);
  }
  if (correctnessFailures.some(reason => source.reasons[reason])) violations.push("correctness");
  if (source.reasons.isolation) violations.push("isolation");
  if (source.reasons.pool_timeout) violations.push("pool_timeout");
  return { ...summary, violations };
}

function resourceUsage(metrics, complete) {
  requireMeasurement(isCount(metrics?.samples) && (!complete || metrics.samples > 0), "Invalid resource sample count");
  requireMeasurement(isMeasurement(metrics.peakCpuPercent), "Invalid peak CPU");
  requireMeasurement(isCount(metrics.peakMemoryBytes), "Invalid peak memory");
  return {
    samples: metrics.samples, peakCpuPercent: metrics.peakCpuPercent, peakMemoryBytes: metrics.peakMemoryBytes,
  };
}

function summarisePool(pool, complete, observedTimeouts) {
  requireMeasurement(isCount(pool?.timeouts), "Invalid pool timeouts");
  requireMeasurement(isCount(pool.maxConnections) && pool.maxConnections > 0, "Invalid pool capacity");
  requireMeasurement(isCount(pool.peakInUse) && pool.peakInUse <= pool.maxConnections, "Invalid pool usage");
  requireMeasurement(Array.isArray(pool.waitsMs) && pool.waitsMs.every(isMeasurement), "Invalid pool waits");
  requireMeasurement(!complete || pool.waitsMs.length > 0, "Missing pool waits");
  return {
    timeouts: pool.timeouts,
    requestsWithTimeouts: observedTimeouts,
    peakInUse: pool.peakInUse,
    maxConnections: pool.maxConnections,
    waitMs: distribution(pool.waitsMs),
  };
}

export function evaluateRun(input) {
  const activeSessions = input?.activeSessions;
  requireMeasurement(levels.includes(activeSessions), "Invalid active session level");
  requireMeasurement(isCount(input.repeat) && input.repeat >= 1 && input.repeat <= repetitions, "Invalid repeat");
  requireMeasurement(typeof input.completed === "boolean", "Invalid completion state");
  requireMeasurement(typeof input.isolationFailure === "boolean", "Invalid isolation state");
  requireMeasurement(typeof input.unsafeResourcePressure === "boolean", "Invalid resource pressure state");
  requireMeasurement(isMeasurement(input.warmupMs) && isMeasurement(input.measurementMs), "Invalid run duration");

  const total = measurements();
  const routeMeasurements = Object.fromEntries([...new Set(routeMix)].map(route => [route, measurements()]));
  total.offered = activeSessions * measurementMs / intervalMs;
  for (let slot = 0; slot < total.offered; slot++) {
    routeMeasurements[scheduledRoute(slot, activeSessions)].offered++;
  }

  const observedSlots = new Set();
  requireMeasurement(Array.isArray(input.observations), "Invalid observations");
  for (const observation of input.observations) {
    const slot = observation?.slot;
    requireMeasurement(isCount(slot) && slot < total.offered, "Invalid scheduled slot");
    requireMeasurement(!observedSlots.has(slot), "Duplicate scheduled slot");
    observedSlots.add(slot);
    const delay = observation.delayMs;
    requireMeasurement(
      isMeasurement(delay) && delay < intervalMs &&
        slot * intervalMs / activeSessions + delay < Math.min(input.measurementMs, measurementMs),
      "Invalid scheduling delay",
    );
    const failures = observation.failures;
    requireMeasurement(Array.isArray(failures) && failures.every(reason => failureReasons.includes(reason)), "Invalid request failure reason");
    requireMeasurement(isMeasurement(observation.serverMs) || (failures.length && observation.serverMs === undefined), "Invalid server timing");
    requireMeasurement(isMeasurement(observation.clientMs) || (failures.length && observation.clientMs === undefined), "Invalid client timing");
    const reasons = new Set(failures);
    record(total, observation, reasons);
    record(routeMeasurements[scheduledRoute(slot, activeSessions)], observation, reasons);
  }

  const complete = input.completed && input.warmupMs >= warmupMs && input.measurementMs === measurementMs;
  const pool = summarisePool(input.pool, complete, total.reasons.pool_timeout);
  const resources = {
    app: resourceUsage(input.resources?.app, complete),
    database: resourceUsage(input.resources?.database, complete),
  };
  const summary = summarise(total);
  const routes = Object.fromEntries(Object.entries(routeMeasurements).map(([route, source]) => [route, summariseRoute(source)]));
  const violations = [];
  if (!complete) violations.push("incomplete");
  if (input.unsafeResourcePressure) violations.push("unsafe_resource_pressure");
  if (input.isolationFailure || total.reasons.isolation) violations.push("isolation");
  if (correctnessFailures.some(reason => total.reasons[reason])) violations.push("correctness");
  if (pool.timeouts || pool.requestsWithTimeouts) violations.push("pool_timeout");
  if (summary.counts.failed * 1_000 >= total.offered) violations.push("failure_rate");
  if (Object.values(routes).some(route => route.violations.some(reason =>
    reason === "missing_server_samples" || reason.startsWith("server_")))) {
    violations.push("route_latency");
  }
  const seconds = measurementMs / 1_000;
  return {
    activeSessions, repeat: input.repeat,
    warmupMs: input.warmupMs, measurementMs: input.measurementMs,
    passed: violations.length === 0, violations,
    ...summary,
    ratesPerSecond: {
      offered: total.offered / seconds,
      sent: total.sent / seconds,
      succeeded: summary.counts.succeeded / seconds,
    },
    routes, pool, resources,
  };
}

export function evaluateWorkload(input) {
  requireMeasurement(Array.isArray(input?.runs), "Invalid capacity workload");
  const runs = new Map(levels.map(level => [level, []]));
  let previousLevel = 0;
  for (const run of input.runs) {
    const report = evaluateRun(run);
    const current = runs.get(report.activeSessions);
    requireMeasurement(report.activeSessions >= previousLevel && report.repeat === current.length + 1, "Invalid run order");
    current.push(report);
    previousLevel = report.activeSessions;
  }

  let highestPassingLevel = null;
  let firstFailingLevel = null;
  let nextLevel = null;
  let stopped = false;
  const levelReports = [];
  for (const activeSessions of levels) {
    const completedRuns = runs.get(activeSessions);
    let state;
    if (stopped) {
      if (completedRuns.length) nextLevel = null;
      state = completedRuns.length ? "after_stop" : "not_run";
    } else if (completedRuns.some(run => !run.passed)) {
      state = "failed";
      firstFailingLevel = activeSessions;
      stopped = true;
    } else if (completedRuns.length < repetitions) {
      state = "incomplete";
      nextLevel = activeSessions;
      stopped = true;
    } else {
      state = "passed";
      if (activeSessions >= 100) highestPassingLevel = activeSessions;
    }
    levelReports.push({ activeSessions, state, runs: completedRuns });
  }
  return {
    complete: highestPassingLevel === levels.at(-1),
    highestPassingLevel, firstFailingLevel, nextLevel, levels: levelReports,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    requireMeasurement(process.argv.length === 3, "Expected one input file");
    const input = JSON.parse(readFileSync(process.argv[2], "utf8"));
    const report = evaluateWorkload(input);
    process.stdout.write(JSON.stringify(report, null, 2) + "\n");
    process.exitCode = report.complete ? 0 : 1;
  } catch (error) {
    const detail = error instanceof InvalidMeasurements ? " " + error.message + "." : "";
    process.stderr.write("Invalid capacity measurements." + detail + "\n");
    process.exitCode = 2;
  }
}
