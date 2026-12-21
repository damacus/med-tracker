import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { evaluateRun, evaluateWorkload, scheduledRoute } from "../../scripts/capacity_report.mjs";

function run(activeSessions = 100, repeat = 1) {
  return {
    activeSessions,
    repeat,
    completed: true,
    warmupMs: 120_000,
    measurementMs: 600_000,
    isolationFailure: false,
    unsafeResourcePressure: false,
    resources: {
      app: { samples: 20, peakCpuPercent: 60, peakMemoryBytes: 524_288_000 },
      database: { samples: 20, peakCpuPercent: 40, peakMemoryBytes: 262_144_000 },
    },
    pool: { timeouts: 0, waitsMs: [0, 1, 2], peakInUse: 8, maxConnections: 12 },
    observations: Array.from({ length: activeSessions * 120 }, (_, slot) => ({
      slot, delayMs: 1, serverMs: 10, clientMs: 20, failures: [],
    })),
  };
}

test("derives offered load from the pinned schedule and retains distinct timing distributions", () => {
  const input = run();
  const report = evaluateRun(input);
  assert.equal(report.passed, true);
  assert.equal(report.counts.offered, 12_000);
  assert.equal(report.counts.succeeded, 12_000);
  assert.deepEqual(report.ratesPerSecond, { offered: 20, sent: 20, succeeded: 20 });
  assert.equal(report.routes.dashboard_populated.counts.offered, 3_600);
  assert.equal(report.routes.profile_implicit.counts.offered, 600);
  assert.equal(report.routes.profile_explicit.counts.offered, 600);
  assert.equal(report.routes.navigation.counts.offered, 1_200);
  assert.deepEqual(report.routes.people.timingMs.server, { samples: 1200, p50: 10, p95: 10, p99: 10 });
  assert.deepEqual(report.routes.people.timingMs.client, { samples: 1200, p50: 20, p95: 20, p99: 20 });
  assert.equal(report.routes.people.timingMs.scheduleDelay.p95, 1);
  assert.equal(report.pool.waitMs.p95, 2);
  assert.equal(report.pool.peakInUse, 8);
  assert.equal(report.resources.app.peakCpuPercent, 60);
  assert.notEqual(scheduledRoute(0, 100), scheduledRoute(100, 100));
});

test("counts absent sends as failures and includes them in the offered denominator", () => {
  const input = run();
  input.observations.splice(0, 11);
  let report = evaluateRun(input);
  assert.equal(report.passed, true);
  assert.equal(report.counts.missed, 11);
  assert.equal(report.counts.failed, 11);
  assert.equal(report.ratesPerSecond.offered, 20);
  assert.equal(report.ratesPerSecond.sent, 11_989 / 600);
  input.observations.shift();
  report = evaluateRun(input);
  assert.equal(report.passed, false);
  assert.equal(report.counts.missed, 12);
  assert.equal(report.failureRate, 0.001);
  assert.ok(report.violations.includes("failure_rate"));
  assert.equal(Object.values(report.routes).reduce((sum, route) => sum + route.counts.missed, 0), 12);
});

test("counts overlapping failure reasons once per scheduled request and fails immediately on correctness or isolation", () => {
  for (const reason of ["status", "redirect", "content", "isolation", "pool_timeout"]) {
    const input = run();
    input.observations[0].failures = ["timeout", reason, reason];
    const report = evaluateRun(input);
    const route = report.routes[scheduledRoute(0, 100)];
    const expectedViolation = { isolation: "isolation", pool_timeout: "pool_timeout" }[reason] ?? "correctness";
    assert.equal(report.passed, false);
    assert.equal(report.counts.failed, 1);
    assert.equal(report.counts.failureReasons[reason], 1);
    assert.equal(report.counts.failureReasons.timeout, 1);
    assert.equal(route.counts.failed, 1);
    assert.ok(report.violations.includes(expectedViolation));
  }
});

test("fails on global pool timeouts, pressure and incomplete periods", () => {
  const input = run();
  input.pool.timeouts = 1;
  input.unsafeResourcePressure = true;
  input.isolationFailure = true;
  input.completed = false;
  input.measurementMs -= 250;
  input.warmupMs--;
  input.observations.splice(-5);
  const report = evaluateRun(input);
  assert.equal(report.passed, false);
  assert.deepEqual(report.violations, ["incomplete", "unsafe_resource_pressure", "isolation", "pool_timeout"]);
  assert.equal(report.counts.failureReasons.isolation, 0);
  assert.equal(report.counts.failed, 5);
});

test("does not accept a measurement window longer than the offered schedule", () => {
  const input = run();
  input.measurementMs = 1_200_000;
  const report = evaluateRun(input);
  assert.equal(report.passed, false);
  assert.deepEqual(report.violations, ["incomplete"]);
});

