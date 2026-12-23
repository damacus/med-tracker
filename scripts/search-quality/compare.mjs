import { readFileSync, writeFileSync } from "node:fs";
import { sample } from "./replay.mjs";
import { cases } from "./manifest.mjs";
import { checkCoverage, compare, score } from "./score.mjs";

function load(path) {
  const rows = readFileSync(path, "utf8").trim().split("\n").map(line => JSON.parse(line));
  for (const [split, group] of Map.groupBy(rows, row => row.split)) {
    const tasks = cases(split);
    if (split === "test" && new Set(group.map(r => r.surface)).size !== 4) throw Error("Missing surface");
    for (const surface of new Set(group.map(row => row.surface))) {
      const actual = group.filter(row => row.surface === surface);
      const expected = surface === "desktop" || surface === "mobile"
        ? sample(tasks) : tasks;
      checkCoverage(expected, actual, surface);
      const schema = score(expected[0], { surface, results: [], status: "ok" });
      for (const row of actual) {
        if (Object.keys(row).length !== Object.keys(schema).length ||
            Object.keys(row).some(key => !Object.hasOwn(schema, key)) ||
            ![null, "access", "error", "cancelled", "retrieval", "ranking", "absent"].includes(row.cause)) {
          throw new Error("Invalid score schema");
        }
      }
    }
  }
  return rows;
}

try {
  const [, , baseline, candidate, detail] = process.argv;
  const changes = [];
  const report = compare(load(baseline), load(candidate), row => changes.push(JSON.stringify(row)));
  if (detail) writeFileSync(detail, changes.join("\n") + "\n", { flag: "wx", mode: 0o600 });
  console.log(JSON.stringify(report));
} catch {
  console.error("Cannot compare search scores. Check paired JSONL coverage and use a new detail file.");
  process.exitCode = 1;
}
