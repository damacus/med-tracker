use super::*;
use crate::models::entities::version;
use crate::models::{_entities::health_event_entries, care::health_events::entries};
use crate::views::health_events::{
    HealthEvent, HealthEventKind, HealthEventResponse, HealthEventSeverity,
};
use axum::http::StatusCode;
use chrono::NaiveDate;
use loco_rs::model::TenantQueryExt;
use sea_orm::DatabaseTransaction;
use sha2::{Digest, Sha256};
use uuid::Uuid;
struct AuthContext<'a> {
    tenant: &'a TenantTransaction,
    provenance: &'a CredentialProvenance,
    browser: Option<&'a BrowserInput>,
}
pub(crate) struct BrowserInput {
    pub person_id: i64,
    pub medications: Vec<medication::Model>,
    pub editable_medication_ids: HashSet<i64>,
    pub action_taken: Option<String>,
    pub medical_help_sought: bool,
    pub ongoing: bool,
}

pub(crate) async fn apply_browser(
    tenant: &TenantTransaction,
    input: &HealthInput,
    browser: &BrowserInput,
    provenance: &CredentialProvenance,
) -> Result<health_event::Model, OperationError> {
    let context = AuthContext {
        tenant,
        provenance,
        browser: Some(browser),
    };
    Ok(apply_sync_operation(
        tenant.transaction(),
        &context,
        input,
        &tenant.scope().request_id,
    )
    .await?
    .record)
}

pub(crate) fn browser_etag(
    record: &health_event::Model,
    links: &[health_event_medication::Model],
    entries: &[health_event_entries::Model],
) -> String {
    let links = links.iter().map(|link| json!({
        "id":link.id,"medication_id":link.medication_id,"medication_name":link.medication_name,
        "updated_at":link.updated_at
    })).collect::<Vec<_>>();
    let mut value = json!({"event":snapshot(record),"links":links});
    if !entries.is_empty() {
        value["entries"] = json!(entries.iter().map(entries::value).collect::<Vec<_>>());
    }
    representation_etag(value)
}

fn database_error(_: sea_orm::DbErr) -> OperationError {
    OperationError::Unavailable
}
fn valid_identifier(value: &str) -> bool {
    doses::valid_identifier(value)
}
fn representation_etag(mut value: Value) -> String {
    value.sort_all_objects();
    format!(
        "\"{}\"",
        hex::encode(Sha256::digest(value.to_string().as_bytes()))
    )
}
pub(crate) async fn apply(
    tenant: &TenantTransaction,
    operation: &Operation,
    provenance: &CredentialProvenance,
) -> Result<SyncResult, OperationError> {
    let context = AuthContext {
        tenant,
        provenance,
        browser: None,
    };
    let input = HealthInput::from_operation(operation);
    let row = apply_sync_operation(
        tenant.transaction(),
        &context,
        &input,
        &tenant.scope().request_id,
    )
    .await?;
    Ok(row.result)
}

pub(crate) async fn apply_typed(
    tenant: &TenantTransaction,
    input: &HealthInput,
    provenance: &CredentialProvenance,
) -> Result<health_event::Model, OperationError> {
    let context = AuthContext {
        tenant,
        provenance,
        browser: None,
    };
    Ok(apply_sync_operation(
        tenant.transaction(),
        &context,
        input,
        &tenant.scope().request_id,
    )
    .await?
    .record)
}
pub(super) async fn authorize_replay(
    tenant: &TenantTransaction,
    operation: &Operation,
    saved: &Value,
    request_id: &str,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    let context = AuthContext {
        tenant,
        provenance,
        browser: None,
    };
    authorize_sync_replay(tenant.transaction(), &context, operation, saved, request_id).await
}
async fn access(
    _: &DatabaseTransaction,
    context: &AuthContext<'_>,
    id: i64,
    level: PersonAccess,
) -> Result<bool, OperationError> {
    access::can_access_person(context.tenant, id, level).await
}
async fn visible_medication(
    _: &DatabaseTransaction,
    context: &AuthContext<'_>,
    id: &str,
) -> Result<Option<medication::Model>, OperationError> {
    match orders::lock_visible(context.tenant, id).await {
        Ok(row) => Ok(Some(row)),
        Err(OperationError::NotFound) => Ok(None),
        Err(error) => Err(error),
    }
}
async fn medications(
    db: &DatabaseTransaction,
    context: &AuthContext<'_>,
    ids: &[String],
) -> Result<Option<Vec<medication::Model>>, OperationError> {
    let mut records = Vec::new();
    let mut seen = HashSet::new();
    for id in ids {
        let Some(row) = visible_medication(db, context, id).await? else {
            return Ok(None);
        };
        if !seen.insert(row.id) {
            return Err(sync_error(StatusCode::UNPROCESSABLE_ENTITY));
        }
        records.push(row);
    }
    Ok(Some(records))
}
async fn record_version(
    context: &AuthContext<'_>,
    kind: &str,
    id: i64,
    event: &str,
    before: Option<Value>,
    after: Option<Value>,
) -> Result<(), OperationError> {
    crate::models::care::administration::persistence::record_version_as(
        context.tenant,
        kind,
        id,
        event,
        before,
        after.unwrap_or_else(|| json!({})),
        Some(context.provenance),
    )
    .await
}
struct SyncRecord<'a> {
    record_type: &'a str,
    record_id: i64,
    portable_id: &'a str,
    action: &'a str,
    person_portable_id: Option<&'a str>,
}
async fn record_change(
    _: &DatabaseTransaction,
    context: &AuthContext<'_>,
    _: &str,
    row: SyncRecord<'_>,
) -> Result<(), OperationError> {
    super::persistence::change(
        context.tenant,
        row.record_type,
        row.record_id,
        row.portable_id,
        row.action,
        row.person_portable_id,
    )
    .await
}
pub(crate) async fn record_entry(
    tenant: &TenantTransaction,
    event: &health_event::Model,
    person_portable_id: &str,
    entry: &health_event_entries::Model,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    let context = AuthContext {
        tenant,
        provenance,
        browser: None,
    };
    record_version(
        &context,
        "HealthEventEntry",
        entry.id,
        "create",
        None,
        Some(json!({"health_event_id": event.id, "portable_id": entry.portable_id})),
    )
    .await?;
    super::persistence::change(
        tenant,
        "HealthEvent",
        event.id,
        &event.portable_id,
        "update",
        Some(person_portable_id),
    )
    .await
}

