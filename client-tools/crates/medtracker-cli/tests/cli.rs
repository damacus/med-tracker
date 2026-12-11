use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn sync_changes_displays_the_cursor_changes_and_tombstones() -> anyhow::Result<()> {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/capabilities"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data":{
            "format": "medtracker.api.capabilities.v1", "api_version":"v1",
            "client_tools": {"cli":{"supported":true}, "mcp_server":{"supported":true}},
            "sync":{"change_feed":true}
        }})))
        .mount(&server)
        .await;
    let feed = json!({
        "cursor":"next-page",
        "changes":[{"id":91,"action":"update","record_portable_id":"changed-record"}],
        "tombstones":[{"id":92,"action":"delete","record_portable_id":"removed-record"}]
    });
    Mock::given(method("GET"))
        .and(path("/api/v1/households/household-1/sync/changes"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data":feed})))
        .expect(2)
        .mount(&server)
        .await;

    for json_output in [true, false] {
        let mut cli = Command::cargo_bin("medtracker")?;
        cli.env("MEDTRACKER_TOKEN", "test-token").args([
            "--base-url",
            &server.uri(),
            "--profile",
            "synthetic-sync-test",
        ]);
        if json_output {
            cli.args(["--output", "json"]);
        }
        let output = cli
            .args(["sync", "changes", "--household-id", "household-1"])
            .assert()
            .success();
        let stdout = &output.get_output().stdout;
        if json_output {
            assert_eq!(serde_json::from_slice::<Value>(stdout)?, feed);
        } else {
            let table = std::str::from_utf8(stdout)?;
            for expected in [
                "cursor",
                "next-page",
                "changes",
                "changed-record",
                "tombstones",
                "removed-record",
            ] {
                assert!(table.contains(expected), "missing {expected} from {table}");
            }
        }
    }
    Ok(())
}

#[test]
fn login_accepts_an_app_token_instead_of_a_password() -> Result<(), Box<dyn std::error::Error>> {
    Command::cargo_bin("medtracker")?
        .args(["auth", "login", "--help"])
        .env("MEDTRACKER_TOKEN", "private-token-sentinel")
        .assert()
        .success()
        .stdout(predicate::str::contains("--token"))
        .stdout(predicate::str::contains("--password").not())
        .stdout(predicate::str::contains("private-token-sentinel").not());
    Ok(())
}

#[test]
fn custom_refresh_command_is_retired() -> Result<(), Box<dyn std::error::Error>> {
    Command::cargo_bin("medtracker")?
        .args(["auth", "refresh", "--help"])
        .assert()
        .failure();
    Ok(())
}

#[tokio::test]
async fn backup_export_returns_unsupported_when_server_capability_is_missing()
-> Result<(), Box<dyn std::error::Error>> {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/capabilities"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "data": {
                "format": "medtracker.api.capabilities.v1",
                "api_version": "v1",
                "client_tools": {
                    "cli": { "supported": true },
                    "mcp_server": { "supported": true },
                    "diagnostics": ["request_id", "retry_after"]
                },
                "backups": { "health_data_json": false },
                "sync": {}
            }
        })))
        .mount(&server)
        .await;

    let mut command = Command::cargo_bin("medtracker")?;
    command
        .arg("--base-url")
        .arg(server.uri())
        .arg("backup")
        .arg("export")
        .arg("--household-id")
        .arg("household-1")
        .env("MEDTRACKER_TOKEN", "test-token")
        .assert()
        .failure()
        .stderr(predicate::str::contains("unsupported_by_server"));
    Ok(())
}
