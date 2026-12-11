use std::io::{self, BufRead, Write};

use anyhow::{Context, Result};
use medtracker_api_client::ApiClient;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::tools::{
    ExportJobParams, HouseholdParams, ResourceListParams, SyncChangesParams, tool_list,
};

#[derive(Debug, Deserialize)]
struct Request {
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

pub async fn run_stdio() -> Result<()> {
    let base_url = std::env::var("MEDTRACKER_BASE_URL")
        .unwrap_or_else(|_| "http://localhost:3000".to_string());
    let token = std::env::var("MEDTRACKER_TOKEN").ok();
    let client = ApiClient::new(base_url, token)?;
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = line.context("failed to read stdio request")?;
        if line.trim().is_empty() {
            continue;
        }

        let response = handle_line(&client, &line).await;
        writeln!(stdout, "{response}")?;
        stdout.flush()?;
    }

    Ok(())
}

async fn handle_line(client: &ApiClient, line: &str) -> Value {
    let request: Request = match serde_json::from_str(line) {
        Ok(request) => request,
        Err(error) if error.is_data() && serde_json::from_str::<Value>(line).is_ok() => {
            return error_response(None, -32600, "invalid JSON-RPC request");
        }
        Err(_) => return error_response(None, -32700, "invalid JSON"),
    };
    let id = request.id.as_ref();
    let result = match request.method.as_str() {
        "initialize" => json!({
            "protocolVersion": "2025-06-18",
            "serverInfo": {
                "name": "medtracker-mcp",
                "version": env!("CARGO_PKG_VERSION")
            },
            "capabilities": {
                "tools": {}
            }
        }),
        "tools/list" => json!({ "tools": tool_list() }),
        "tools/call" => match call_tool(client, request.params).await {
            Ok(result) => result,
            Err(error) => return error_response(id, -32603, &error.to_string()),
        },
        method => return error_response(id, -32601, &format!("unsupported MCP method: {method}")),
    };

    json!({
        "jsonrpc": request.jsonrpc.unwrap_or_else(|| "2.0".to_string()),
        "id": id,
        "result": result
    })
}

async fn call_tool(client: &ApiClient, params: Value) -> Result<Value> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .context("tools/call requires name")?;
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let value = match name {
        "medtracker_capabilities" => json_value(client.capabilities().await?)?,
        "medtracker_households" => client.households().await?,
        "medtracker_me" => {
            let args: HouseholdParams = serde_json::from_value(arguments)?;
            client.me(&args.household_id).await?
        }
        "medtracker_resource_list" => {
            let args: ResourceListParams = serde_json::from_value(arguments)?;
            client
                .list_resource(&args.household_id, args.kind.into())
                .await?
        }
        "medtracker_portable_export" => {
            let args: HouseholdParams = serde_json::from_value(arguments)?;
            let passphrase = std::env::var("MEDTRACKER_EXPORT_PASSPHRASE")
                .context("MEDTRACKER_EXPORT_PASSPHRASE must be configured for export submission")?;
            client
                .portable_export(&args.household_id, &passphrase)
                .await?
        }
        "medtracker_portable_export_status" => {
            let args: ExportJobParams = serde_json::from_value(arguments)?;
            client
                .portable_export_status(&args.household_id, args.job_id)
                .await?
        }
        "medtracker_portable_export_download" => {
            let args: ExportJobParams = serde_json::from_value(arguments)?;
            client
                .portable_export_download(&args.household_id, args.job_id)
                .await?
        }
        "medtracker_sync_snapshot" => {
            let args: HouseholdParams = serde_json::from_value(arguments)?;
            client.sync_snapshot(&args.household_id).await?
        }
        "medtracker_sync_changes" => {
            let args: SyncChangesParams = serde_json::from_value(arguments)?;
            client
                .sync_changes(&args.household_id, args.since.as_deref())
                .await?
        }
        other => return Err(anyhow::anyhow!("unsupported MCP tool: {other}")),
    };

    Ok(json!({
        "content": [
            {
                "type": "text",
                "text": serde_json::to_string_pretty(&value)?
            }
        ]
    }))
}

fn json_value<T: serde::Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).context("failed to serialize API model")
}

fn error_response(id: Option<&Value>, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FailingSerialization;

    impl serde::Serialize for FailingSerialization {
        fn serialize<S>(&self, _serializer: S) -> std::result::Result<S::Ok, S::Error>
        where
            S: serde::Serializer,
        {
            Err(serde::ser::Error::custom("serialization failed"))
        }
    }

    #[test]
    fn api_model_serialization_failure_is_returned() {
        let result = json_value(FailingSerialization);
        assert!(
            matches!(result, Err(error) if error.to_string().contains("failed to serialize API model"))
        );
    }

    #[tokio::test]
    async fn tools_list_returns_schema_definitions() -> Result<()> {
        let client = ApiClient::new("http://localhost:3000", None)?;
        let response =
            handle_line(&client, r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#).await;

        assert_eq!(
            response
                .pointer("/result/tools/0/name")
                .and_then(Value::as_str),
            Some("medtracker_capabilities")
        );
        assert!(
            response
                .pointer("/result/tools/3/inputSchema/properties/household_id")
                .is_some()
        );
        Ok(())
    }
}
