import test from "node:test";
import assert from "node:assert/strict";
import { checkCoverage, score, compare } from "./score.mjs";

const target = "medicine:0:1", other = "medicine:0:2", hidden = "medicine:1:1";
const task = {
  id: "c1", actor: 0, household: 0, size: 1, split: "validation", locale: "en",
  role: "member", family: "barcode", usage: "identifier", weight: 1, state: "positive",
  acceptable: [target], relevant: [target, other], forbidden: [hidden], critical: "identifier",
  query: "private", cookie: "private",
};
const negative = { ...task, id: "c2", state: "negative", acceptable: [], relevant: [], critical: null };
const observed = { status: "ok", surface: "json", results: [other, target, target], title: "private" };
const row = score(task, observed);
const empty = score(negative, { ...observed, results: [] });
const hit = score(task, { ...observed, results: [target, target] });

test("scores exact destination and distinct relevance, omits query and result data", () => {
  assert.equal(row.first, 0);
  assert.equal(row.wrongIdentifier, 1);
  assert.equal(row.top3, 1);
  assert.equal(row.reciprocalRank, 0.5);
  assert.equal(row.recall, 1);
  assert.equal(hit.recall, 0.5);
  assert.equal(hit.duplicates, 1);
  assert.doesNotMatch(JSON.stringify(row), /private|medicine/);
});

test("late exact names receive no credit beyond the twelve slots", () => {
  const late = score({ ...task, relevant: [target] }, {
    ...observed, results: [...Array(12).fill(other), target], retrieved: false,
  });
  assert.equal(late.recall, 0);
  assert.equal(late.miss, 1);
  assert.equal(late.cause, "retrieval");
});

test("counts negative failures, unrelated commands and forbidden destinations separately", () => {
  assert.equal(empty.correctEmpty, 1);
  assert.equal(score(negative, { ...observed, results: [], status: "error" }).correctEmpty, 0);
  assert.equal(score(negative, { ...observed, results: ["command:0:test"] }).falsePositive, 0);
  assert.equal(score(negative, observed).falsePositive, 1);
  assert.equal(score(task, { ...observed, results: [target, hidden] }).disclosure, 1);
  assert.equal(score(task, { ...observed, enter: "unknown" }).stale, 1);
  assert.throws(() => checkCoverage([task, negative], [hit], "json"));
  assert.throws(() => compare([hit], [hit]));
});

test("ambiguous alternatives cannot inflate unique success, Enter is checked independently", () => {
  const browser = { ...observed, surface: "desktop", enter: target, selected: other };
  const result = score({ ...task, state: "ambiguous", critical: null }, { ...browser, distinguishable: true });
  assert.equal(result.first, null);
  assert.equal(result.distinguishable, 1);
  const absent = score({ ...task, state: "ambiguous" }, { ...browser, results: [], distinguishable: true });
  assert.equal(absent.distinguishable, 0);
  assert.equal(score(task, browser).enter, 1);
  assert.equal(score(task, browser).completion, 0);
});

test("compares paired household clusters, rejects missing or repeated labels", () => {
  const before = [row, empty, { ...row, id: "c3", actor: 1, household: 1 }];
  const after = [empty, hit, before[2]];
  assert.throws(() => compare(before, after.slice(1)));
  assert.throws(() => compare(before, [...after, hit]));
  const { metrics } = compare(before, after).json.overall;
  assert.equal(metrics.first.before, 0);
  assert.equal(metrics.first.after, 0.5);
  assert.equal(metrics.first.gained, 1);
  assert.equal(metrics.first.unchanged, 1);
  assert.deepEqual(metrics.first.interval95, [0, 1]);
  assert.equal(metrics.recall.delta, -0.25);
});

test("equal user and usage estimates keep their own denominators", () => {
  const rows = [
    { ...hit, weight: 0.25 }, { ...hit, id: "c3", weight: 0.75 },
    { ...row, actor: 1, household: 1, id: "c4", weight: 0.5 }, { ...empty, actor: 1, weight: 0.5 },
  ];
  const report = compare(rows, rows).json;
  assert.equal(report.overall.metrics.first.before, 2 / 3);
  assert.equal(report.equalUser.metrics.first.before, 0.5);
  assert.equal(report.usageWeighted.metrics.first.before, 2 / 3);
});

test("both viewports must use the same labels and pool within households", () => {
  const desktop = { ...hit, surface: "desktop" };
  const mobile = { ...row, surface: "mobile" };
  const rows = [desktop, mobile];
  const result = compare(rows, rows).visible.primary.metrics.first;
  assert.equal(result.before, 0.5);
  assert.equal(result.households, 1);
  assert.equal(result.interval95, null);
  const mismatch = [desktop, { ...mobile, id: "c2" }];
  assert.throws(() => compare(mismatch, mismatch));
});

test("a measured safety failure cannot be hidden in a correct aggregate", () => {
  for (const critical of ["person", "strength"]) {
    const criticalTask = { ...task, critical, conflicts: [other] };
    const result = score(criticalTask, observed);
    assert.equal(result[critical === "person" ? "wrongPerson" : "wrongStrength"], 1);
  }
  const wide = Array.from({ length: 15 }, (_, i) => "medicine:0:" + i);
  const broad = score({ ...task, relevant: wide }, { ...observed, results: wide.slice(0, 12) });
  assert.equal(broad.recall, 0.8);
  assert.equal(broad.coverage, 1);
});