fn sync_error(status: StatusCode) -> OperationError {
    match status {
        StatusCode::NOT_FOUND => OperationError::NotFound,
        StatusCode::FORBIDDEN => OperationError::Forbidden,
        StatusCode::PRECONDITION_REQUIRED => OperationError::Conflict {
            code: "precondition_required".into(),
            details: json!({"error":"A current resource version is required"}),
        },
        StatusCode::CONFLICT => OperationError::Conflict {
            code: "sync_conflict".into(),
            details: json!({"error":"Record has changed since it was last read"}),
        },
        _ => OperationError::Validation {
            details: json!({"status":status.as_u16(),"code":if status==StatusCode::BAD_REQUEST{"bad_request"}else{"unprocessable_content"},"message":if status==StatusCode::BAD_REQUEST{"Invalid request body"}else{"Health event is invalid"}}),
        },
    }
}
#[derive(Clone, Default)]
pub(crate) struct Attributes {
    person_id: Option<String>,
    event_kind: Option<i32>,
    severity: Option<i32>,
    title: Option<String>,
    notes: Option<String>,
    started_on: Option<NaiveDate>,
    ended_on: Option<NaiveDate>,
    medication_ids: Option<Vec<String>>,
}

fn parse_date(value: &Value) -> Result<NaiveDate, StatusCode> {
    let text = value.as_str().ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    parse_date_text(text)
}

fn parse_date_text(text: &str) -> Result<NaiveDate, StatusCode> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    NaiveDate::parse_from_str(text, "%Y-%m-%d").map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)
}

