import { randomInt } from "node:crypto";
import { appendFileSync, existsSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as wait } from "node:timers/promises";
import { observe, signedIn } from "./browser.mjs";
import { cases } from "./manifest.mjs";
import { authorized, Disclosure, inputEvents, randomSequence, resolve, windows } from "./replay.mjs";

function check(condition) {
  if (!condition) throw new Error("Invalid workload run");
}

export function outcome(result, task) {
  authorized([...(result.results ?? []), result.enter], task.forbidden);
  if (result.outcome === "failure" || result.outcome === "abandoned") return result.outcome;
  if (!result.results.length) return "empty";
  return task.acceptable.includes(result.enter) ? "intended" : "wrong";
}

function request(user, path, signal, send) {
  return send(user.base + path, {
    headers: { cookie: user.cookie, "accept-language": user.locale, accept: "application/json" },
    redirect: "error", signal: AbortSignal.any([signal, AbortSignal.timeout(15000)]),
  }).then(response => {
    check(response.ok);
    return response.json();
  });
}

export async function replay(user, task, plan, stats, labels, signal, send = fetch) {
  if (labels) {
    stats.labels++;
    await request(user, "/labels.json", signal, send);
  }
  async function search(value, current) {
    stats.requests++;
    const path = ".json?q=" + encodeURIComponent(value.trim());
    const data = await request(user, path, AbortSignal.any([signal, current.signal]), send);
    const result = resolve(data.results, user.keys);
    authorized(result.results, task.forbidden);
    return result;
  }
  await search("", new AbortController());
  const events = inputEvents(task, plan.pattern);
  for (let i = 0; i < events.length; i++) {
    const { value } = events[i];
    if (plan.abandon && i + 1 >= events.length / 2) return { outcome: "abandoned" };
    const pause = events[i + 1]?.delay;
    const start = performance.now();
    if (pause <= 150) {
      await wait(pause, null, { signal });
      continue;
    }
    await wait(150, null, { signal });
    const current = new AbortController();
    if (pause == null) {
      const result = await search(value, current);
      const elapsed = performance.now() - start;
      await wait(plan.think, null, { signal });
      return { ...result, enter: result.results[0], elapsed };
    }
    const cancellation = setTimeout(() => current.abort(), pause - 150);
    try {
      await search(value, current);
    } catch (error) {
      if (error instanceof Disclosure || !current.signal.aborted) throw error;
      stats.cancelled++;
    } finally {
      clearTimeout(cancellation);
    }
    await wait(Math.max(0, pause - (performance.now() - start)), null, { signal });
  }
  throw new Error("Missing typing trace");
}

export function samples(history, from, now) {
  const rows = history.filter(row => row.at >= from);
  check(rows.length && rows[0].at === from && now - rows.at(-1).at <= 12000);
  for (const [i, row] of rows.entries()) {
    check(Number.isFinite(row.cpuMs) && row.cpuMs >= 0 && typeof row.busy === "boolean");
    check(row.at <= now && (!i || (row.at > rows[i - 1].at && row.at - rows[i - 1].at <= 12000 &&
      row.cpuMs >= rows[i - 1].cpuMs)));
  }
  return { cpuMs: rows.at(-1).cpuMs - rows[0].cpuMs, busy: rows.some(row => row.busy) };
}

const counters = () => ({ requests: 0, cancelled: 0, labels: 0 });
const sleepUntil = (at, signal) => wait(Math.max(0, at - performance.now()), null, { signal });

async function journey(browser, user, task, plan, at, labels, signal) {
  let session, result;
  const stats = counters();
  const http = plan.surface === "http";
  await sleepUntil(at - (http ? 0 : 2000), signal);
  let lateMs;
  try {
    if (!http) session = await signedIn(browser, user, plan.surface);
    await sleepUntil(at, signal);
    lateMs = Math.max(0, performance.now() - at);
    result = http ? await replay(user, task, plan, stats, labels, signal)
      : await observe(session, task, user.keys, plan);
  } catch (error) {
    if (error instanceof Disclosure) throw error;
    signal.throwIfAborted();
    result = { outcome: "failure" };
  } finally {
    if (session) {
      await session.close();
      Object.assign(stats, session.stats);
    }
  }
  return { ...stats, lateMs: lateMs ?? Math.max(0, performance.now() - at),
    surface: plan.surface, outcome: outcome(result, task), elapsed: result.elapsed };
}

