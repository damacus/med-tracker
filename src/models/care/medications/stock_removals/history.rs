use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
struct Identity {
    submission_id: String,
}

#[derive(Deserialize)]
struct StoredRemoval {
    quantity: String,
    reason: String,
    #[serde(default)]
    note: String,
    submission_id: String,
    dosage_id: Option<String>,
    previous_quantity: String,
    remaining_quantity: String,
    unit: String,
}

fn stored_object(event: &version::Model) -> Option<&str> {
    event
        .object
        .as_deref()
        .filter(|raw| raw.trim_start().starts_with('{'))
}

fn corrupt() -> OperationError {
    tracing::error!(
        category = "corrupt_stock_removal",
        "Invalid stock removal history"
    );
    OperationError::Unavailable
}

pub(super) async fn replay(
    tenant: &TenantTransaction,
    medication_id: i64,
    facts: &RemovalFacts,
) -> Result<Option<StockRemoval>, OperationError> {
    const PAGE: u64 = 100;
    let mut before = None;
    let mut unknown_identity = false;
    loop {
        let mut query = history_query(tenant, medication_id);
        if let Some(id) = before {
            query = query.filter(version::Column::Id.lt(id));
        }
        let events = query
            .order_by_desc(version::Column::Id)
            .limit(PAGE)
            .all(tenant.transaction())
            .await
            .map_err(database_error)?;
        for event in &events {
            let identity = stored_object(event)
                .and_then(|raw| serde_json::from_str::<Identity>(raw).ok())
                .filter(|value| valid_submission(&value.submission_id));
            let Some(identity) = identity else {
                unknown_identity = true;
                continue;
            };
            if identity.submission_id == facts.submission_id {
                let (prior, removal) = decode(event)?;
                if &prior != facts {
                    return Err(invalid());
                }
                return Ok(Some(removal));
            }
        }
        if events.len() < PAGE as usize {
            break;
        }
        before = events.last().map(|event| event.id);
    }
    if unknown_identity {
        return Err(corrupt());
    }
    Ok(None)
}

pub(super) fn row(event: &version::Model) -> Result<StockRemoval, OperationError> {
    decode(event).map(|(_, removal)| removal)
}

fn decode(event: &version::Model) -> Result<(RemovalFacts, StockRemoval), OperationError> {
    let raw = stored_object(event).ok_or_else(corrupt)?;
    let saved: StoredRemoval = serde_json::from_str(raw).map_err(|_| corrupt())?;
    let input = RemoveStock {
        medication_id: event.item_id.to_string(),
        quantity: saved.quantity,
        reason: saved.reason,
        note: Some(saved.note),
        submission_id: saved.submission_id,
        dosage_id: saved.dosage_id.filter(|id| !id.is_empty()),
    };
    let (quantity, facts) = validate(&input).map_err(|_| corrupt())?;
    let previous = stock_amount(&saved.previous_quantity).map_err(|_| corrupt())?;
    let remaining = stock_amount(&saved.remaining_quantity).map_err(|_| corrupt())?;
    if previous.checked_sub(quantity) != Some(remaining) || stock_unit(&saved.unit) != saved.unit {
        return Err(corrupt());
    }
    let created_at = event.created_at.ok_or_else(corrupt)?;
    let removal = StockRemoval {
        id: event.id.to_string(),
        medication_id: input.medication_id,
        dosage_id: input.dosage_id,
        quantity: Some(Value::String(input.quantity)),
        reason: Some(Value::String(input.reason)),
        note: input.note.map(Value::String),
        submission_id: Some(Value::String(input.submission_id)),
        previous_quantity: Some(Value::String(saved.previous_quantity)),
        remaining_quantity: Some(Value::String(saved.remaining_quantity)),
        unit: Some(Value::String(saved.unit)),
        created_at: Some(created_at.format("%Y-%m-%dT%H:%M:%SZ").to_string()),
        actor_membership_id: event.actor_membership_id.map(|id| id.to_string()),
    };
    Ok((facts, removal))
}
