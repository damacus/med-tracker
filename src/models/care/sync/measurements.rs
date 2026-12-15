use serde::de::DeserializeOwned;
use uuid::Uuid;

use super::*;
use crate::models::care::measurements::{Attributes, Correction, etag, parse_etag, store};

pub(super) const RECORD_TYPE: &str = "Measurement";

fn invalid(message: &str) -> OperationError {
    OperationError::Validation {
        details: json!({"code":"unprocessable_content","message":message}),
    }
}

fn identifier(operation: &Operation) -> Result<Uuid, OperationError> {
    operation
        .id
        .as_deref()
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| invalid("A measurement UUID is required"))
}

fn attributes<T: DeserializeOwned>(operation: &Operation) -> Result<T, OperationError> {
    serde_json::from_value(Value::Object(operation.attributes.clone()))
        .map_err(|_| invalid("Measurement attributes are invalid"))
}

pub(super) async fn apply(
    tenant: &TenantTransaction,
    operation: &Operation,
    provenance: &CredentialProvenance,
) -> Result<SyncResult, OperationError> {
    let id = identifier(operation)?;
    let mut result = SyncResult {
        record_type: RECORD_TYPE,
        record_id: None,
        record_portable_id: Some(id.to_string()),
        etag: None,
        replayed: None,
    };
    if operation.action == "create" {
        let (person, weight) = attributes::<Attributes>(operation)?.validate()?;
        let created = store::create(tenant, &person, id, &weight, provenance).await?;
        result.replayed = Some(created.is_none());
        result.etag = created.map(|row| etag(id, row.version));
        return Ok(result);
    }

    store::authorize_record_write(tenant, id).await?;
    let if_match = operation
        .if_match
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| OperationError::Conflict {
            code: "precondition_required".into(),
            details: json!({"message":"if_match is required"}),
        })?;
    let version = parse_etag(id, if_match)?;
    match operation.action.as_str() {
        "update" => {
            let weight = attributes::<Correction>(operation)?.validate()?;
            let row = store::correct(tenant, id, version, &weight, provenance).await?;
            result.etag = Some(etag(id, row.version));
        }
        "delete" if operation.attributes.is_empty() => {
            store::delete(tenant, id, version, provenance).await?;
        }
        _ => return Err(invalid("Measurement attributes are invalid")),
    }
    Ok(result)
}

pub(super) async fn authorize_replay(
    tenant: &TenantTransaction,
    operation: &Operation,
    saved: Option<&Value>,
) -> Result<(), OperationError> {
    let authorization = async {
        if let Some(saved) = saved {
            let id = identifier(operation)?;
            if saved["record_portable_id"]
                .as_str()
                .and_then(|id| Uuid::parse_str(id).ok())
                != Some(id)
            {
                return Err(OperationError::Forbidden);
            }
        }
        if operation.action == "create" {
            let person = operation
                .attributes
                .get("person_id")
                .and_then(Value::as_str)
                .ok_or(OperationError::Forbidden)?;
            store::authorize_write(tenant, person).await
        } else {
            store::authorize_record_write(tenant, identifier(operation)?).await
        }
    }
    .await;
    authorization.map_err(|error| match error {
        OperationError::Unavailable => error,
        _ => OperationError::Forbidden,
    })
}