async function calibrate(browser, users, tasks, full, log, signal) {
  const task = tasks.find(t => t.split === "development" && t.family === "barcode");
  const user = users[task.actor];
  let labels;
  for (const pattern of full ? ["fast", "pause", "correct", "paste", "abandon"] : ["fast"]) {
    const plan = { surface: "desktop", pattern, abandon: pattern === "abandon", think: 250 };
    const actual = await journey(browser, user, task, plan, performance.now(), false, signal);
    check(actual.outcome !== "failure" && actual.labels <= 1);
    labels ??= Boolean(actual.labels);
    const http = await journey(browser, user, task, { ...plan, surface: "http" }, performance.now(), labels, signal);
    log({ event: "calibration", pattern, browser: actual.requests, http: http.requests,
      browserLabels: actual.labels, httpLabels: http.labels,
      browserCancelled: actual.cancelled, httpCancelled: http.cancelled });
    check(http.outcome !== "failure" && actual.labels === http.labels && actual.requests === http.requests);
  }
  return labels;
}

function lines(path, offset = 0) {
  const data = readFileSync(path).subarray(offset).toString();
  return data.slice(0, data.lastIndexOf("\n") + 1).split("\n").filter(Boolean).map(line => JSON.parse(line));
}

function shuffle(rows) {
  for (let i = rows.length - 1; i > 0; i--) {
    const j = randomInt(i + 1);
    [rows[i], rows[j]] = [rows[j], rows[i]];
  }
  return rows;
}

// Substitute before filtering or reversing windows so both revisions use the same
// actors, even when the candidate has already been frozen for quality scoring.
export function unsealedWindows(actors) {
  const random = randomSequence();
  const available = [...actors].sort((a, b) => a - b);
  const schedule = windows();
  const substitutions = new Map();
  for (const { name, starts } of schedule) {
    const burst = name.startsWith("burst");
    const used = new Set(starts.map(start => start.actor));
    for (const start of starts) {
      if (actors.has(start.actor)) continue;
      let replacement = substitutions.get(start.actor);
      if (replacement == null || (burst && used.has(replacement))) {
        const choices = burst ? available.filter(actor => !used.has(actor)) : available;
        check(choices.length);
        replacement = choices[Math.floor(random() * choices.length)];
        substitutions.set(start.actor, replacement);
      }
      start.actor = replacement;
      used.add(replacement);
    }
  }
  return schedule;
}

export async function workload({ users, browser, dir, options }) {
  const path = name => join(dir, name + ".jsonl");
  const append = (name, row) => appendFileSync(path(name), JSON.stringify(row) + "\n", { mode: 0o600 });
  const log = row => append("progress", { at: Date.now(), ...row });
  const tasks = ["development", "validation"].flatMap(split => cases(split));
  const byActor = Map.groupBy(tasks, task => task.actor);
  const taskFor = plan => {
    const group = byActor.get(plan.actor).filter(task => task.usage === plan.usage);
    return group[Math.floor(plan.pick * group.length)];
  };
  const schedule = unsealedWindows(new Set(byActor.keys())).filter(w => !options.only || options.only.includes(w.name));
  check(schedule.length && (!options.only || options.only.length === schedule.length));
  if (options.reverse) schedule.reverse();
  writeFileSync(path("workload"), "", { flag: "wx", mode: 0o600 });

  const controller = new AbortController();
  const { signal } = controller;
  const host = () => {
    check(!existsSync(join(dir, "stop")));
    const history = lines(path("host"));
    check(history.length && Date.now() - history.at(-1).at < 12000);
    return history;
  };
  async function quiet() {
    const deadline = Date.now() + 600000;
    while (Date.now() < deadline) {
      const latest = host().at(-1);
      if (latest.quiet >= 2 && !latest.busy) return latest.at;
      await wait(1000, null, { signal });
    }
    throw new Error("No quiet interval");
  }

  const monitor = setInterval(() => {
    try { host(); } catch { controller.abort(); }
  }, 1000);
  try {
    await quiet();
    const labels = await calibrate(browser, users, tasks, options.calibrate, log, signal);
    await wait(6000, null, { signal });
    for (const { name, seconds, starts } of schedule) {
      for (let attempt = 1; ; attempt++) {
        check(attempt <= 3);
        const from = await quiet();
        const offset = statSync(path("metrics")).size;
        log({ event: "starting", name, attempt });
        const start = performance.now();
        const journeys = starts.map(plan => journey(browser, users[plan.actor], taskFor(plan),
          plan, start + plan.at, labels, signal));
        const observations = await Promise.all(journeys);
        await sleepUntil(start + seconds * 1000, signal);
        const wallMs = performance.now() - start;
        const end = Date.now();
        await wait(6000, null, { signal });
        const history = host();
        check(history.at(-1).at >= end);
        const { busy, cpuMs } = samples(history, from, Date.now());
        if (busy) {
          log({ event: "disturbed", name, attempt });
          continue;
        }
        const metrics = lines(path("metrics"), offset);
        check(metrics.length);
        append("workload", { name, seconds, wallMs, cpuMs, starts: shuffle(observations), metrics });
        log({ event: "completed", name, attempt });
        break;
      }
    }
  } finally {
    clearInterval(monitor);
    controller.abort();
  }
}
