import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { dirname, join, matchesGlob, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const dockerInputs = [
  "Dockerfile", ".dockerignore", "Cargo.toml", "Cargo.lock", "build.rs", ".cargo/**", "migration/**",
  "src/*.rs", "src/bin/**", "src/telemetry/**", "src/models/platform.rs", "src/models/platform/**",
  "src/models/settings.rs", "src/models/storage.rs", "src/**/scheduler.rs", "src/**/worker.rs",
  "src/models/nhs_dmd.rs", "src/models/profile/avatar.rs", "src/models/care/review_prompts/refresh.rs",
  "src/models/care/data_exports/jobs.rs", "src/models/canary.rs", "src/models/care/weekly_recap.rs",
  "assets/reports/fonts/**", "assets/static/css/app.css",
  "config/production.yaml", "deploy/helm/**", "compose.production.yaml", "package.json", "package-lock.json",
  "scripts/*loco_image*.mjs", "scripts/*upgrade_release*.mjs", "tests/care_api/scheduler_image.rs",
  "tests/scheduler_process.rs", "examples/api-fixtures.rs", "Taskfile.yml", "Taskfiles/host.yml",
  ".github/workflows/loco-images.yml", ".github/workflows/release-please.yml", "release-please-config.json",
];

export function needsDockerBuild(paths) {
  return paths.some(path => dockerInputs.some(pattern => matchesGlob(path, pattern)));
}

export function builderKey(dockerfile) {
  const builder = dockerfile.match(/^FROM rust:[\s\S]+?(?=^FROM dependencies AS development$)/m);
  if (!builder) throw new Error("Missing Rust builder stages");
  return createHash("sha256").update(builder[0]).digest("hex");
}

export function check(root, rustVersion) {
  const read = (name) => readFileSync(join(root, name), "utf8");
  const dockerfile = read("Dockerfile");
  const mise = read("mise.toml");
  const ci = read(".github/workflows/ci.yml");
  const workflow = read(".github/workflows/loco-images.yml");
  const cargo = read("Cargo.toml");
  const rust = dockerfile.match(/FROM rust:([\d.]+)-/)[1];
  const toolchains = [...ci.matchAll(/toolchain: (\S+)/g)].map((match) => match[1]);
  const releaseSeries = (version) => version.split(".").slice(0, 2).join(".");
  if (releaseSeries(rust) !== releaseSeries(rustVersion) || !toolchains.length || toolchains.some((toolchain) => toolchain !== "stable")) {
    throw new Error(`Rust image ${rust} must match the major and minor version of app CI stable ${rustVersion}`);
  }
  const minimum = cargo.match(/rust-version = "([\d.]+)"/)[1];
  const actualParts = rust.split(".").map(Number);
  const minimumParts = minimum.split(".").map(Number);
  for (let index = 0; index < Math.max(actualParts.length, minimumParts.length); index += 1) {
    const actual = actualParts[index] ?? 0;
    const required = minimumParts[index] ?? 0;
    if (actual < required) throw new Error(`Rust image ${rust} is older than application MSRV ${minimum}`);
    if (actual > required) break;
  }
  const node = dockerfile.match(/FROM node:([\d.]+)-/)[1];
  const major = node.split(".")[0];
  const appNode = mise.match(/^node = "(\d+)"/m)[1];
  const ciNodes = [...ci.matchAll(/node-version: "(\d+)"/g)].map((match) => match[1]);
  if (major !== appNode || !ciNodes.length || ciNodes.some((version) => version !== major)) {
    throw new Error(`Node image ${node} must match mise ${appNode} and app CI`);
  }
  const tasks = (source) => new Set([...source.matchAll(/uses: arduino\/setup-task@[^\n]+\n\s+with:\n\s+version: ([\d.]+)/g)].map((match) => match[1]));
  const appTasks = tasks(ci);
  const imageTasks = tasks(workflow);
  if (!appTasks.size || imageTasks.size !== appTasks.size || [...appTasks].some((version) => !imageTasks.has(version))) {
    throw new Error(`Task image workflow ${[...imageTasks]} must match app CI ${[...appTasks]}`);
  }
  return `Image tools match app CI: Rust ${rust}, Node ${node}, Task ${[...appTasks]}`;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  if (process.argv[2] === "--select") {
    const paths = execFileSync("git", ["diff", "--name-only", "--no-renames", "-z", "HEAD^1", "HEAD"], { encoding: "utf8" });
    console.log("build=" + needsDockerBuild(paths.split("\0")));
    process.exit(0);
  }
  if (process.argv[2] === "--builder-key") {
    console.log("key=" + builderKey(readFileSync("Dockerfile", "utf8")));
    process.exit(0);
  }
  const rustVersion = execFileSync("rustc", ["--version"], { encoding: "utf8" }).split(" ")[1];
  console.log(check(resolve(dirname(fileURLToPath(import.meta.url)), ".."), rustVersion));
}
