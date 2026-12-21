use crate::models::{
    access::TenantTransaction,
    care::{
        portable_crypto::{self, PortableCryptoError},
        profile_export, sync,
    },
    errors::OperationError,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const MAX_BACKUP_BYTES: usize = 16 * 1024 * 1024;

pub mod jobs;

#[derive(Default, Deserialize, Serialize)]
pub struct ExportQuery {
    pub version: Option<String>,
    pub portable_format: Option<String>,
}

fn validation(message: &str) -> OperationError {
    OperationError::Validation {
        details: json!({"error": message}),
    }
}

async fn encrypt_bundle(payload: Value, passphrase: &str) -> Result<Value, OperationError> {
    let passphrase = passphrase.to_owned();
    let envelope =
        tokio::task::spawn_blocking(move || portable_crypto::encrypt(&payload, &passphrase))
            .await
            .map_err(|_| OperationError::Unavailable)?;
    match envelope {
        Ok(value) => Ok(value),
        Err(PortableCryptoError::Unavailable) => Err(OperationError::Unavailable),
        Err(PortableCryptoError::TooLarge) => Err(validation("Portable bundle is too large")),
        Err(PortableCryptoError::InvalidEnvelope) => {
            Err(validation("Portable bundle could not be encrypted"))
        }
    }
}

pub async fn export(
    tenant: &TenantTransaction,
    mode: &str,
    passphrase: Option<&str>,
) -> Result<Value, OperationError> {
    sync::lock(tenant).await?;
    if !matches!(
        mode,
        "encrypted_migration_bundle" | "backup_zip" | "health_data_json"
    ) {
        return Err(validation("Export mode is unsupported"));
    }
    let encrypted = mode == "encrypted_migration_bundle";
    if encrypted && passphrase.is_none_or(|value| value.trim().is_empty()) {
        return Err(validation("Portable passphrase header is required"));
    }
    let mut payload =
        sync::api_export_payload(tenant, chrono_tz::UTC, sync::PortableFormat::V1, false)
            .await?
            .body;
    let counts = profile_export::record_counts(&payload);
    let data = match mode {
        "encrypted_migration_bundle" => {
            encrypt_bundle(payload, passphrase.unwrap_or_default()).await?
        }
        "health_data_json" => {
            payload["format"] = json!("medtracker.health_data.v1");
            payload
        }
        _ => {
            payload["format"] = json!("medtracker.backup.v1");
            let content =
                serde_json::to_vec_pretty(&payload).map_err(|_| OperationError::Unavailable)?;
            if content.len() > MAX_BACKUP_BYTES {
                return Err(validation("Portable bundle is too large"));
            }
            let archive = profile_export::backup_archive(&content)?;
            json!({
                "filename": format!("medtracker-backup-{}.zip", Utc::now().format("%Y%m%d%H%M%S")),
                "content_type": "application/zip",
                "base64": STANDARD.encode(archive),
            })
        }
    };
    profile_export::record_export(tenant, "portable_data.exported", mode, encrypted, counts)
        .await?;
    Ok(data)
}

async fn encrypted_migration_bundle(
    tenant: &TenantTransaction,
    passphrase: &str,
) -> Result<Value, OperationError> {
    export(tenant, "encrypted_migration_bundle", Some(passphrase)).await
}

pub async fn portable_export(
    tenant: &TenantTransaction,
    query: &ExportQuery,
    passphrase: Option<&str>,
) -> Result<Value, OperationError> {
    sync::lock(tenant).await?;
    let Some(passphrase) = passphrase.filter(|value| !value.trim().is_empty()) else {
        return Err(validation("Portable passphrase header is required"));
    };
    let format = export_format(query)?;
    let payload = sync::bundle_payload(tenant, chrono_tz::UTC, format)
        .await?
        .body;
    let counts = profile_export::record_counts(&payload);
    let envelope = encrypt_bundle(payload, passphrase).await?;
    profile_export::record_export(
        tenant,
        "portable_data.exported",
        "encrypted_migration_bundle",
        true,
        counts,
    )
    .await?;
    Ok(envelope)
}

fn export_format(query: &ExportQuery) -> Result<sync::PortableFormat, OperationError> {
    if query
        .version
        .as_deref()
        .is_some_and(|value| !matches!(value, "1" | "2" | "3" | "4" | "5" | "6"))
    {
        return Err(validation("Unsupported portable data version"));
    }
    if query
        .portable_format
        .as_deref()
        .is_some_and(|value| sync::PortableFormat::parse(value).is_none())
    {
        return Err(validation("Unsupported portable data format"));
    }
    Ok(match query.version.as_deref() {
        Some("2") => sync::PortableFormat::V2,
        Some("3") => sync::PortableFormat::V3,
        Some("4") => sync::PortableFormat::V4,
        Some("5") => sync::PortableFormat::V5,
        Some("6") => sync::PortableFormat::V6,
        _ => query
            .portable_format
            .as_deref()
            .and_then(sync::PortableFormat::parse)
            .unwrap_or(sync::PortableFormat::V1),
    })
}

pub async fn mobile_snapshot(tenant: &TenantTransaction) -> Result<Value, OperationError> {
    sync::lock(tenant).await?;
    let payload = sync::mobile_payload(tenant, chrono_tz::UTC).await?.body;
    let counts = profile_export::record_counts(&payload);
    profile_export::record_export(
        tenant,
        "portable_data.mobile_snapshot_read",
        "mobile_snapshot",
        false,
        counts,
    )
    .await?;
    Ok(payload)
}
