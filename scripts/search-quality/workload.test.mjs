import test from "node:test";
import assert from "node:assert/strict";
import { replay, samples, outcome, unsealedWindows } from "./workload.mjs";
import { cases } from "./manifest.mjs";
import { Disclosure } from "./replay.mjs";

test("load excludes sealed actors and preserves distinct users within every burst", () => {
  const actors = new Set([...cases("development"), ...cases("validation")].map(task => task.actor));
  const plan = unsealedWindows(actors);
  assert.deepEqual(plan, unsealedWindows(actors));
  for (const { name, starts } of plan) {
    assert.ok(starts.every(start => actors.has(start.actor)));
    if (name.startsWith("burst")) assert.equal(new Set(starts.map(s => s.actor)).size, 10);
  }
});

test("a hidden intermediate result is fatal even after cancellation before abandonment", async () => {
  const send = async (path, { signal }) => {
    if (!path.endsWith("q=a")) return Response.json({ results: [] });
    await new Promise(resolve => signal.addEventListener("abort", resolve));
    return Response.json({ results: [{ path: "/hidden" }] });
  };
  await assert.rejects(replay(actor, task, { ...plan, pattern: "pause", abandon: true },
    { requests: 0, cancelled: 0 }, false, new AbortController().signal, send), Disclosure);
  assert.throws(() => outcome({ results: ["unknown"], outcome: "abandoned" }, task), Disclosure);
});

const actor = { base: "http://127.0.0.1:9999/search", cookie: "secret", keys: new Map([["/a", "target"]]) };
const task = { typing: ["a", "ab", "abc", "abcd"], acceptable: ["target"], forbidden: [] };
const plan = { think: 0, pattern: "fast", abandon: false };

test("opening, debounced fast typing, abandonment and labels match request counts", async () => {
  const seen = [];
  const send = async (path, { headers, redirect }) => {
    assert.equal(headers.cookie, "secret");
    assert.equal(redirect, "error");
    seen.push(path);
    return Response.json({ results: [{ path: "/a" }] });
  };
  const stats = { labels: 0, requests: 0, cancelled: 0 };
  const result = await replay(actor, task, plan, stats, true, new AbortController().signal, send);
  assert.equal(outcome(result, task), "intended");
  assert.deepEqual(stats, { requests: 2, labels: 1, cancelled: 0 });
  assert.equal(seen.length, 3);
  const abandoned = await replay(actor, task, { ...plan, abandon: true }, stats, false,
    new AbortController().signal, send);
  assert.equal(outcome(abandoned, task), "abandoned");
  assert.equal(stats.requests, 3);
});

test("paused, superseded dispatch receives cancellation without losing the final request", async () => {
  const stats = { labels: 0, requests: 0, cancelled: 0 };
  const send = async (path, { signal }) => {
    if (path.endsWith("q=a")) return new Promise((_, reject) => {
      signal.addEventListener("abort", () => reject(signal.reason));
    });
    return Response.json({ results: [] });
  };
  const result = await replay(actor, task, { ...plan, pattern: "pause" }, stats, false,
    new AbortController().signal, send);
  assert.equal(outcome(result, task), "empty");
  assert.equal(stats.requests, 3);
  assert.equal(stats.cancelled, 1);
});

test("access, unavailable and wrong responses remain distinct", () => {
  assert.throws(() => outcome({ results: ["unknown"] }, task));
  assert.throws(() => outcome({ results: ["hidden"] }, { ...task, forbidden: ["hidden"] }));
  assert.equal(outcome({ results: ["other"], enter: "other" }, task), "wrong");
  assert.equal(outcome({ outcome: "failure" }, task), "failure");
});

test("a hidden command on open aborts a journey even when the final query is safe", async () => {
  const send = async () => Response.json({ results: [{ path: "/unknown" }] });
  await assert.rejects(replay(actor, task, plan, { requests: 0 }, false, new AbortController().signal, send));
});

test("rejects telemetry gaps and discards disturbed windows", () => {
  const host = (at, cpuMs) => ({ at, cpuMs, quiet: 2, busy: false });
  const start = host(10000, 50), finish = host(15000, 55);
  assert.equal(samples([start, finish], start.at, 16000).cpuMs, 5);
  assert.equal(samples([start, { ...finish, busy: true }], start.at, 16000).busy, true);
  assert.throws(() => samples([start, finish], start.at, 30000));
  assert.throws(() => samples([start, host(30000, 60)], start.at, 31000));
  assert.throws(() => samples([start, host(15000, 45)], start.at, 16000));
});