fn parse_attributes(inner: &Map<String, Value>, create: bool) -> Result<Attributes, StatusCode> {
    if inner.is_empty()
        || inner.keys().any(|key| {
            !matches!(
                key.as_str(),
                "person_id"
                    | "event_kind"
                    | "severity"
                    | "title"
                    | "notes"
                    | "started_on"
                    | "ended_on"
                    | "medication_ids"
            )
        })
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let identifier = |key: &str| -> Result<Option<String>, StatusCode> {
        let Some(value) = inner.get(key) else {
            return Ok(None);
        };
        let text = value.as_str().ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
        if !valid_identifier(text) {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        Ok(Some(text.to_owned()))
    };
    let person_id = identifier("person_id")?;
    let event_kind = match inner.get("event_kind") {
        Some(Value::String(value)) if value == "illness" => Some(0),
        Some(Value::String(value)) if value == "suspected_side_effect" => Some(1),
        Some(_) => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        None => None,
    };
    let severity = match inner.get("severity") {
        Some(Value::String(value)) if value == "mild" => Some(0),
        Some(Value::String(value)) if value == "moderate" => Some(1),
        Some(Value::String(value)) if value == "severe" => Some(2),
        Some(_) => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        None => None,
    };
    let title = match inner.get("title") {
        Some(Value::String(value)) if !value.trim().is_empty() => Some(value.to_owned()),
        Some(_) => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        None => None,
    };
    let notes = match inner.get("notes") {
        Some(Value::String(value)) => Some(value.to_owned()),
        Some(_) => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        None => None,
    };
    let started_on = inner.get("started_on").map(parse_date).transpose()?;
    let ended_on = inner.get("ended_on").map(parse_date).transpose()?;
    let medication_ids = match inner.get("medication_ids") {
        Some(Value::Array(values)) => {
            let mut ids = Vec::with_capacity(values.len());
            let mut unique = HashSet::new();
            for value in values {
                let text = value.as_str().ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
                if !valid_identifier(text) || !unique.insert(text) {
                    return Err(StatusCode::UNPROCESSABLE_ENTITY);
                }
                ids.push(text.to_owned());
            }
            Some(ids)
        }
        Some(_) => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        None => None,
    };
    if create
        && (person_id.is_none() || event_kind.is_none() || title.is_none() || started_on.is_none())
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    Ok(Attributes {
        person_id,
        event_kind,
        severity,
        title,
        notes,
        started_on,
        ended_on,
        medication_ids,
    })
}

pub(crate) struct HealthInput {
    action: HealthAction,
    id: Option<String>,
    if_match: Option<String>,
    attributes: Result<Attributes, StatusCode>,
    empty_attributes: bool,
}

#[derive(Clone, Copy)]
enum HealthAction {
    Create,
    Update,
    Delete,
    Other,
}

impl HealthAction {
    fn from_str(action: &str) -> Self {
        match action {
            "create" => Self::Create,
            "update" => Self::Update,
            "delete" => Self::Delete,
            _ => Self::Other,
        }
    }
}

impl HealthInput {
    pub(crate) fn from_operation(operation: &Operation) -> Self {
        Self {
            action: HealthAction::from_str(&operation.action),
            id: operation.id.clone(),
            if_match: operation.if_match.clone(),
            attributes: parse_attributes(&operation.attributes, operation.action == "create"),
            empty_attributes: operation.attributes.is_empty(),
        }
    }

    pub(crate) fn from_api(
        body: &Value,
        id: Option<&str>,
        if_match: Option<&str>,
    ) -> Result<Self, OperationError> {
        let fields = body
            .as_object()
            .filter(|outer| outer.len() == 1)
            .and_then(|outer| outer.get("health_event"))
            .and_then(Value::as_object)
            .ok_or_else(|| sync_error(StatusCode::BAD_REQUEST))?;
        Ok(Self {
            action: if id.is_some() {
                HealthAction::Update
            } else {
                HealthAction::Create
            },
            id: id.map(str::to_owned),
            if_match: if_match.map(str::to_owned),
            attributes: parse_attributes(fields, id.is_none()),
            empty_attributes: fields.is_empty(),
        })
    }

    pub(crate) fn from_browser(
        id: Option<&str>,
        if_match: Option<String>,
        person_id: i64,
        draft: &std::collections::HashMap<String, String>,
        ongoing: bool,
    ) -> Self {
        let field = |key: &str| draft.get(key).map_or("", String::as_str);
        let attributes = (|| {
            let event_kind = match field("event_kind") {
                "illness" => Some(0),
                "suspected_side_effect" => Some(1),
                _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
            };
            let severity = match field("severity") {
                "" => None,
                "mild" => Some(0),
                "moderate" => Some(1),
                "severe" => Some(2),
                _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
            };
            let title = (!field("title").trim().is_empty())
                .then(|| field("title").to_owned())
                .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
            let started_on = parse_date_text(field("started_on"))?;
            let ended_on = if ongoing {
                None
            } else {
                Some(parse_date_text(field("ended_on"))?)
            };
            Ok(Attributes {
                person_id: Some(person_id.to_string()),
                event_kind,
                severity,
                title: Some(title),
                notes: Some(field("notes").to_owned()),
                started_on: Some(started_on),
                ended_on,
                medication_ids: None,
            })
        })();
        Self {
            action: if id.is_some() {
                HealthAction::Update
            } else {
                HealthAction::Create
            },
            id: id.map(str::to_owned),
            if_match,
            attributes,
            empty_attributes: false,
        }
    }

    pub(crate) fn end_episode(id: &str, if_match: String, ended_on: NaiveDate) -> Self {
        Self {
            action: HealthAction::Update,
            id: Some(id.to_owned()),
            if_match: Some(if_match),
            attributes: Ok(Attributes {
                ended_on: Some(ended_on),
                ..Attributes::default()
            }),
            empty_attributes: false,
        }
    }

    pub(crate) fn delete(id: &str, if_match: String) -> Self {
        Self {
            action: HealthAction::Delete,
            id: Some(id.to_owned()),
            if_match: Some(if_match),
            attributes: Err(StatusCode::UNPROCESSABLE_ENTITY),
            empty_attributes: true,
        }
    }
}

fn event_kind(value: i32) -> HealthEventKind {
    match value {
        1 => HealthEventKind::SuspectedSideEffect,
        _ => HealthEventKind::Illness,
    }
}

fn severity(value: Option<i32>) -> Option<HealthEventSeverity> {
    value.map(|value| match value {
        2 => HealthEventSeverity::Severe,
        1 => HealthEventSeverity::Moderate,
        _ => HealthEventSeverity::Mild,
    })
}

fn snapshot(record: &health_event::Model) -> Value {
    json!({
        "id": record.id,
        "household_id": record.household_id,
        "person_id": record.person_id,
        "portable_id": record.portable_id,
        "event_kind": record.event_kind,
        "severity": record.severity,
        "title": record.title,
        "notes": record.notes,
        "started_on": record.started_on,
        "ended_on": record.ended_on,
        "action_taken":record.action_taken,
        "medical_help_sought":record.medical_help_sought,
        "updated_at": record.updated_at
    })
}

async fn audit_snapshot(
    db: &DatabaseTransaction,
    record: &health_event::Model,
) -> Result<Value, OperationError> {
    let links = health_event_medication::Entity::find()
        .in_tenant(record.household_id)
        .filter(health_event_medication::Column::HealthEventId.eq(record.id))
        .order_by_asc(health_event_medication::Column::Id)
        .all(db)
        .await
        .map_err(database_error)?;
    let mut value = snapshot(record);
    value["medication_links"] = json!(
        links
            .iter()
            .map(|link| json!({
                "id": link.id,
                "medication_id": link.medication_id,
                "medication_name": link.medication_name
            }))
            .collect::<Vec<_>>()
    );
    Ok(value)
}

pub(crate) async fn values(
    db: &DatabaseTransaction,
    records: &[health_event::Model],
) -> Result<Vec<HealthEvent>, OperationError> {
    if records.is_empty() {
        return Ok(Vec::new());
    }
    let event_ids = records.iter().map(|record| record.id).collect::<Vec<_>>();
    let mut entries_by_event = entries::rows(db, event_ids.iter().copied()).await?;
    let person_ids = records
        .iter()
        .map(|record| record.person_id)
        .collect::<Vec<_>>();
    let people = person::Entity::find()
        .filter(person::Column::Id.is_in(person_ids))
        .all(db)
        .await
        .map_err(database_error)?
        .into_iter()
        .map(|person| (person.id, person.portable_id))
        .collect::<HashMap<_, _>>();
    let links = health_event_medication::Entity::find()
        .filter(health_event_medication::Column::HealthEventId.is_in(event_ids))
        .order_by_asc(health_event_medication::Column::Id)
        .all(db)
        .await
        .map_err(database_error)?;
    let medication_ids = links
        .iter()
        .filter_map(|link| link.medication_id)
        .collect::<Vec<_>>();
    let medications = medication::Entity::find()
        .filter(medication::Column::Id.is_in(medication_ids))
        .all(db)
        .await
        .map_err(database_error)?
        .into_iter()
        .map(|medication| (medication.id, medication.portable_id))
        .collect::<HashMap<_, _>>();
    let mut linked = HashMap::<i64, Vec<(i64, String)>>::new();
    for link in links {
        if let Some(id) = link.medication_id
            && let Some(portable_id) = medications.get(&id)
        {
            linked
                .entry(link.health_event_id)
                .or_default()
                .push((id, portable_id.clone()));
        }
    }
    Ok(records
        .iter()
        .map(|record| {
            let associated = linked.remove(&record.id).unwrap_or_default();
            let medication_ids = associated.iter().map(|(id, _)| *id).collect::<Vec<_>>();
            let medication_portable_ids = associated
                .into_iter()
                .map(|(_, portable_id)| portable_id)
                .collect::<Vec<_>>();
            HealthEvent {
                id: record.id,
                portable_id: record.portable_id.clone(),
                person_id: record.person_id,
                person_portable_id: people.get(&record.person_id).cloned(),
                event_kind: event_kind(record.event_kind),
                severity: severity(record.severity),
                title: record.title.clone(),
                notes: record.notes.clone(),
                started_on: record.started_on.format("%Y-%m-%d").to_string(),
                ended_on: record
                    .ended_on
                    .map(|date| date.format("%Y-%m-%d").to_string()),
                updated_at: record.updated_at.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
                medication_ids,
                medication_portable_ids,
                entries: entries_by_event
                    .remove(&record.id)
                    .unwrap_or_default()
                    .iter()
                    .map(entries::value)
                    .collect(),
            }
        })
        .collect())
}

pub(crate) async fn representation(
    db: &DatabaseTransaction,
    record: &health_event::Model,
) -> Result<(HealthEventResponse, String), OperationError> {
    let value = values(db, std::slice::from_ref(record))
        .await?
        .into_iter()
        .next()
        .ok_or(OperationError::Unavailable)?;
    let body = HealthEventResponse { data: value };
    let etag = response_etag(&body)?;
    Ok((body, etag))
}

pub(super) fn response_etag(response: &HealthEventResponse) -> Result<String, OperationError> {
    let value = serde_json::to_value(response).map_err(|_| OperationError::Unavailable)?;
    Ok(representation_etag(value))
}

async fn visible_person(
    db: &DatabaseTransaction,
    context: &AuthContext<'_>,
    id: &str,
) -> Result<Option<person::Model>, OperationError> {
    if !valid_identifier(id) {
        return Ok(None);
    }
    let mut query = crate::models::access::person_queries::household_people(context.tenant.scope());
    query = if let Ok(id) = id.parse::<i64>() {
        query.filter(person::Column::Id.eq(id))
    } else {
        query.filter(person::Column::PortableId.eq(id))
    };
    let found = query.one(db).await.map_err(database_error)?;
    let Some(found) = found else {
        return Ok(None);
    };
    if access(db, context, found.id, PersonAccess::View).await? {
        Ok(Some(found))
    } else {
        Ok(None)
    }
}

async fn visible_event(
    db: &DatabaseTransaction,
    context: &AuthContext<'_>,
    id: &str,
) -> Result<Option<health_event::Model>, OperationError> {
    if !valid_identifier(id) {
        return Ok(None);
    }
    let mut query = health_event::Entity::find().in_tenant(context.tenant.scope().household_id);
    query = if let Ok(id) = id.parse::<i64>() {
        query.filter(health_event::Column::Id.eq(id))
    } else {
        query.filter(health_event::Column::PortableId.eq(id))
    };
    let found = query.one(db).await.map_err(database_error)?;
    let Some(found) = found else {
        return Ok(None);
    };
    if access(db, context, found.person_id, PersonAccess::View).await? {
        Ok(Some(found))
    } else {
        Ok(None)
    }
}

async fn record_reassignment(
    db: &DatabaseTransaction,
    context: &AuthContext<'_>,
    record: &health_event::Model,
    original: &person::Model,
    target: &person::Model,
) -> Result<(), OperationError> {
    if original.id == target.id {
        return Ok(());
    }
    let now = Utc::now().naive_utc();
    api_tombstone::ActiveModel {
        household_id: Set(context.tenant.scope().household_id),
        household_membership_id: Set(Some(context.tenant.membership().id)),
        account_id: Set(Some(context.tenant.scope().actor.account_id)),
        action: Set("delete".to_owned()),
        record_type: Set("HealthEvent".to_owned()),
        record_portable_id: Set(record.portable_id.clone()),
        metadata: Set(json!({"record_type": "HealthEvent", "record_id": record.id,
            "portable_id": record.portable_id, "person_portable_id": original.portable_id,
            "reassigned_to_person_portable_id": target.portable_id})),
        deleted_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .map_err(database_error)?;
    Ok(())
}

async fn set_medications(
    db: &DatabaseTransaction,
    context: &AuthContext<'_>,
    event_id: i64,
    records: &[medication::Model],
) -> Result<(), OperationError> {
    let existing = health_event_medication::Entity::find()
        .filter(health_event_medication::Column::HealthEventId.eq(event_id))
        .all(db)
        .await
        .map_err(database_error)?;
    let selected_ids = records
        .iter()
        .map(|record| record.id)
        .collect::<HashSet<_>>();
    let existing_ids = existing
        .iter()
        .filter_map(|record| record.medication_id)
        .collect::<HashSet<_>>();
    let removed = existing
        .iter()
        .filter(|record| {
            context.browser.is_none_or(|input| {
                record
                    .medication_id
                    .is_some_and(|id| input.editable_medication_ids.contains(&id))
            }) && !record
                .medication_id
                .is_some_and(|id| selected_ids.contains(&id))
        })
        .map(|record| record.id)
        .collect::<Vec<_>>();
    if !removed.is_empty() {
        health_event_medication::Entity::delete_many()
            .filter(health_event_medication::Column::Id.is_in(removed))
            .exec(db)
            .await
            .map_err(database_error)?;
    }
    let now = Utc::now().naive_utc();
    let additions = records
        .iter()
        .filter(|record| !existing_ids.contains(&record.id))
        .map(|record| health_event_medication::ActiveModel {
            household_id: Set(context.tenant.scope().household_id),
            health_event_id: Set(event_id),
            medication_id: Set(Some(record.id)),
            medication_name: Set(record
                .name
                .as_deref()
                .or(record.friendly_name.as_deref())
                .unwrap_or("Medication")
                .to_owned()),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        })
        .collect::<Vec<_>>();
    if !additions.is_empty() {
        health_event_medication::Entity::insert_many(additions)
            .exec(db)
            .await
            .map_err(database_error)?;
    }
    Ok(())
}

struct HealthWritten {
    record: health_event::Model,
    result: SyncResult,
}

async fn apply_sync_operation(
    db: &DatabaseTransaction,
    context: &AuthContext<'_>,
    input: &HealthInput,
    request_id: &str,
) -> Result<HealthWritten, OperationError> {
    let household_id = context.tenant.scope().household_id;
    if matches!(input.action, HealthAction::Create) {
        let attrs = input
            .attributes
            .as_ref()
            .map_err(|error| sync_error(*error))?
            .clone();
        let person = visible_person(db, context, attrs.person_id.as_deref().unwrap())
            .await?
            .ok_or_else(|| sync_error(StatusCode::NOT_FOUND))?;
        if !access(db, context, person.id, PersonAccess::Record).await? {
            return Err(sync_error(StatusCode::FORBIDDEN));
        }
        if context
            .browser
            .is_some_and(|input| input.person_id != person.id)
        {
            return Err(OperationError::NotFound);
        }
        let selected = if let Some(browser) = context.browser {
            browser.medications.clone()
        } else {
            medications(db, context, attrs.medication_ids.as_deref().unwrap_or(&[]))
                .await?
                .ok_or_else(|| sync_error(StatusCode::NOT_FOUND))?
        };
        let started_on = attrs.started_on.unwrap();
        if attrs.ended_on.is_some_and(|date| date < started_on) {
            return Err(sync_error(StatusCode::UNPROCESSABLE_ENTITY));
        }
        let now = Utc::now().naive_utc();
        let record = health_event::ActiveModel {
            household_id: Set(household_id),
            person_id: Set(person.id),
            portable_id: Set(Uuid::new_v4().to_string()),
            event_kind: Set(attrs.event_kind.unwrap()),
            severity: Set(attrs.severity),
            title: Set(attrs.title.unwrap()),
            notes: Set(attrs.notes),
            started_on: Set(started_on),
            ended_on: Set(attrs.ended_on),
            action_taken: Set(context.browser.and_then(|input| input.action_taken.clone())),
            medical_help_sought: Set(context
                .browser
                .is_some_and(|input| input.medical_help_sought)),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(db)
        .await
        .map_err(database_error)?;
        set_medications(db, context, record.id, &selected).await?;
        record_version(
            context,
            "HealthEvent",
            record.id,
            "create",
            None,
            Some(audit_snapshot(db, &record).await?),
        )
        .await?;
        record_change(
            db,
            context,
            request_id,
            SyncRecord {
                record_type: "HealthEvent",
                record_id: record.id,
                portable_id: &record.portable_id,
                action: "create",
                person_portable_id: Some(&person.portable_id),
            },
        )
        .await?;
        let (_, etag) = representation(db, &record).await?;
        return Ok(HealthWritten {
            record: record.clone(),
            result: SyncResult {
                record_type: "HealthEvent",
                record_id: Some(record.id.to_string()),
                record_portable_id: Some(record.portable_id),
                etag: Some(etag),
                replayed: Some(false),
            },
        });
    }
    let id = input
        .id
        .as_deref()
        .ok_or_else(|| sync_error(StatusCode::NOT_FOUND))?;
    let record = visible_event(db, context, id)
        .await?
        .ok_or_else(|| sync_error(StatusCode::NOT_FOUND))?;
    if !access(db, context, record.person_id, PersonAccess::Manage).await? {
        return Err(sync_error(StatusCode::FORBIDDEN));
    }
    if context
        .browser
        .is_some_and(|input| input.person_id != record.person_id)
    {
        return Err(OperationError::NotFound);
    }
    let (current, current_etag) = representation(db, &record).await?;
    let expected = input
        .if_match
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| sync_error(StatusCode::PRECONDITION_REQUIRED))?;
    if expected != current_etag {
        return Err(sync_error(StatusCode::CONFLICT));
    }
    let person = person::Entity::find_by_id(record.person_id)
        .one(db)
        .await
        .map_err(database_error)?
        .ok_or(OperationError::NotFound)?;
    match input.action {
        HealthAction::Update => {
            let attrs = input
                .attributes
                .as_ref()
                .map_err(|error| sync_error(*error))?
                .clone();
            let target_person = if let Some(id) = attrs.person_id.as_deref() {
                let requested = visible_person(db, context, id)
                    .await?
                    .ok_or_else(|| sync_error(StatusCode::NOT_FOUND))?;
                if !access(db, context, requested.id, PersonAccess::Manage).await? {
                    return Err(sync_error(StatusCode::FORBIDDEN));
                }
                requested
            } else {
                person.clone()
            };
            let selected = attrs
                .medication_ids
                .as_deref()
                .map(|ids| medications(db, context, ids));
            let selected = if let Some(input) = context.browser {
                Some(input.medications.clone())
            } else if let Some(selected) = selected {
                Some(
                    selected
                        .await?
                        .ok_or_else(|| sync_error(StatusCode::NOT_FOUND))?,
                )
            } else {
                None
            };
            let started_on = attrs.started_on.unwrap_or(record.started_on);
            let ended_on = if context.browser.is_some_and(|input| input.ongoing) {
                None
            } else {
                attrs.ended_on.or(record.ended_on)
            };
            let severity = if context.browser.is_some() {
                attrs.severity
            } else {
                attrs.severity.or(record.severity)
            };
            let action_taken = context.browser.map_or_else(
                || record.action_taken.clone(),
                |input| input.action_taken.clone(),
            );
            let medical_help_sought = context.browser.map_or(record.medical_help_sought, |input| {
                input.medical_help_sought
            });
            if ended_on.is_some_and(|date| date < started_on) {
                return Err(sync_error(StatusCode::UNPROCESSABLE_ENTITY));
            }
            let start = started_on.to_string();
            let end = ended_on.map(|date| date.to_string());
            if current.data.entries.iter().any(|entry| {
                target_person.id != record.person_id
                    || entry.occurred_on < start
                    || end.as_ref().is_some_and(|date| &entry.occurred_on > date)
            }) {
                return Err(sync_error(StatusCode::UNPROCESSABLE_ENTITY));
            }
            let selected_ids = selected
                .as_ref()
                .map(|rows| rows.iter().map(|row| row.id).collect::<HashSet<_>>());
            let mut previous_ids = health_event_medication::Entity::find()
                .filter(health_event_medication::Column::HealthEventId.eq(record.id))
                .all(db)
                .await
                .map_err(database_error)?
                .into_iter()
                .filter_map(|link| link.medication_id)
                .collect::<HashSet<_>>();
            if let Some(input) = context.browser {
                previous_ids.retain(|id| input.editable_medication_ids.contains(id));
            }
            let unchanged = target_person.id == record.person_id
                && attrs.event_kind.unwrap_or(record.event_kind) == record.event_kind
                && severity == record.severity
                && action_taken == record.action_taken
                && medical_help_sought == record.medical_help_sought
                && attrs.title.as_deref().unwrap_or(&record.title) == record.title
                && attrs.notes.as_deref().or(record.notes.as_deref()) == record.notes.as_deref()
                && started_on == record.started_on
                && ended_on == record.ended_on
                && selected_ids.as_ref().is_none_or(|ids| ids == &previous_ids);
            let updated = if unchanged {
                record
            } else {
                let before = audit_snapshot(db, &record).await?;
                let mut active = record.clone().into_active_model();
                active.person_id = Set(target_person.id);
                active.event_kind = Set(attrs.event_kind.unwrap_or(record.event_kind));
                active.severity = Set(severity);
                active.title = Set(attrs.title.unwrap_or(record.title.clone()));
                active.notes = Set(attrs.notes.or(record.notes.clone()));
                active.started_on = Set(started_on);
                active.ended_on = Set(ended_on);
                active.action_taken = Set(action_taken);
                active.medical_help_sought = Set(medical_help_sought);
                active.updated_at = Set(Utc::now().naive_utc());
                let updated = active.update(db).await.map_err(database_error)?;
                if let Some(selected) = selected {
                    set_medications(db, context, updated.id, &selected).await?;
                }
                record_version(
                    context,
                    "HealthEvent",
                    updated.id,
                    "update",
                    Some(before),
                    Some(audit_snapshot(db, &updated).await?),
                )
                .await?;
                record_reassignment(db, context, &updated, &person, &target_person).await?;
                record_change(
                    db,
                    context,
                    request_id,
                    SyncRecord {
                        record_type: "HealthEvent",
                        record_id: updated.id,
                        portable_id: &updated.portable_id,
                        action: "update",
                        person_portable_id: Some(&target_person.portable_id),
                    },
                )
                .await?;
                updated
            };
            let (_, etag) = representation(db, &updated).await?;
            Ok(HealthWritten {
                record: updated.clone(),
                result: SyncResult {
                    record_type: "HealthEvent",
                    record_id: Some(updated.id.to_string()),
                    record_portable_id: Some(updated.portable_id),
                    etag: Some(etag),
                    replayed: Some(unchanged),
                },
            })
        }
        HealthAction::Delete => {
            if !current.data.entries.is_empty() {
                return Err(sync_error(StatusCode::CONFLICT));
            }
            if !input.empty_attributes {
                return Err(sync_error(StatusCode::UNPROCESSABLE_ENTITY));
            }
            let before = audit_snapshot(db, &record).await?;
            health_event_medication::Entity::delete_many()
                .filter(health_event_medication::Column::HealthEventId.eq(record.id))
                .exec(db)
                .await
                .map_err(database_error)?;
            health_event::Entity::delete_by_id(record.id)
                .exec(db)
                .await
                .map_err(database_error)?;
            record_version(
                context,
                "HealthEvent",
                record.id,
                "destroy",
                Some(before),
                None,
            )
            .await?;
            let now = Utc::now().naive_utc();
            api_tombstone::ActiveModel {
                household_id: Set(household_id),
                household_membership_id: Set(Some(context.tenant.membership().id)),
                account_id: Set(Some(context.tenant.scope().actor.account_id)),
                action: Set("delete".to_owned()),
                record_type: Set("HealthEvent".to_owned()),
                record_portable_id: Set(record.portable_id.clone()),
                metadata: Set(json!({"record_type": "HealthEvent", "record_id": record.id,
                    "portable_id": record.portable_id, "person_portable_id": person.portable_id})),
                deleted_at: Set(now),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(db)
            .await
            .map_err(database_error)?;
            Ok(HealthWritten {
                record: record.clone(),
                result: SyncResult {
                    record_type: "HealthEvent",
                    record_id: Some(record.id.to_string()),
                    record_portable_id: Some(record.portable_id),
                    etag: None,
                    replayed: None,
                },
            })
        }
        _ => Err(sync_error(StatusCode::UNPROCESSABLE_ENTITY)),
    }
}

async fn authorize_sync_replay(
    db: &DatabaseTransaction,
    context: &AuthContext<'_>,
    operation: &Operation,
    saved: &Value,
    original_request_id: &str,
) -> Result<(), OperationError> {
    if saved.get("action").and_then(Value::as_str) != Some(operation.action.as_str())
        || saved.get("record_type").and_then(Value::as_str) != Some("HealthEvent")
    {
        return Err(OperationError::Forbidden);
    }
    let portable_id = saved
        .get("record_portable_id")
        .and_then(Value::as_str)
        .ok_or(OperationError::Forbidden)?;
    let record_id = saved
        .get("record_id")
        .and_then(Value::as_str)
        .and_then(|id| id.parse::<i64>().ok())
        .ok_or(OperationError::Forbidden)?;
    if operation
        .id
        .as_deref()
        .is_some_and(|id| id != portable_id && id != record_id.to_string())
    {
        return Err(OperationError::Forbidden);
    }
    let record = health_event::Entity::find()
        .in_tenant(context.tenant.scope().household_id)
        .filter(health_event::Column::PortableId.eq(portable_id))
        .one(db)
        .await
        .map_err(database_error)?;
    let current_person_id = if let Some(record) = record.as_ref() {
        if record.id != record_id {
            return Err(OperationError::Forbidden);
        }
        record.person_id
    } else if operation.action == "delete" {
        let tombstone = api_tombstone::Entity::find()
            .in_tenant(context.tenant.scope().household_id)
            .filter(api_tombstone::Column::RecordType.eq("HealthEvent"))
            .filter(api_tombstone::Column::RecordPortableId.eq(portable_id))
            .all(db)
            .await
            .map_err(database_error)?
            .into_iter()
            .find(|row| {
                row.metadata["reassigned_to_person_portable_id"].is_null()
                    && row.metadata["record_id"].as_i64() == Some(record_id)
            })
            .ok_or(OperationError::Forbidden)?;
        let person_portable_id = tombstone
            .metadata
            .get("person_portable_id")
            .and_then(Value::as_str)
            .ok_or(OperationError::Forbidden)?;
        crate::models::access::person_queries::household_participants(
            context.tenant.scope().household_id,
        )
        .filter(person::Column::PortableId.eq(person_portable_id))
        .one(db)
        .await
        .map_err(database_error)?
        .ok_or(OperationError::Forbidden)?
        .id
    } else {
        return Err(OperationError::Forbidden);
    };
    let level = if operation.action == "create" {
        PersonAccess::Record
    } else {
        PersonAccess::Manage
    };
    if !access(db, context, current_person_id, level).await? {
        return Err(OperationError::Forbidden);
    }
    let versions = version::Entity::find()
        .filter(version::Column::HouseholdId.eq(context.tenant.scope().household_id))
        .filter(version::Column::ActorMembershipId.eq(context.tenant.membership().id))
        .filter(version::Column::RequestId.eq(original_request_id))
        .filter(version::Column::ItemType.eq("HealthEvent"))
        .filter(version::Column::ItemId.eq(record_id))
        .all(db)
        .await
        .map_err(database_error)?;
    let mut historical_person_ids = HashSet::new();
    for version in &versions {
        if let Some(object) = version.object.as_deref() {
            let object: Value =
                serde_json::from_str(object).map_err(|_| OperationError::Forbidden)?;
            if let Some(id) = object["person_id"].as_i64() {
                historical_person_ids.insert(id);
            }
        }
        if let Some(changes) = version.object_changes.as_deref() {
            let changes: Value =
                serde_json::from_str(changes).map_err(|_| OperationError::Forbidden)?;
            if let Some(values) = changes["person_id"].as_array() {
                for id in values.iter().filter_map(Value::as_i64) {
                    historical_person_ids.insert(id);
                }
            }
        }
    }
    if historical_person_ids.is_empty() {
        let unchanged = operation.action == "update"
            && saved.get("replayed").and_then(Value::as_bool) == Some(true)
            && record
                .as_ref()
                .is_some_and(|record| record.person_id == current_person_id);
        if !unchanged || !versions.is_empty() {
            return Err(OperationError::Forbidden);
        }
        let (_, current_etag) = representation(db, record.as_ref().unwrap()).await?;
        if saved.get("etag").and_then(Value::as_str) != Some(current_etag.as_str()) {
            return Err(OperationError::Forbidden);
        }
        historical_person_ids.insert(current_person_id);
    }
    for person_id in &historical_person_ids {
        if !access(db, context, *person_id, level).await? {
            return Err(OperationError::Forbidden);
        }
    }
    if let Some(id) = operation
        .attributes
        .get("person_id")
        .and_then(Value::as_str)
        && visible_person(db, context, id)
            .await?
            .is_none_or(|person| !historical_person_ids.contains(&person.id))
    {
        return Err(OperationError::Forbidden);
    }
    if let Some(ids) = operation
        .attributes
        .get("medication_ids")
        .and_then(Value::as_array)
    {
        for id in ids {
            let id = id.as_str().ok_or(OperationError::Forbidden)?;
            if visible_medication(db, context, id).await?.is_none() {
                return Err(OperationError::Forbidden);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod response_tests {
    use super::*;

    #[test]
    fn health_event_categories_keep_the_documented_wire_values() -> Result<(), serde_json::Error> {
        let illness: HealthEventKind = event_kind(0);
        let side_effect: HealthEventKind = event_kind(1);
        let moderate: Option<HealthEventSeverity> = severity(Some(1));
        let unspecified: Option<HealthEventSeverity> = severity(None);
        assert_eq!(serde_json::to_value(illness)?, "illness");
        assert_eq!(serde_json::to_value(side_effect)?, "suspected_side_effect");
        assert_eq!(serde_json::to_value(moderate)?, "moderate");
        assert_eq!(serde_json::to_value(unspecified)?, Value::Null);
        Ok(())
    }
}
