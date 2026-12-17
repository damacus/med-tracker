use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

fn run(cmd: &mut Command) -> String {
    let result = cmd.output().unwrap();
    let output = text(&result);
    assert!(result.status.success(), "{cmd:?}: {output}");
    output
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string() + &String::from_utf8_lossy(&output.stderr)
}

struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        Self(PathBuf::from(
            run(Command::new("mktemp").args(["-d", "-t", "medtracker-tests.XXXXXXXX"])).trim(),
        ))
    }
    fn mock(&self, name: &str, body: &str) {
        let path = self.0.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fn command(&self, name: &str) -> Command {
        let mut cmd = Command::new(name);
        cmd.env(
            "PATH",
            format!("{}:{}", self.0.display(), env::var("PATH").unwrap()),
        )
        .env("LOG", self.0.join("calls"));
        cmd
    }
    fn log(&self) -> String {
        fs::read_to_string(self.0.join("calls")).unwrap()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn contains(text: &str, expected: &[&str]) {
    for part in expected {
        assert!(text.contains(part), "missing {part} in {text}");
    }
}

#[test]
fn host_and_container_tools() {
    let ci = include_str!("../.github/workflows/ci.yml");
    let browser = ci
        .split_once("\n  loco_browser:\n")
        .unwrap()
        .1
        .split_once("NEXTEST_PROFILE: browser-ci")
        .unwrap()
        .0;
    contains(
        browser,
        &[
            "S3_BUCKET: scanner-fixture",
            "AWS_REGION: us-east-1",
            "AWS_ACCESS_KEY_ID: storage-smoke-access",
            "AWS_SECRET_ACCESS_KEY: storage-smoke-secret",
            r#"echo "S3_ENDPOINT=http://127.0.0.1:${STORAGE_PORT}" >> "$GITHUB_ENV""#,
        ],
    );
    let docker = include_str!("../Dockerfile");
    let pin = docker
        .split_once("cargo install --locked cargo-nextest --version ")
        .unwrap()
        .1
        .split_whitespace()
        .next()
        .unwrap();
    assert!(
        ci.lines()
            .filter(|s| s.contains("cargo-nextest@"))
            .all(|s| s.ends_with(pin))
    );
    assert!(ci.contains("cargo-nextest@") && ci.contains("task host:test:unit"));
    assert!(include_str!("../Taskfiles/host.yml").contains("cargo clippy"));
    let root = include_str!("../Taskfile.yml");
    assert!(!root.contains("eq (.CI") && !root.contains("compose_workflows"));
    assert!(!docker.contains("task_linux") && !docker.contains("COPY Taskfiles"));
    let local = include_str!("../compose.local.yaml");
    assert!(!local.contains("task --dir") && !local.contains("container.yml"));
    assert!(!Path::new("scripts/compose_workflows.py").exists());
    let seed = include_str!("../tests/persistence.rs");
    assert!(
        seed.contains(r#"Command::new(env!("CARGO_BIN_EXE_med-tracker"))"#)
            && !seed.contains("Command::new(\"task\")")
    );
}

#[test]
fn public_test_propagates_failure_and_always_cleans_up() {
    for fail in ["0", "1"] {
        let dir = Temp::new();
        dir.mock("curl", "exit 0");
        dir.mock(
            "docker",
            r#"
echo "$*" >> "$LOG"
case " $* " in
  *" info "*) echo arm64 ;;
  *" port "*) echo 127.0.0.1:19000 ;;
  *" psql "*) echo 1 ;;
  *" nextest "*" --test * "*) if [ "$FAIL" = 1 ]; then exit 42; fi ;;
esac"#,
        );
        let result = dir
            .command("task")
            .arg("test")
            .env("FAIL", fail)
            .env("TARGET", "")
            .env("FILTER", "")
            .output()
            .unwrap();
        assert_eq!(result.status.success(), fail == "0", "{}", text(&result));
        let log = dir.log();
        let mut tasks: Vec<_> = log
            .lines()
            .filter_map(|s| s.split_once("--no-deps tool ").map(|(_, cmd)| cmd))
            .collect();
        let cleanup = tasks.remove(
            tasks
                .iter()
                .position(|s| s.contains("api-fixtures -- cleanup"))
                .unwrap(),
        );
        let id = tasks[3]
            .split_whitespace()
            .find(|s| s.starts_with("MEDTRACKER_TEST_RUN_ID="))
            .unwrap();
        assert!(cleanup.contains(id));
        assert_eq!(tasks.len(), if fail == "1" { 4 } else { 6 }, "{tasks:?}");
        contains(tasks[0], &["nextest", "--lib"]);
        assert!(tasks[1].starts_with("node --test"));
        contains(tasks[2], &["cargo test", "--doc"]);
        contains(tasks[3], &["nextest", "--profile api", "--test *"]);
        if fail == "0" {
            contains(tasks[4], &["template_concurrency", "--ignored --exact"]);
            contains(
                tasks[5],
                &["nextest", "--test browser", "--run-ignored only"],
            );
        }
    }
}

