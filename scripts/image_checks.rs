use std::process::Command;

const WORKFLOW: &str = include_str!("../.github/workflows/loco-images.yml");

fn step(name: &str, env: &[(&str, &str)]) -> Option<String> {
    let script = WORKFLOW
        .split_once(&format!("- name: {name}\n"))?
        .1
        .split("\n      - ")
        .next()?
        .split_once("        run: |\n")?
        .1
        .lines()
        .map_while(|line| line.strip_prefix("          "))
        .collect::<Vec<_>>()
        .join("\n");
    let script = format!(
        r#"gh() {{ printf '%s\n' "$RELEASES"; }}
{script}"#
    );
    let output = Command::new("bash")
        .args(["-eo", "pipefail", "-c", &script])
        .envs(env.iter().copied())
        .env("GITHUB_OUTPUT", "/dev/stdout")
        .output()
        .unwrap();
    output
        .status
        .success()
        .then(|| String::from_utf8(output.stdout).unwrap().trim().to_owned())
}

#[test]
fn release_requires_checked_commit_and_cargo_version() {
    let head = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let head = std::str::from_utf8(&head.stdout).unwrap().trim();
    let version = include_str!("../Cargo.toml")
        .lines()
        .find_map(|s| s.strip_prefix("version = "))
        .unwrap()
        .trim_matches('"');
    let check = |sha: &str, tag: &str| {
        step(
            "Validate release source and version",
            &[("RELEASE_REVISION", sha), ("RELEASE_TAG", tag)],
        )
    };
    assert_eq!(check(head, "").unwrap(), "release_version=");
    assert_eq!(
        check(head, &format!("v{version}")).unwrap(),
        format!("release_version={version}")
    );
    assert!(check("invalid", "").is_none());
    for tag in ["v0.0.0", "v1.0.0+build", "v1.0.0\n", "main"] {
        assert!(check(head, tag).is_none());
    }
}

#[test]
fn previous_release_is_stable_older_and_ordered_numerically() {
    let releases = r#"[{"tagName":"v0.6.12","isDraft":true},{"tagName":"v0.6.11","isPrerelease":true},{"tagName":"v0.6.10"},{"tagName":"v0.6.8"},{"tagName":"v0.6.14\n"}]"#;
    let check = |tag| {
        step(
            "Select published upgrade baseline",
            &[("RELEASE_TAG", tag), ("RELEASES", releases)],
        )
    };
    assert_eq!(
        check("").unwrap(),
        "image=ghcr.io/damacus/med-tracker:0.6.10"
    );
    assert_eq!(
        check("v0.6.10-rc.1").unwrap(),
        "image=ghcr.io/damacus/med-tracker-loco:0.6.8"
    );
    assert!(check("v0.6.8").is_none());
}

#[test]
fn native_triggers_and_cache_scope() {
    let paths = WORKFLOW
        .split_once("    paths:\n")
        .unwrap()
        .1
        .split_once("  workflow_call:")
        .unwrap()
        .0;
    for path in [
        "Dockerfile",
        "Cargo.lock",
        "migration/**",
        "config/production.yaml",
        "scripts/image*.rs",
        "scripts/image.mql.yaml",
    ] {
        assert!(
            paths.lines().any(|s| s.trim() == format!("- {path}")),
            "{path}"
        );
    }
    for path in [
        "Taskfile",
        "src/**\n",
        "src/models/platform/**",
        "assets/**",
        "deploy/helm",
        "compose.production",
    ] {
        assert!(!paths.contains(path), "{path}");
    }
    assert_eq!(WORKFLOW.matches("hashFiles(").count(), 1);
    assert!(WORKFLOW.contains("hashFiles('Cargo.lock')"));
    assert!(
        WORKFLOW.contains("github.event_name != 'pull_request' && github.ref == 'refs/heads/main'")
    );
    assert!(WORKFLOW.contains("cache-to: ${{ env.WRITE_BUILD_CACHE == 'true'"));
    assert!(
        WORKFLOW
            .contains("if: env.WRITE_BUILD_CACHE != 'true'\n        uses: actions/cache/restore@")
    );
    for (mount, path) in [
        ("registry", "/usr/local/cargo/registry"),
        ("git", "/usr/local/cargo/git"),
        ("target", "/app/target"),
    ] {
        assert!(include_str!("../Dockerfile").contains(&format!(
            "id=loco-{mount}-${{TARGETARCH}},target={path},sharing=locked"
        )));
        assert!(WORKFLOW.contains(&format!(
            r#""id": "loco-{mount}-${{{{ env.ARCH }}}}", "target": "{path}", "sharing": "locked""#
        )));
    }
    assert!(!WORKFLOW.contains(".mjs"));
}

#[test]
fn docker_toolchains_match_ci() {
    let docker = include_str!("../Dockerfile");
    let ci = include_str!("../.github/workflows/ci.yml");
    let from = |name| {
        docker
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .unwrap()
            .split('-')
            .next()
            .unwrap()
    };
    let rust = from("FROM rust:");
    let compiler = Command::new("rustc").arg("--version").output().unwrap();
    let version = std::str::from_utf8(&compiler.stdout)
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap();
    assert_eq!(
        rust.rsplit_once('.').unwrap().0,
        version.rsplit_once('.').unwrap().0
    );
    let parts = |s: &str| {
        s.split('.')
            .map(|n| n.parse::<u32>().unwrap())
            .collect::<Vec<_>>()
    };
    let minimum = include_str!("../Cargo.toml")
        .lines()
        .find_map(|s| s.strip_prefix("rust-version = "))
        .unwrap()
        .trim_matches('"');
    assert!(parts(rust) >= parts(minimum));
    let node = from("FROM node:").split('.').next().unwrap();
    assert!(
        include_str!("../mise.toml")
            .lines()
            .any(|s| s == format!("node = \"{node}\""))
    );
    let values = |text: &str, key: &str| {
        text.lines()
            .filter_map(|s| s.trim().strip_prefix(key))
            .map(|s| s.trim_matches('"').to_owned())
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(values(ci, "node-version: "), [node.to_owned()].into());
    assert_eq!(values(ci, "toolchain: "), ["stable".to_owned()].into());
    let tasks = |source: &str| {
        source
            .split("uses: arduino/setup-task@")
            .skip(1)
            .map(|s| {
                s.split_once("version: ")
                    .unwrap()
                    .1
                    .lines()
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect::<std::collections::BTreeSet<_>>()
    };
    let versions = tasks(ci);
    assert!(!versions.is_empty());
    assert_eq!(versions, tasks(WORKFLOW));
}

#[test]
fn image_acceptance_cannot_be_filtered_or_run_without_a_baseline() {
    let output = Command::new("task")
        .args([
            "--dry",
            "--verbose",
            "image:test:upgrade",
            "PREVIOUS_IMAGE=example",
            "FILTER=fixture",
        ])
        .output()
        .unwrap();
    let commands = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success() && commands.contains("image_runtime.rs"));
    assert!(!commands.contains("\"$dir/test\" fixture"));
    assert!(commands.contains("test -n \"$LOCO_PREVIOUS_IMAGE\""));
}
