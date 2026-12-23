import test from "node:test";
import assert from "node:assert/strict";
import { report } from "./workload-report.mjs";
import { windows } from "./replay.mjs";

const window = {
  name: "central", seconds: 3600, wallMs: 3602000, cpuMs: 20,
  starts: [
    { surface: "desktop", outcome: "intended", requests: 3, labels: 1, cancelled: 1, elapsed: 180, lateMs: 1 },
    { surface: "http", outcome: "abandoned", requests: 1, labels: 0, cancelled: 1, lateMs: 12 },
  ],
  metrics: [{ server: 3, db: 1, calls: 12, errors: 0 }, { server: 7, db: 5, calls: 20, errors: 0 }],
};

test("uses measured work including cancelled requests, separates starts and completions", () => {
  const after = { ...window, cpuMs: 15 };
  const { warning, central } = report([window], [after], true);
  assert.match(warning, /incomplete/i);
  assert.equal(central.callsPerStart.before, 16);
  assert.equal(central.callsPerCompletion.before, 32);
  assert.equal(central.requests.before, 5);
  assert.equal(central.serverP95.before, 7);
  assert.equal(central.desktopN.before, 1);
  assert.equal(central.mobileP95.before, null);
  assert.equal(central.cpuMsPerStart.delta, -2.5);
  assert.equal(central.cpuMsPerStart.percent, -25);
});

test("rejects missing, invalid and unmatched windows", () => {
  assert.throws(() => report([window], [window]));
  for (const bad of [{ name: "light0" }, { cpuMs: -1 }, { starts: [] }, { metrics: [{}] }]) {
    assert.throws(() => report([window], [{ ...window, ...bad }], true));
  }
});

test("counts repetitions and validates each window against the seeded schedule", () => {
  const all = windows().map(({ name, seconds, starts }) => ({
    ...window, name, seconds, wallMs: 1000 * seconds,
    metrics: Array(3 * starts.length).fill(window.metrics[0]),
    starts: starts.map(({ surface }) => ({ ...window.starts[0], surface })),
  }));
  const result = report(all, all);
  assert.equal(result.central.starts.before, 400);
  assert.equal(result.heavy.starts.before, 1000);
  assert.equal(result.light.starts.before, 50);
  assert.equal(result.burst.repetitions.before, 10);
  assert.throws(() => report(all.slice(1), all.slice(1)));
  for (const count of [1, 1601]) {
    const invalid = [{ ...all[0], metrics: Array(count).fill(window.metrics[0]) }, ...all.slice(1)];
    assert.throws(() => report(invalid, invalid));
  }
  for (const surface of ["desktop", "mobile"]) {
    const starts = all[0].starts.map(s => s.surface === surface ? { ...s, outcome: "failure" } : s);
    const invalid = [{ ...all[0], starts }, ...all.slice(1)];
    assert.throws(() => report(invalid, invalid));
  }
});