#[test]
fn compose_runs_from_repository_root() {
    let dir = Temp::new();
    dir.mock(
        "docker",
        r#"case "$1" in info) echo arm64 ;; compose) pwd -P >> "$LOG" ;; esac"#,
    );
    for task in ["dev:build", "test:build", "prod:build"] {
        run(dir.command("task").arg(task));
    }
    assert_eq!(
        dir.log(),
        format!("{}\n", env::current_dir().unwrap().display()).repeat(3)
    );
}

#[test]
fn compose_guards() {
    let source = include_str!("../Taskfiles/compose.yml");
    let compose = source
        .split_once("  COMPOSE:")
        .unwrap()
        .1
        .split_once("  APP:")
        .unwrap()
        .0;
    assert!(!compose.contains("HTTP_PORT") && !compose.contains("ORIGIN"));
    contains(
        source,
        &[
            r#"test "{{.ENV}}" = prod || printf "http://127.0.0.1:"#,
            "MT_HTTP_PORT={{.HTTP_PORT",
            "MT_PUBLIC_ORIGIN={{.ORIGIN",
            "Reset requires CONFIRM={{.PROJECT}}",
            "docker volume rm {{.PROJECT}}_database {{.PROJECT}}_scanner-data {{.PROJECT}}_scanner-logs",
        ],
    );
    for pattern in [
        "node -e",
        "internal:",
        "down --volumes",
        "docker volume prune",
    ] {
        assert!(!source.contains(pattern), "{pattern}");
    }
    let prod = include_str!("../Taskfiles/prod.yml");
    assert!(!prod.contains("  seed:") && !prod.contains("  reset:"));
    let provision = source
        .split_once("  provision:")
        .unwrap()
        .1
        .split_once("  data-check:")
        .unwrap()
        .0;
    contains(
        provision,
        &[
            "set -eu",
            r#"if [ -z "$exists" ]; then"#,
            "createuser -U medtracker --login --inherit --no-superuser --no-createdb --no-createrole --member-of=med_tracker_app medtracker_runtime",
            "ALTER ROLE medtracker_runtime NOBYPASSRLS PASSWORD 'synthetic_local_runtime_password'",
            "rolcanlogin AND rolinherit AND NOT rolsuper AND NOT rolcreatedb AND NOT rolcreaterole AND NOT rolbypassrls",
            "pg_has_role('medtracker_runtime', 'med_tracker_app', 'MEMBER')",
            r#"test "$restricted" = t ||"#,
            "refusing to alter an existing role",
        ],
    );
}

fn dry(args: &[&str]) -> Command {
    let mut cmd = Command::new("task");
    cmd.args(["--dry", "--verbose"]).args(args);
    cmd
}

#[test]
fn focused_tests_preserve_arguments_and_service_selection() {
    let unit = run(&mut dry(&[
        "test:unit",
        "TARGET=med-tracker",
        "FILTER=public_origin",
    ]));
    contains(
        &unit,
        &["nextest", "--package", "med-tracker", "public_origin"],
    );
    assert!(
        !unit
            .lines()
            .any(|s| s.contains("up ") && (s.contains("postgres") || s.contains("rustfs")))
    );
    for task in ["test:integration", "test:browser"] {
        let output = run(&mut dry(&[task, "TARGET=requests", "FILTER=two words"]));
        contains(
            &output,
            &[
                "run --rm --no-deps tool",
                "cargo nextest",
                "--test requests",
                "'two words'",
                "up -d --wait postgres rustfs",
            ],
        );
        assert_eq!(output.contains("--profile api"), task == "test:integration");
        assert!(!output.contains("] task test:run"));
    }
    contains(
        &run(&mut dry(&[
            "test:integration",
            "TARGET=care_doses",
            "--",
            "--test",
            "care_medications",
        ])),
        &["nextest", "--test care_doses", "--test care_medications"],
    );
}

