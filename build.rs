use std::process::Command;

fn git(arguments: &[&str]) -> Option<String> {
    let output = Command::new("git").args(arguments).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn validate_name(name: &str, path: &str) {
    assert!(
        name.starts_with(char::is_alphanumeric)
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-')),
        "{path} must start with a letter or number and contain only letters, numbers, spaces and hyphens"
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let wordmark = include_str!("assets/wordmark.txt").trim();
    validate_name(wordmark, "assets/wordmark.txt");
    let short = include_str!("assets/pwa/short-name.txt").trim();
    let short = if short.is_empty() { wordmark } else { short };
    validate_name(short, "assets/pwa/short-name.txt");

    let out = std::path::PathBuf::from(std::env::var("OUT_DIR")?);
    for path in [
        "pwa/manifest.webmanifest",
        "pwa/profile-push-worker.js",
        "reports/locales/en.yml",
        "reports/locales/cy.yml",
        "reports/locales/ga.yml",
        "reports/locales/pt.yml",
        "reports/locales/es.yml",
    ] {
        let source = std::fs::read_to_string(format!("assets/{path}.template"))?;
        let output = out.join(path);
        std::fs::create_dir_all(output.parent().ok_or("Missing asset directory")?)?;
        std::fs::write(
            output,
            source
                .replace("PRODUCT_WORDMARK", wordmark)
                .replace("PRODUCT_SHORT_NAME", short),
        )?;
    }

    println!("cargo:rustc-env=MEDTRACKER_WORDMARK={wordmark}");
    println!("cargo:rerun-if-env-changed=MEDTRACKER_VERSION");
    println!("cargo:rerun-if-env-changed=MEDTRACKER_COMMIT");
    let worktree = git(&["rev-parse", "--show-toplevel"]);
    if worktree.is_none() {
        println!("cargo:rerun-if-changed=assets/wordmark.txt");
        println!("cargo:rerun-if-changed=assets/pwa");
        println!("cargo:rerun-if-changed=assets/reports/locales");
        println!("cargo:rerun-if-changed=build.rs");
    }
    let worktree = worktree.unwrap_or_else(|| "unknown".into());
    let mut commit = std::env::var("MEDTRACKER_COMMIT")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| git(&["rev-parse", "--short", "HEAD"]))
        .unwrap_or_else(|| "unknown".into());
    if std::env::var("MEDTRACKER_COMMIT").is_err()
        && git(&["status", "--porcelain", "--untracked-files=no"])
            .is_some_and(|value| !value.is_empty())
    {
        commit.push_str(" (modified)");
    }
    let version = std::env::var("MEDTRACKER_VERSION")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
    println!("cargo:rustc-env=MEDTRACKER_BUILD_WORKTREE={worktree}");
    println!("cargo:rustc-env=MEDTRACKER_BUILD_COMMIT={commit}");
    println!("cargo:rustc-env=MEDTRACKER_BUILD_VERSION={version}+{commit}");
    Ok(())
}
