use std::{
    env, fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
    thread::sleep,
    time::Duration,
};

const EXPIRED: &str = r#".attributes["event.name"] == "medtracker.support_access.expired" and .attributes["medtracker.outcome"] == "success""#;
const SCHEDULER_ERROR: &str =
    r#".severity_text == "ERROR" and .scope.name == "loco_rs::scheduler""#;
const SHELL_ERROR: &str = r#".severity_text == "ERROR" and .scope.name == "loco_rs::scheduler" and ((.attributes["medtracker.telemetry.dropped_keys"] // []) | index("error") != null)"#;
const POSTGRES: &str =
    "postgres:18-alpine@sha256:898c60cb390d1085bc97bdd6a1ae968757421df394b071848b52b1c09c89d6a5";

#[test]
fn production_boot_and_restricted_upgrade() {
    exercise_runtime(
        &image(),
        env::var("LOCO_PREVIOUS_IMAGE")
            .ok()
            .filter(|value| !value.is_empty())
            .as_deref(),
    );
}

#[test]
fn commands_load_shared_libraries() {
    let image = image();
    for command in ["", "start", "db", "scheduler"] {
        let mut args = vec![
            "run",
            "--rm",
            "--pull=never",
            "--network=none",
            "--read-only",
            "--cap-drop=ALL",
            "--security-opt=no-new-privileges=true",
            &image,
        ];
        if !command.is_empty() {
            args.push(command);
        }
        args.push("--help");
        assert!(docker(&args).contains("Usage:"));
    }
}

#[test]
fn unprivileged_runtime_configuration() {
    let config = docker(&["image", "inspect", "--format", "{{json .Config}}", &image()]);
    assert!(
        matches_json(
            &config,
            r#".User == "65532:65532" and .WorkingDir == "/app" and .Entrypoint == ["/app/med-tracker"] and .Cmd == ["start","--environment","production"]"#
        ),
        "unexpected runtime settings"
    );
}

#[test]
fn scheduler_records_require_one_complete_event() {
    let logs = "non-json\n{\"attributes\":{\"event.name\":\"medtracker.support_access.expired\"}}\n{\"attributes\":{\"medtracker.outcome\":\"success\"}}\n";
    assert!(!matches_json(logs, EXPIRED));
    assert!(matches_json(
        r#"{"attributes":{"event.name":"medtracker.support_access.expired","medtracker.outcome":"success"}}"#,
        EXPIRED
    ));
    let shell = r#"{"severity_text":"ERROR","scope":{"name":"loco_rs::scheduler"},"attributes":{"medtracker.telemetry.dropped_keys":["error"]}}"#;
    assert!(matches_json(shell, SCHEDULER_ERROR));
    assert!(matches_json(shell, SHELL_ERROR));
    assert!(!matches_json(
        r#"{"severity_text":"ERROR","scope":{"name":"loco_rs::scheduler"}}"#,
        SHELL_ERROR
    ));
}

#[test]
fn versioned_assets_require_nonempty_versions() {
    assert!(versioned(
        r#"<script src="/static/js/passkeys.js?v=123"></script>"#,
        "passkeys"
    ));
    assert!(!versioned(
        r#"<script src="/static/js/passkeys.js?v="></script>"#,
        "passkeys"
    ));
}

fn image() -> String {
    env::var("LOCO_IMAGE")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "medtracker-loco:local".into())
}