test("uses per-route nearest-rank server latency and treats exact limit values as breaches", () => {
  const routeName = "navigation";
  for (const [percentile, limit, firstSlowIndex] of [["p50", 50, 599], ["p95", 150, 1139], ["p99", 300, 1187]]) {
    const input = run();
    const navigation = input.observations.filter(({ slot }) => scheduledRoute(slot, 100) === routeName);
    for (const observation of navigation.slice(firstSlowIndex)) observation.serverMs = limit;
    const report = evaluateRun(input);
    assert.equal(report.passed, false);
    assert.equal(report.routes[routeName].timingMs.server[percentile], limit);
    assert.ok(report.routes[routeName].violations.includes("server_" + percentile));
    assert.deepEqual(report.routes.people.violations, []);
  }
});

test("refuses invalid schedules, missing successful timing and absent metrics", () => {
  const input = run();
  input.observations[1].slot = 0;
  assert.throws(() => evaluateRun(input), /Duplicate scheduled slot/);
  input.observations[1].slot = 12_000;
  assert.throws(() => evaluateRun(input), /Invalid scheduled slot/);
  input.observations[1].slot = 1;
  input.observations[1].delayMs = 5_000;
  assert.throws(() => evaluateRun(input), /Invalid scheduling delay/);
  input.observations[1].delayMs = 1;
  delete input.observations[1].serverMs;
  assert.throws(() => evaluateRun(input), /Invalid server timing/);
  input.observations[1].serverMs = 10;
  input.pool.waitsMs = [];
  assert.throws(() => evaluateRun(input), /Missing pool waits/);
});

test("leaves no synthetic patient data, raw URLs or tokens in a report or validation error", () => {
  const secret = "/people/made-up-secret?session=private-token";
  const input = run();
  input.url = secret;
  input.resources.app.labels = { patient: secret };
  input.observations[0].url = secret;
  input.observations[0].cookie = secret;
  assert.ok(!JSON.stringify(evaluateRun(input)).includes(secret));
  input.observations[0].failures = [secret];
  assert.throws(() => evaluateRun(input), error => !error.message.includes(secret));
});

test("qualifies only after three passing repeats and never credits a higher level after a failure", () => {
  const first = [run(10, 1), run(10, 2), run(10, 3), run(100, 1), run(100, 2)];
  let report = evaluateWorkload({ runs: first });
  assert.equal(report.highestPassingLevel, null);
  assert.equal(report.nextLevel, 100);
  assert.equal(report.levels[1].state, "incomplete");

  first.push(run(100, 3));
  report = evaluateWorkload({ runs: first });
  assert.equal(report.highestPassingLevel, 100);
  assert.equal(report.nextLevel, 250);

  const failure = run(250, 1);
  failure.pool.timeouts = 1;
  report = evaluateWorkload({ runs: [...first, failure, run(500, 1)] });
  assert.equal(report.highestPassingLevel, 100);
  assert.equal(report.firstFailingLevel, 250);
  assert.equal(report.nextLevel, null);
  assert.equal(report.levels[3].state, "after_stop");
  assert.throws(() => evaluateWorkload({ runs: [...first, first[0]] }), /Invalid run order/);
});

test("the report command emits constant errors and returns a failing status for unmet criteria", () => {
  const directory = mkdtempSync(join(tmpdir(), "medtracker-capacity-"));
  try {
    const path = join(directory, "synthetic input.json");
    const cli = new URL("../../scripts/capacity_report.mjs", import.meta.url);
    const input = run(10);
    input.unsafeResourcePressure = true;
    writeFileSync(path, JSON.stringify({ runs: [input] }));
    let result = spawnSync(process.execPath, [cli.pathname, path], { encoding: "utf8" });
    assert.equal(result.status, 1);
    assert.equal(JSON.parse(result.stdout).firstFailingLevel, 10);
    assert.equal(result.stderr, "");
    input.observations[0].failures = ["/synthetic-sensitive-input"];
    writeFileSync(path, JSON.stringify({ runs: [input] }));
    result = spawnSync(process.execPath, [cli.pathname, path], { encoding: "utf8" });
    assert.equal(result.status, 2);
    assert.equal(result.stdout, "");
    assert.equal(result.stderr, "Invalid capacity measurements. Invalid request failure reason.\n");
    writeFileSync(path, "{ synthetic-sensitive-input");
    result = spawnSync(process.execPath, [cli.pathname, path], { encoding: "utf8" });
    assert.equal(result.status, 2);
    assert.equal(result.stdout, "");
    assert.equal(result.stderr, "Invalid capacity measurements.\n");
  } finally {
    rmSync(directory, { recursive: true });
  }
});