fn config(profile: &str, threads: bool, capture: &str, query: &str) -> String {
    let mut compose = Command::new("docker");
    compose
        .args([
            "compose",
            "--env-file",
            "/dev/null",
            "-p",
            &format!("tooling-{profile}"),
            "-f",
            "compose.yaml",
            "-f",
            "compose.local.yaml",
            "--profile",
            profile,
        ])
        .env("MT_PROJECT", format!("tooling-{profile}"))
        .env(
            "MT_TOOL_TARGET",
            if profile == "test" {
                "test"
            } else {
                "development"
            },
        )
        .env("MT_TARGET_CACHE", "checkout-target-linux-arm64")
        .env("MT_CARGO_REGISTRY_CACHE", "mt-cargo-registry-v1")
        .env("MT_CARGO_GIT_CACHE", "mt-cargo-git-v1")
        .env("MT_BROWSER_CACHE", "mt-browser-linux-arm64-ubuntu26-v1")
        .env_remove("NEXTEST_TEST_THREADS");
    if threads {
        compose.env("NEXTEST_TEST_THREADS", "3");
    }
    if !capture.is_empty() {
        compose
            .args(["--profile", "local-mail"])
            .env("MEDTRACKER_CAPTURE_MAIL", capture)
            .env("MEDTRACKER_SMTP_PORT", "31025")
            .env(
                "MEDTRACKER_INVITATION_MAIL_FROM",
                "Synthetic <invitation@example.test>",
            );
    }
    let mut child = compose
        .args(["config", "--format", "json"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let result = run(Command::new("jq")
        .args(["-er", "--arg", "capture", capture, query])
        .stdin(child.stdout.take().unwrap()));
    assert!(child.wait().unwrap().success());
    result
}

#[test]
fn caches_are_shared_and_databases_are_isolated() {
    let fields = r#"select(.services.tool.environment.NEXTEST_TEST_THREADS=="3") |
        [.volumes.target, .volumes["cargo-registry"], .volumes["cargo-git"], .volumes["browser-cache"]] as $cache |
        select(all($cache[]; .external == true)) | ($cache[].name), .volumes.database.name"#;
    let dev = config(
        "dev",
        true,
        "",
        &format!(
            r#"select(.services["dev-builder"].command | join(" ") | contains("cargo install") and (contains("task ") | not)) | {fields}"#
        ),
    );
    let test = config(
        "test",
        true,
        "",
        &format!(r#"select(all(.services.tool.volumes[]; .type!="bind")) | {fields}"#),
    );
    let names = |s: String| s.lines().map(str::to_owned).collect::<Vec<_>>();
    let (dev, test) = (names(dev), names(test));
    assert_eq!(&dev[..4], &test[..4]);
    assert_ne!(dev[4], test[4]);
    config(
        "test",
        false,
        "",
        ".services.tool.environment.NEXTEST_TEST_THREADS == null",
    );
    assert!(
        include_str!("../Dockerfile")
            .split_once("FROM scratch AS runtime")
            .unwrap()
            .1
            .contains("USER 65532:65532")
    );
}

#[test]
fn production_uses_both_storage_operators() {
    config(
        "prod",
        false,
        "",
        r#"all((.services.app,.services.scheduler); .environment |
        .ACTIVE_STORAGE_S3_ENDPOINT == "http://rustfs:9000" and .ACTIVE_STORAGE_S3_BUCKET == "medtracker-fixture" and
        .ACTIVE_STORAGE_S3_REGION == "us-east-1" and .ACTIVE_STORAGE_S3_ACCESS_KEY_ID == "storage-smoke-access" and
        .ACTIVE_STORAGE_S3_SECRET_ACCESS_KEY == "storage-smoke-secret" and .ACTIVE_STORAGE_S3_FORCE_PATH_STYLE == "true" and
        .S3_ENDPOINT == "http://rustfs:9000" and .S3_BUCKET == "scanner-fixture" and .AWS_REGION == "us-east-1" and
        .AWS_ACCESS_KEY_ID == "storage-smoke-access" and .AWS_SECRET_ACCESS_KEY == "storage-smoke-secret")"#,
    );
}

#[test]
fn local_mail_capture_is_opt_in() {
    for capture in ["false", "true"] {
        config(
            "dev",
            false,
            capture,
            r#".services as $s | $s["dev-app"].environment |
            .MEDTRACKER_CAPTURE_MAIL == $capture and .MEDTRACKER_SMTP_HOST == "mailpit" and .MEDTRACKER_SMTP_PORT == "31025" and
            .MEDTRACKER_INVITATION_MAIL_FROM == "Synthetic <invitation@example.test>" and
            $s.mailpit.environment.MP_SMTP_BIND_ADDR == "0.0.0.0:31025" and
            any($s.mailpit.ports[]; .target==31025 and .host_ip=="127.0.0.1")"#,
        );
        let log = run(dry(&["dev:up"])
            .env("PORTLESS", "0")
            .env("PORT", "15150")
            .env("MEDTRACKER_CAPTURE_MAIL", capture));
        let mail = log.find("--profile local-mail up -d --wait mailpit");
        assert_eq!(mail.is_some(), capture == "true");
        if let Some(offset) = mail {
            assert!(
                offset
                    < log
                        .find("up -d dev-frontend dev-builder dev-app dev-scheduler")
                        .unwrap()
            );
        }
    }
    assert!(
        run(dry(&["dev:down"])
            .env("PORTLESS", "0")
            .env("MEDTRACKER_CAPTURE_MAIL", "false"))
        .contains("--profile local-mail down")
    );
}

#[test]
fn mail_failure_preserves_status_and_cleans_only_its_own_project() {
    for (fail, code) in [("none", 0), ("up", 41), ("port", 2), ("test", 42)] {
        let dir = Temp::new();
        dir.mock(
            "docker",
            r#"
echo "$*" >> "$LOG"
case "$*" in
    *" up "*) if [ "$FAIL" = up ]; then exit 41; fi ;;
    *" 5432") echo 127.0.0.1:19001 ;;
    *" 9000") echo 127.0.0.1:19002 ;;
    *" 1025") if [ "$FAIL" = port ]; then echo :0; else echo 127.0.0.1:19003; fi ;;
    *" 8025") echo 127.0.0.1:19004 ;;