fn matches_json(input: &str, predicate: &str) -> bool {
    let mut jq = Command::new("jq")
        .args([
            "-Rn",
            &format!("any(inputs | fromjson? | objects; {predicate})"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let written = jq.stdin.take().unwrap().write_all(input.as_bytes());
    let output = jq.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "jq could not check scheduler output or image configuration"
    );
    match output.stdout.as_slice() {
        b"true\n" => true,
        b"false\n" => {
            written.unwrap();
            false
        }
        _ => panic!("unexpected jq output"),
    }
}

fn invoke(args: &[&str]) -> Output {
    Command::new("timeout")
        .args(["180", "docker"])
        .args(args)
        .output()
        .expect("run Docker with timeout")
}

fn combined(output: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn docker(args: &[&str]) -> String {
    let output = invoke(args);
    assert!(
        output.status.success(),
        "docker {} failed: {}",
        args[0],
        combined(&output)
    );
    if args[0] == "logs" {
        combined(&output)
    } else {
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }
}

fn rejected(args: &[&str], reason: &str) {
    let output = invoke(args);
    let text = combined(&output);
    assert!(
        !output.status.success() && text.to_lowercase().contains(reason),
        "expected rejection with {reason}: {text}"
    );
}

struct Sandbox {
    network: String,
    directory: PathBuf,
    containers: Vec<String>,
}

impl Sandbox {
    fn new() -> Self {
        let id = Command::new("uuidgen").output().unwrap();
        assert!(id.status.success());
        let network = format!(
            "image-{}",
            String::from_utf8(id.stdout).unwrap().trim().to_lowercase()
        );
        let directory = env::temp_dir().join(&network);
        let subnet = env::var("LOCO_IMAGE_SUBNET").unwrap_or_default();
        let mut args = vec!["network", "create"];
        if !subnet.is_empty() {
            args.extend(["--subnet", &subnet]);
        }
        args.push(&network);
        docker(&args);
        if let Err(error) = fs::create_dir(&directory) {
            docker(&["network", "rm", &network]);
            panic!("{error}");
        }
        Self {
            network,
            directory,
            containers: vec![],
        }
    }

    fn start(&mut self, suffix: &str, args: &[&str]) -> String {
        let name = format!("{}-{suffix}", self.network);
        let mut command = vec!["run", "--detach", "--name", &name];
        command.extend_from_slice(args);
        docker(&command);
        self.containers.push(name.clone());
        name
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let mut failures = Vec::new();
        for name in self.containers.iter().rev() {
            let output = invoke(&["rm", "--force", "--volumes", name]);
            if !output.status.success() {
                failures.push(combined(&output));
            }
        }
        let output = invoke(&["network", "rm", &self.network]);
        if !output.status.success() {
            failures.push(combined(&output));
        }
        if let Err(error) = fs::remove_dir_all(&self.directory) {
            failures.push(error.to_string());
        }
        if !failures.is_empty() {
            eprintln!("cleanup failed: {failures:?}");
            assert!(std::thread::panicking(), "cleanup failed");
        }
    }
}

fn login(database: &str, role: &str, user: &str) {
    docker(&[
        "exec",
        database,
        "createuser",
        "-U",
        "postgres",
        "--login",
        "--inherit",
        "--no-superuser",
        "--no-createdb",
        "--no-createrole",
        &format!("--member-of={role}"),
        user,
    ]);
}

fn ledger(database: &str) -> Vec<String> {
    docker(&[
        "exec",
        database,
        "pg_dump",
        "-U",
        "postgres",
        "-d",
        "medtracker_image",
        "--data-only",
        "--inserts",
        "--table=public.seaql_migrations",
    ])
    .lines()
    .filter(|line| line.starts_with("INSERT INTO"))
    .map(str::to_owned)
    .collect()
}

fn database_env(user: &str, db: &str) -> String {
    format!("DATABASE_URL=postgres://{user}@{db}/medtracker_image")
}

fn migrate(common: &[&str], database: &str, image: &str, previous: Option<&str>) {
    let migration = |name, user: &str| {
        let conn = database_env(user, database);
        let mut args = vec!["run", "--rm"];
        args.extend_from_slice(common);
        args.extend([
            "--env",
            &conn,
            name,
            "db",
            "migrate",
            "--environment",
            "production",
        ]);
        if user == "image_runtime" {
            rejected(&args, "permission denied");
        } else {
            docker(&args);
        }
    };
    migration(previous.unwrap_or(image), "postgres");
    if previous.is_some() {
        let before = ledger(database);
        assert!(
            !before.is_empty(),
            "previous release must install a migration ledger"
        );
        login(database, "med_tracker_owner", "image_update");
        migration(image, "image_update");
        let after = ledger(database);
        assert!(
            before.iter().all(|row| after.contains(row)),
            "upgrade lost a migration entry"
        );
        migration(image, "image_update");
        assert_eq!(
            ledger(database),
            after,
            "repeating the upgrade changed the ledger"
        );
    }
    login(database, "med_tracker_app", "image_runtime");
    if previous.is_some() {
        migration(image, "image_runtime");
    }
}

fn scheduler(fixture: &mut Sandbox, runtime: &[&str], image: &str, shell: bool) {
    let config = fixture.directory.join("scheduler.yaml");
    let job = if shell {
        "explicit_shell:\n    run: echo synthetic\n    shell: true"
    } else {
        "expiry:\n    run: support-access-expire"
    };
    fs::write(
        &config,
        format!("jobs:\n  {job}\n    schedule: \"0 0 0 1 1 *\"\n    run_on_start: true\n"),
    )
    .unwrap();
    let mount = format!(
        "type=bind,src={},dst=/tmp/scheduler.yaml,readonly",
        config.display()
    );
    let mut args = runtime.to_vec();
    args.extend([
        "--mount",
        &mount,
        image,
        "scheduler",
        "--environment",
        "production",
        "--config",
        "/tmp/scheduler.yaml",
    ]);
    let name = fixture.start(if shell { "explicit-shell" } else { "scheduler" }, &args);
    if shell {
        rejected(
            &[
                "run",
                "--rm",
                "--pull=never",
                "--network=none",
                "--entrypoint",
                "/bin/sh",
                image,
                "-c",
                "exit 0",
            ],
            "no such file or directory",
        );
    }
    for _ in 0..30 {
        let logs = docker(&["logs", &name]);
        if !shell {
            assert!(!matches_json(&logs, SCHEDULER_ERROR), "{logs}");
        }
        if matches_json(&logs, if shell { SHELL_ERROR } else { EXPIRED }) {
            docker(&["kill", "--signal=SIGINT", &name]);
            assert_eq!(docker(&["wait", &name]), "0");
            return;
        }
        sleep(Duration::from_secs(1));
    }
    panic!(
        "missing scheduler event (shell={shell}): {}",
        docker(&["logs", &name])
    );
}

fn versioned(html: &str, asset: &str) -> bool {
    html.match_indices(&format!("/static/js/{asset}.js?v="))
        .any(|(pos, path)| {
            html[pos + path.len()..]
                .chars()
                .next()
                .is_some_and(|c| c != '"' && !c.is_whitespace())
        })
}

fn request(url: &str, timeout: &str) -> Option<(String, String)> {
    let output = Command::new("curl")
        .args([
            "--silent",
            "--include",
            "--noproxy",
            "*",
            "--max-time",
            timeout,
            url,
        ])
        .output()
        .unwrap();
    if !output.status.success() {
        return None;
    }
    let result = String::from_utf8(output.stdout).ok()?;
    let (headers, body) = result.split_once("\r\n\r\n")?;
    (headers.split_whitespace().nth(1) == Some("200"))
        .then(|| (headers.to_lowercase(), body.to_owned()))
}

fn check_http(server: &str) {
    let addr = docker(&["port", server, "5150"]);
    let port = addr.rsplit(':').next().unwrap().parse::<u16>().unwrap();
    let origin = format!("http://127.0.0.1:{port}");
    let healthy = (0..60).any(|_| {
        if request(&format!("{origin}/health"), "2").is_some() {
            return true;
        }
        sleep(Duration::from_secs(1));
        false
    });
    assert!(healthy, "server not healthy: {}", docker(&["logs", server]));
    let (headers, css) =
        request(&format!("{origin}/static/css/compiled.css"), "5").expect("compiled stylesheet");
    assert!(
        headers
            .lines()
            .any(|h| h.starts_with("cache-control:") && h.contains("no-store"))
    );
    assert!(css.len() > 1000);
    let (_, html) = request(&format!("{origin}/login"), "5").expect("login page");
    assert!(html.contains("<form"));
    for asset in ["app-navigation", "passkeys"] {
        assert!(versioned(&html, asset), "missing versioned {asset}");
    }
}

fn exercise_runtime(image: &str, previous: Option<&str>) {
    let mut fixture = Sandbox::new();
    let network = fixture.network.clone();
    let db = fixture.start(
        "db",
        &[
            "--network",
            &network,
            "--tmpfs",
            "/var/lib/postgresql",
            "--env",
            "POSTGRES_HOST_AUTH_METHOD=trust",
            "--env",
            "POSTGRES_DB=medtracker_image",
            POSTGRES,
        ],
    );
    let ready = (0..60).any(|_| {
        if Command::new("timeout")
            .args([
                "10",
                "docker",
                "exec",
                &db,
                "pg_isready",
                "-h",
                "127.0.0.1",
                "-U",
                "postgres",
            ])
            .output()
            .unwrap()
            .status
            .success()
        {
            return true;
        }
        sleep(Duration::from_secs(1));
        false
    });
    assert!(ready, "disposable PostgreSQL did not become ready");
    let key = format!("MEDTRACKER_SESSION_KEY={}Bw==", "BwcH".repeat(21));
    let mut runtime = vec![
        "--network",
        &network,
        "--read-only",
        "--cap-drop=ALL",
        "--security-opt=no-new-privileges=true",
        "--tmpfs",
        "/tmp:uid=65532,gid=65532",
        "--env",
        "MEDTRACKER_PUBLIC_HOST=https://medtracker.invalid",
        "--env",
        &key,
        "--env",
        "AUTH_SESSION_SECRET=synthetic-image-test-secret-at-least-32-characters",
    ];
    migrate(&runtime, &db, image, previous);
    let url = database_env("image_runtime", &db);
    runtime.extend(["--env", &url]);
    let mut list = vec!["run", "--rm"];
    list.extend_from_slice(&runtime);
    list.extend([image, "scheduler", "--list", "--environment", "production"]);
    docker(&list);
    scheduler(&mut fixture, &runtime, image, false);
    scheduler(&mut fixture, &runtime, image, true);
    let mut args = runtime.clone();
    args.extend(["--publish", "127.0.0.1::5150", image]);
    let server = fixture.start("server", &args);
    runtime.extend([image, "start", "--worker", "--environment", "production"]);
    let worker = fixture.start("worker", &runtime);
    check_http(&server);
    for name in [server, worker] {
        assert_eq!(
            docker(&["inspect", "--format", "{{.State.Running}}", &name]),
            "true",
            "{}",
            docker(&["logs", &name])
        );
    }
}
