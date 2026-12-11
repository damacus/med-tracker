use std::io::Write;
use std::process::{Command, Stdio};

use anyhow::{Context, Result};
use serde_json::{Value, json};

#[test]
fn stdio_correlates_dispatch_errors_and_recovers_after_invalid_input() -> Result<()> {
    let mut server = Command::new(env!("CARGO_BIN_EXE_medtracker-mcp"))
        .env("MEDTRACKER_BASE_URL", "http://127.0.0.1")
        .env_remove("MEDTRACKER_TOKEN")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut stdin = server.stdin.take().context("missing stdin")?;
    writeln!(stdin, "{{")?;
    for request in [
        json!({"jsonrpc":"2.0"}),
        json!({"jsonrpc":"2.0", "id":"request-7", "method":"unsupported"}),
        json!({"jsonrpc":"2.0", "id":23, "method":"tools/call", "params":{}}),
        json!({"jsonrpc":"2.0", "id":24, "method":"tools/list"}),
    ] {
        writeln!(stdin, "{request}")?;
    }
    drop(stdin);
    let output = server.wait_with_output()?;
    assert!(output.status.success());
    let responses = std::str::from_utf8(&output.stdout)?
        .lines()
        .map(serde_json::from_str)
        .collect::<serde_json::Result<Vec<Value>>>()?;
    let [parse, invalid, method, tool, success] = responses.as_slice() else {
        anyhow::bail!("expected one response to each input line");
    };
    assert_eq!(method.get("id"), Some(&json!("request-7")));
    assert_eq!(method.pointer("/error/code"), Some(&json!(-32601)));
    assert_eq!(parse.get("id"), Some(&Value::Null));
    assert_eq!(parse.pointer("/error/code"), Some(&json!(-32700)));
    assert_eq!(invalid.pointer("/error/code"), Some(&json!(-32600)));
    assert_eq!(tool.get("id"), Some(&json!(23)));
    assert!(tool.pointer("/error/message").is_some());
    assert_eq!(success.get("id"), Some(&json!(24)));
    assert!(success.pointer("/result/tools/0/name").is_some());
    Ok(())
}