esac"#,
        );
        dir.mock("task", r#"
if [ "$1" = host:test:browser ]; then
    echo "$* $DATABASE_URL $MEDTRACKER_SMTP_PORT $MEDTRACKER_MAILPIT_URL $MEDTRACKER_OWNED_DATABASE" >> "$LOG"
    if [ "$FAIL" = test ]; then exit 42; fi
fi"#);
        let result = dir
            .command("fish")
            .args(["--no-config", "scripts/invitation_mail.fish"])
            .env("FAIL", fail)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(code), "{}", text(&result));
        let log = dir.log();
        let projects: std::collections::HashSet<_> = log
            .lines()
            .filter(|s| s.starts_with("compose "))
            .map(|s| {
                s.split_once(" -p ")
                    .unwrap()
                    .1
                    .split_whitespace()
                    .next()
                    .unwrap()
            })
            .collect();
        assert_eq!(projects.len(), 1);
        let id = projects
            .iter()
            .next()
            .unwrap()
            .strip_prefix("mtloco-mail-")
            .unwrap();
        assert_eq!(id.len(), 36);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
        assert!(log.lines().last().unwrap().ends_with("down --volumes"));
        let acceptance = log.lines().find(|s| s.starts_with("host:test:browser"));
        if fail == "up" || fail == "port" {
            assert!(acceptance.is_none());
        } else {
            contains(
                acceptance.unwrap(),
                &[
                    "TARGET=invitation_mail",
                    "postgres://medtracker:medtracker_password@127.0.0.1:19001/medtracker_loco 19003 http://127.0.0.1:19004 1",
                ],
            );
        }
    }
}

mod whitespace {
    use super::*;

    fn fixture() -> Temp {
        let dir = Temp::new();
        fs::create_dir(dir.0.join("temporary")).unwrap();
        dir.git(&["init", "-b", "feature"]);
        dir.git(&["config", "user.name", "Whitespace Test"]);
        dir.git(&["config", "user.email", "whitespace@example.invalid"]);
        dir.write("tracked.txt", "clean\n");
        dir.write(".gitignore", "ignored*\n");
        dir.commit();
        dir
    }

