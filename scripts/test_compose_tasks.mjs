import assert from "node:assert/strict";
import { readFileSync, existsSync, mkdtempSync, writeFileSync, chmodSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";
import test from "node:test";
const read = path => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
test("browser CI configures dm+d storage on the provisioned RustFS port", () => {
  const browser = read(".github/workflows/ci.yml").split("\n  loco_browser:\n")[1].split("NEXTEST_PROFILE: browser-ci")[0];
  for (const variable of ["S3_BUCKET: scanner-fixture", "AWS_REGION: us-east-1", "AWS_ACCESS_KEY_ID: storage-smoke-access", "AWS_SECRET_ACCESS_KEY: storage-smoke-secret"]) {
    assert.ok(browser.includes(variable), variable);
  }
  assert.ok(browser.includes('echo "S3_ENDPOINT=http://127.0.0.1:${STORAGE_PORT}" >> "$GITHUB_ENV"'));
});
test("Docker and host tests use the same pinned nextest release", () => {
  const release = read("mise.toml").match(/"cargo:cargo-nextest" = "([0-9.]+)"/)?.[1];
  assert.ok(release, "mise must pin nextest");
  assert.match(read("Dockerfile"), new RegExp(`cargo install --locked cargo-nextest --version ${release.replaceAll(".", "\\.")}\\s`));
});
test("public test runs every lane and propagates integration failures", () => {
  const directory = mkdtempSync(join(tmpdir(), "medtracker-test-lanes-"));
  const executable = join(directory, "docker");
  writeFileSync(executable, `#!/usr/bin/env node
const fs = require("node:fs");
const args = process.argv.slice(2);
fs.appendFileSync(process.env.COMPOSE_CALL_LOG, JSON.stringify(args)+"\\n");
if (args[0] === "info") console.log("arm64");
if (args.includes("port")) console.log("127.0.0.1:19000");
if (args.includes("psql")) console.log("1");
if (process.env.FAIL_INTEGRATION === "1" && args.includes("nextest") && args.includes("*")) process.exit(42);
`);
  chmodSync(executable, 0o755);
  const curl = join(directory, "curl");
  writeFileSync(curl, "#!/usr/bin/env node\nprocess.exit(0);\n");
  chmodSync(curl, 0o755);
  try {
    for (const fail of [false, true]) {
      const log = join(directory, `calls-${fail}.jsonl`);
      const result = spawnSync("task", ["test"], {encoding:"utf8", env:{...process.env, TARGET:"", FILTER:"", PATH:`${directory}:${process.env.PATH}`, COMPOSE_CALL_LOG:log, FAIL_INTEGRATION:fail ? "1" : "0"}});
      const calls = readFileSync(log, "utf8").trim().split("\n").map(JSON.parse);
      const allCommands = calls.filter(args => args.includes("--no-deps")).map(args => args.slice(args.indexOf("--no-deps")+2).join(" "));
      const cleanup = allCommands.filter(command => command.includes("api-fixtures -- cleanup"));
      assert.equal(cleanup.length, 1, "run cleanup after successful or failed integration");
      const integration = allCommands.find(command => command.includes("nextest") && command.includes("--profile api"));
      assert.equal(cleanup[0].match(/MEDTRACKER_TEST_RUN_ID=([^ ]+)/)?.[1], integration.match(/MEDTRACKER_TEST_RUN_ID=([^ ]+)/)?.[1]);
      const commands = allCommands.filter(command => !command.includes("api-fixtures -- cleanup"));
      if (fail) {
        assert.notEqual(result.status, 0, "integration failure must fail task test");
        assert.equal(commands.some(command => command.includes("--test browser")), false);
      } else {
        assert.equal(result.status, 0, result.stderr);
        assert.equal(commands.length, 6, JSON.stringify(commands));
        assert.match(commands[0], /nextest.*--lib/);
        assert.match(commands[1], /^node --test/);
        assert.match(commands[2], /cargo test.*--doc/);
        assert.match(commands[3], /nextest.*--test \*/);
        assert.match(commands[4], /template_concurrency.*--ignored --exact/);
        assert.match(commands[5], /nextest.*--test browser.*--run-ignored only/);
      }
    }
  } finally { rmSync(directory, {recursive:true, force:true}); }
});
test("public Compose tasks run from the repository root", () => {
  const directory = mkdtempSync(join(tmpdir(), "medtracker-task-cwd-"));
  const executable = join(directory, "docker");
  const log = join(directory, "calls.jsonl");
  writeFileSync(executable, '#!/usr/bin/env node\nconst fs = require("node:fs"); fs.appendFileSync(process.env.COMPOSE_CALL_LOG, JSON.stringify({cwd:process.cwd(),args:process.argv.slice(2)})+"\\n"); if(process.argv[2]==="info")console.log("arm64");\n');
  chmodSync(executable, 0o755);
  try {
    for (const environment of ["dev", "test", "prod"]) {
      const result = spawnSync("task", [`${environment}:build`], {encoding:"utf8", env:{...process.env, PATH:`${directory}:${process.env.PATH}`, COMPOSE_CALL_LOG:log}});
      assert.equal(result.status, 0, result.stderr);
    }
    const calls = readFileSync(log, "utf8").trim().split("\n").map(JSON.parse);
    assert.equal(calls.filter(call => call.args[0] === "compose").length, 3);
    for (const call of calls.filter(call => call.args[0] === "compose")) assert.equal(call.cwd, resolve(fileURLToPath(new URL("..", import.meta.url))), JSON.stringify(call));
  } finally {
    rmSync(directory, {recursive:true, force:true});
  }
});
test("containers use native tools without a Task installation or wrapper", () => {
  assert.doesNotMatch(read("Dockerfile"), /task_linux|COPY Taskfiles/);
  assert.doesNotMatch(read("compose.local.yaml"), /task --dir|container.yml/);
  assert.equal(existsSync(new URL("compose_workflows.py", import.meta.url)), false);
});
test("host checks have an explicit independent entrypoint", () => {
  assert.match(read("Taskfiles/host.yml"), /cargo clippy/);
  assert.doesNotMatch(read("Taskfile.yml"), /eq \(.CI|compose_workflows/);
  assert.match(read(".github/workflows/ci.yml"), /task host:test:unit/);
});
test("seed acceptance invokes the actual guarded executable", () => {
  const source = read("tests/persistence.rs");
  assert.doesNotMatch(source, /Command::new\("task"\)/);
  assert.match(source, /Command::new\(env!\("CARGO_BIN_EXE_med-tracker"\)\)/);
});
test("focused Docker tests retain target/filter and unit needs no services", () => {
  const result = spawnSync("task", ["--dry", "--verbose", "test:unit", "TARGET=med-tracker", "FILTER=public_origin"], {encoding:"utf8"});
  assert.equal(result.status, 0, result.stderr);
  const output = result.stdout + result.stderr;
  assert.match(output, /nextest.*--package.*med-tracker.*public_origin/s);
  assert.doesNotMatch(output, /up.*postgres|up.*rustfs/);
});
test("up origin variables cannot recurse through the old port lookup", () => {
  const source = read("Taskfiles/compose.yml");
  const compose = source.slice(source.indexOf("  COMPOSE:"), source.indexOf("  APP:"));
  assert.doesNotMatch(compose, /HTTP_PORT|ORIGIN/);
  assert.match(source, /test "{{.ENV}}" = prod \|\| printf "http:\/\/127.0.0.1:/);
  assert.match(source, /MT_HTTP_PORT={{.HTTP_PORT.*MT_PUBLIC_ORIGIN={{.ORIGIN/);
  assert.doesNotMatch(source, /node -e|task .*internal:/);
});
test("native integration and browser commands preserve focused arguments", () => {
  for (const kind of ["integration", "browser"]) {
    const result = spawnSync("task", ["--dry", "--verbose", `test:${kind}`, "TARGET=requests", "FILTER=two words"], {encoding:"utf8"});
    assert.equal(result.status, 0, result.stderr);
    const output = result.stdout + result.stderr;
    assert.match(output, /run --rm --no-deps tool (?:env MEDTRACKER_TEST_RUN_ID=[\da-f-]+ )?cargo nextest.*--test requests.*'two words'/i);
    if (kind === "integration") assert.match(output, /nextest run.*--profile api/);
    else assert.doesNotMatch(output, /--profile api/);
    assert.match(output, /up -d --wait postgres rustfs/);
    assert.doesNotMatch(output, /\] task test:run/);
  }
  const combined = spawnSync("task", ["--dry", "--verbose", "test:integration", "TARGET=care_doses", "--", "--test", "care_medications"], {encoding:"utf8"});
  assert.equal(combined.status, 0, combined.stderr);
  assert.match(combined.stdout + combined.stderr, /nextest.*--test care_doses.*--test care_medications/);
});
test("resolved Compose retains cache sharing, isolated data and native builder", () => {
  const configs = [["dev", "3"], ["test", "3"], ["test", undefined]].map(([environment, threads]) => {
    const result = spawnSync("docker", ["compose", "--env-file", "/dev/null", "-p", `tooling-${environment}`, "-f", "compose.yaml", "-f", "compose.local.yaml", "--profile", environment, "config", "--format", "json"], {
      encoding:"utf8", env:{...process.env, NEXTEST_TEST_THREADS:threads, MT_PROJECT:`tooling-${environment}`, MT_TOOL_TARGET:environment === "dev" ? "development" : "test", MT_TARGET_CACHE:"checkout-target-linux-arm64", MT_CARGO_REGISTRY_CACHE:"mt-cargo-registry-v1", MT_CARGO_GIT_CACHE:"mt-cargo-git-v1", MT_BROWSER_CACHE:"mt-browser-linux-arm64-ubuntu26-v1"}
    });
    assert.equal(result.status, 0, result.stderr);
    return JSON.parse(result.stdout);
  });
  for (const cache of ["target", "cargo-registry", "cargo-git", "browser-cache"]) {
    assert.equal(configs[0].volumes[cache].external, true);
    assert.equal(configs[0].volumes[cache].name, configs[1].volumes[cache].name);
  }
  assert.notEqual(configs[0].volumes.database.name, configs[1].volumes.database.name);
  for (const config of configs.slice(0, 2)) assert.equal(config.services.tool.environment.NEXTEST_TEST_THREADS, "3");
  assert.equal(configs[2].services.tool.environment.NEXTEST_TEST_THREADS ?? null, null);
  assert.match(configs[0].services["dev-builder"].command.join(" "), /cargo install/);
  assert.doesNotMatch(configs[0].services["dev-builder"].command.join(" "), /task /);
  assert.equal(configs[1].services.tool.volumes.some(volume => volume.type === "bind"), false);
  assert.match(read("Dockerfile"), /FROM scratch AS runtime[\s\S]*USER 65532:65532/);
});
test("reset guards remove only named data volumes", () => {
  const source = read("Taskfiles/compose.yml");
  assert.match(source, /Reset requires CONFIRM={{.PROJECT}}/);
  assert.match(source, /docker volume rm {{.PROJECT}}_database {{.PROJECT}}_scanner-data {{.PROJECT}}_scanner-logs/);
  assert.doesNotMatch(source, /down --volumes|docker volume prune/);
  assert.doesNotMatch(read("Taskfiles/prod.yml"), /  seed:|  reset:/);
});
test("approved provisioning retains restricted role and existing-role refusal", () => {
  const source = read("Taskfiles/compose.yml");
  const provision = source.slice(source.indexOf("  provision:"), source.indexOf("  data-check:"));
  assert.match(provision, /set -eu/);
  assert.match(provision, /if \[ -z "\$exists" \]; then[\s\S]*createuser -U medtracker --login --inherit --no-superuser --no-createdb --no-createrole --member-of=med_tracker_app medtracker_runtime/);
  assert.match(provision, /ALTER ROLE medtracker_runtime NOBYPASSRLS PASSWORD 'synthetic_local_runtime_password'/);
  assert.match(provision, /rolcanlogin AND rolinherit AND NOT rolsuper AND NOT rolcreatedb AND NOT rolcreaterole AND NOT rolbypassrls/);
  assert.match(provision, /pg_has_role\('medtracker_runtime', 'med_tracker_app', 'MEMBER'\)/);
  assert.match(provision, /test "\$restricted" = t \|\|.*refusing to alter an existing role/);
});
test("production app and scheduler receive both synthetic storage operators", () => {
  const result = spawnSync("docker", ["compose", "--env-file", "/dev/null", "-p", "tooling-prod", "-f", "compose.yaml", "-f", "compose.local.yaml", "--profile", "prod", "config", "--format", "json"], {
    encoding: "utf8", env: {...process.env, MT_PROJECT:"tooling-prod", MT_TOOL_TARGET:"development", MT_TARGET_CACHE:"test-target", MT_CARGO_REGISTRY_CACHE:"test-registry", MT_CARGO_GIT_CACHE:"test-git", MT_BROWSER_CACHE:"test-browser"}
  });
  assert.equal(result.status, 0, result.stderr);
  const config = JSON.parse(result.stdout);
  for (const service of ["app", "scheduler"]) {
    const env = config.services[service].environment;
    assert.equal(env.ACTIVE_STORAGE_S3_ENDPOINT, "http://rustfs:9000");
    assert.equal(env.ACTIVE_STORAGE_S3_BUCKET, "medtracker-fixture");
    assert.equal(env.ACTIVE_STORAGE_S3_REGION, "us-east-1");
    assert.equal(env.ACTIVE_STORAGE_S3_ACCESS_KEY_ID, "storage-smoke-access");
    assert.equal(env.ACTIVE_STORAGE_S3_SECRET_ACCESS_KEY, "storage-smoke-secret");
    assert.equal(env.ACTIVE_STORAGE_S3_FORCE_PATH_STYLE, "true");
    assert.equal(env.S3_ENDPOINT, "http://rustfs:9000");
    assert.equal(env.S3_BUCKET, "scanner-fixture");
    assert.equal(env.AWS_REGION, "us-east-1");
    assert.equal(env.AWS_ACCESS_KEY_ID, "storage-smoke-access");
    assert.equal(env.AWS_SECRET_ACCESS_KEY, "storage-smoke-secret");
  }
});

test("one dev build supplies all host test jobs", () => {
  const workflow = read(".github/workflows/ci.yml");
  const job = name => workflow.split("  " + name + ":\n")[1]?.split(/\n  \w+:/)[0];
  const build = job("host_build");
  assert.ok(build, "missing host build");
  assert.match(build, /task host:build:tests/);
  assert.ok(build.includes("test -x target/playwright-driver/*/node"));
  assert.match(build, /actions\/upload-artifact@/);
  assert.match(job("ci_success"), /- host_build/);
  for (const name of ["loco_unit", "loco_integration", "loco_browser"]) {
    const consumer = job(name);
    assert.match(consumer, /needs: \[changes, host_build\]/);
    assert.match(consumer, /[&*]restore_host_tests/);
    assert.doesNotMatch(consumer, /rust-cache|cargo (build|test|run)/);
  }
});

test("prebuilt tasks run every host suite without asking Cargo to build", () => {
  const dryRun = (...args) => {
    const result = spawnSync("task", ["--dry", "--verbose", ...args], {encoding: "utf8"});
    assert.equal(result.status, 0, result.stderr);
    return result.stdout + result.stderr;
  };
  const build = dryRun("host:build:tests");
  assert.match(build, /nextest list .*--cargo-profile dev --lib --test "\*" .*binaries-only/);
  assert.match(build, /--profile dev --example api-fixtures/);
  assert.match(build, /--profile dev --doc/);
  const tests = dryRun("host:test:unit:prebuilt", "host:test:integration:prebuilt",
    "host:test:canary", "host:test:browser:prebuilt", "PREBUILT=1");
  assert.doesNotMatch(tests, /cargo (build|test|run)\b/);
  assert.equal(tests.match(/nextest run --cargo-metadata target\/cargo.json --binaries-metadata target\/binaries.json/g)?.length, 5);
  assert.match(tests, /kind\(lib\).*--no-tests=fail/);
  assert.match(tests, /--profile api .*kind\(test\)/);
  assert.match(tests, /competing_processes_prepare_once.*--run-ignored only/);
  assert.match(tests, /--run-ignored only .*canary::acceptance/);
  assert.match(tests, /binary\(=browser\).*--run-ignored only/);
  assert.match(tests, /target\/debug\/examples\/api-fixtures cleanup/);
  assert.match(read(".config/nextest.toml"), /MEDTRACKER_PREBUILT.*exec target\/debug\/examples\/api-fixtures prepare/);
});

test("each host job transfers only its executables", () => {
  const binaries = Object.fromEntries([
    ["med-tracker", "lib"], ["migration", "lib"], ["med-tracker::browser", "test"], ["med-tracker::care_api", "test"],
  ].map(([id, kind]) => [id, {kind, "binary-path": process.cwd() + "/target/debug/deps/" + id}]));
  const files = job => {
    const result = spawnSync("jq", ["-r", "--arg", "job", job, "-f", "scripts/host_test_files.jq"], {
      encoding: "utf8", input: JSON.stringify({"rust-binaries": binaries}),
    });
    assert.equal(result.status, 0, result.stderr);
    return result.stdout.trim().split("\n").sort();
  };
  const app = "target/debug/med-tracker";
  const lib = "target/debug/deps/med-tracker";
  const browser = "target/debug/deps/med-tracker::browser";
  assert.deepEqual(files("loco_unit"), [lib, "target/debug/deps/migration"].sort());
  assert.deepEqual(files("loco_browser"), [lib, browser, app, "target/playwright-driver"].sort());
  assert.deepEqual(files("loco_integration"), [app, browser, "target/debug/deps/med-tracker::care_api", "target/debug/examples/api-fixtures"].sort());
});

test("integration partitions cover the suite and run the concurrency check once", () => {
  const workflow = read(".github/workflows/ci.yml");
  assert.ok(workflow.includes("partition: [1, 2]"));
  assert.ok(workflow.includes("PARTITION=${{ matrix.partition }}"));
  for (const partition of [1, 2]) {
    const result = spawnSync("task", ["--dry", "--verbose", "host:test:integration:prebuilt", "PARTITION=" + partition], {encoding: "utf8"});
    assert.equal(result.status, 0, result.stderr);
    const commands = result.stdout + result.stderr;
    assert.ok(commands.includes("--partition hash:" + partition + "/2"));
    assert.equal(commands.includes("competing_processes_prepare_once"), partition === 1);
    assert.ok(commands.includes("api-fixtures cleanup"));
  }
});

test("both browser partitions verify the demo gate and retain separate screenshots", () => {
  const browser = read(".github/workflows/ci.yml").split("\n  loco_browser:\n")[1].split("  client_tools:")[0];
  assert.ok(browser.includes("partition: [1, 2]"));
  assert.ok(browser.includes("task host:test:canary PREBUILT=1"));
  assert.ok(browser.includes("task host:test:browser:prebuilt PARTITION=${{ matrix.partition }}"));
  assert.ok(browser.includes("browser-journey-screenshots-${{ matrix.partition }}"));
  for (const partition of [1, 2]) {
    const result = spawnSync("task", ["--dry", "--verbose", "host:test:browser:prebuilt", "PARTITION=" + partition], {encoding: "utf8"});
    assert.equal(result.status, 0, result.stderr);
    assert.ok((result.stdout + result.stderr).includes("--partition hash:" + partition + "/2"));
  }
});