    impl Temp {
        fn isolated(&self, program: &str) -> Command {
            let mut cmd = self.command(program);
            for key in [
                "GIT_INDEX_FILE",
                "GIT_DIR",
                "GIT_WORK_TREE",
                "GIT_COMMON_DIR",
                "GIT_OBJECT_DIRECTORY",
                "GIT_ALTERNATE_OBJECT_DIRECTORIES",
            ] {
                cmd.env_remove(key);
            }
            cmd.current_dir(&self.0)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("TMPDIR", self.0.join("temporary"));
            cmd
        }
        fn write(&self, name: &str, body: &str) {
            fs::write(self.0.join(name), body).unwrap();
        }
        fn git(&self, args: &[&str]) -> String {
            run(self
                .isolated("git")
                .env("PATH", env::var_os("PATH").unwrap())
                .args(args))
        }
        fn commit(&self) {
            self.git(&["add", "."]);
            self.git(&[
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-m",
                "fixture",
            ]);
        }
        fn check(&self, base: &[&str], code: i32) -> String {
            let index = || fs::read(self.0.join(".git/index")).unwrap();
            let objects = || self.git(&["count-objects", "-v"]);
            let original = (index(), objects());
            let result = self
                .isolated("fish")
                .arg("--no-config")
                .arg(
                    env::current_dir()
                        .unwrap()
                        .join("scripts/check_whitespace.fish"),
                )
                .args(base)
                .env("REAL_PATH", env::var_os("PATH").unwrap())
                .output()
                .unwrap();
            assert_eq!(original, (index(), objects()));
            assert!(
                fs::read_dir(self.0.join("temporary"))
                    .unwrap()
                    .next()
                    .is_none()
            );
            let output = text(&result);
            if code < 0 {
                assert!(!result.status.success(), "{output}");
            } else {
                assert_eq!(result.status.code(), Some(code), "{output}");
            }
            output
        }
    }

    #[test]
    fn rejects_staged_unstaged_and_new_whitespace() {
        for state in ["staged", "unstaged", "new", "staged-fixed"] {
            let dir = fixture();
            let name = if state == "new" {
                "new file.txt"
            } else {
                "tracked.txt"
            };
            dir.write(name, "bad \n\n");
            if state.starts_with("staged") {
                dir.git(&["add", name]);
            }
            if state == "staged-fixed" {
                dir.write(name, "fixed\n");
            }
            let output = dir.check(&[], -1);
            assert!(
                output.contains("trailing whitespace") || output.contains("new blank line at EOF")
            );
            assert!(output.contains(name));
        }
    }

    #[test]
    fn respects_attributes_and_ignored_files() {
        let dir = fixture();
        dir.write("new file.txt", "clean\n");
        dir.write("ignored.txt", "ignored \n\n");
        dir.write("staged.txt", "clean\n");
        dir.git(&["add", "staged.txt"]);
        fs::remove_file(dir.0.join("tracked.txt")).unwrap();
        dir.write(".gitattributes", "preserved.txt -whitespace\n");
        dir.write("preserved.txt", "preserved \n\n");
        dir.check(&[], 0);
    }

    #[test]
    fn preserves_split_indexes() {
        let dir = fixture();
        dir.git(&["config", "core.splitIndex", "true"]);
        dir.git(&["update-index", "--split-index"]);
        let indexes = || {
            fs::read_dir(dir.0.join(".git"))
                .unwrap()
                .map(Result::unwrap)
                .filter(|file| {
                    file.file_name()
                        .to_string_lossy()
                        .starts_with("sharedindex.")
                })
                .map(|file| (file.file_name(), fs::read(file.path()).unwrap()))
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        let before = indexes();
        dir.write("new file.txt", "clean\n");
        dir.check(&[], 0);
        assert_eq!(before, indexes());
    }

    #[test]
    fn compares_to_explicit_merge_base_and_rejects_missing_base() {
        let dir = fixture();
        dir.git(&["branch", "parent-feature"]);
        dir.write("branch.txt", "branch \n");
        dir.commit();
        dir.git(&["checkout", "parent-feature"]);
        dir.write("parent.txt", "parent\n");
        dir.commit();
        dir.git(&["checkout", "feature"]);
        dir.check(&[], 0);
        assert!(dir.check(&["parent-feature"], -1).contains("branch.txt"));
        assert!(dir.check(&["missing-base"], -1).contains("missing-base"));
    }

    #[test]
    fn failed_add_leaves_staging_unchanged() {
        let dir = fixture();
        dir.git(&["config", "filter.reject.clean", "false"]);
        dir.git(&["config", "filter.reject.required", "true"]);
        dir.write(".gitattributes", "rejected.txt filter=reject\n");
        dir.write("rejected.txt", "clean\n");
        contains(&dir.check(&[], -1), &["filter", "failed"]);
    }

    #[test]
    fn interrupted_check_leaves_staging_unchanged() {
        let dir = fixture();
        dir.mock(
            "git",
            r#"case " $* " in *" add "*) kill -TERM "$PPID"; exit 0 ;; esac
PATH="$REAL_PATH" exec git "$@""#,
        );
        dir.check(&[], 143);
    }
}
