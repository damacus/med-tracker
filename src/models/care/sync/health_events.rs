use super::*;
use crate::models::care::health_events::{
    browser::care_zone,
    entries::{
        ordered_for_events, parse_date_text as parse_entry_date_text, parse_tags, parse_time_text,
        tags_from_json, to_view as entry_view, values as entry_values,
    },
    links::{
        condition_link_snapshot, condition_link_views_for_events, dose_link_snapshot,
        dose_link_views_for_events, relation_link_snapshot, relation_link_views_for_events,
        resolve_condition_for_event, verify_prn_take_eligibility,
    },
};
use crate::models::entities::{
    health_event_condition, health_event_dose_link, health_event_entry, health_event_relation,
    health_event_summary, version,
};
use crate::views::health_events::{
    HealthEvent, HealthEventEntry, HealthEventKind, HealthEventResponse, HealthEventSeverity,
    HealthEventSource,
};
use axum::http::StatusCode;
use chrono::{NaiveDate, NaiveTime};
use loco_rs::model::TenantQueryExt;
use sea_orm::{Condition, DatabaseTransaction, PaginatorTrait, QuerySelect};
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
) -> String {
    let links = links
        .iter()
        .map(|link| {
            json!({
                "id": link.id,
                "medication_id": link.medication_id,
                "medication_name": link.medication_name,
                "updated_at": link.updated_at
            })
        })
        .collect::<Vec<_>>();
    representation_etag(json!({"event": snapshot(record), "links": links}))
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

fn sync_error(status: StatusCode) -> OperationError {
    match status {
        StatusCode::BAD_REQUEST => OperationError::Validation {
            details: json!({"status": 400, "error": "Invalid request body"}),
        },
        StatusCode::FORBIDDEN => OperationError::Forbidden,
        StatusCode::NOT_FOUND => OperationError::NotFound,
        StatusCode::PRECONDITION_REQUIRED => OperationError::Conflict {
            code: "precondition_required".to_owned(),
            details: json!({"error": "If-Match header is required"}),
        },
        StatusCode::CONFLICT => OperationError::Conflict {
            code: "sync_conflict".to_owned(),
            details: json!({"error": "Record has changed since it was last read"}),
        },
        _ => OperationError::Validation {
            details: json!({"errors": {"health_event": ["is invalid"]}}),
        },
    }
}

#[derive(Clone, Default)]
pub(crate) struct Attributes {
    person_id: Option<String>,
    event_kind: Option<i32>,
    severity: Option<Option<i32>>,
    title: Option<String>,
    notes: Option<Option<String>>,
    started_on: Option<NaiveDate>,
    ended_on: Option<Option<NaiveDate>>,
    started_time: Option<Option<NaiveTime>>,
    ended_time: Option<Option<NaiveTime>>,
    time_zone: Option<Option<String>>,
    tags: Option<Vec<String>>,
    clinician_name: Option<Option<String>>,
    practice_name: Option<Option<String>>,
    source: Option<Option<String>>,
    action_taken: Option<Option<String>>,
    medical_help_sought: Option<bool>,
    medication_ids: Option<Vec<String>>,
    condition_ids: Option<Vec<String>>,
    related_health_event_ids: Option<Vec<String>>,
    medication_take_ids: Option<Vec<String>>,
}

fn parse_date(value: &Value) -> Result<NaiveDate, StatusCode> {
    let text = value.as_str().ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    parse_date_text(text)
}

fn parse_date_text(text: &str) -> Result<NaiveDate, StatusCode> {
    parse_entry_date_text(text, "date").map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)
}

fn parse_optional_date(value: &Value) -> Result<Option<NaiveDate>, StatusCode> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) if text.trim().is_empty() => Ok(None),
        Value::String(text) => parse_date_text(text).map(Some),
        _ => Err(StatusCode::UNPROCESSABLE_ENTITY),
    }
}

fn parse_optional_time(value: &Value) -> Result<Option<NaiveTime>, StatusCode> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) if text.trim().is_empty() => Ok(None),
        Value::String(text) => parse_time_text(text)
            .map(Some)
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY),
        _ => Err(StatusCode::UNPROCESSABLE_ENTITY),
    }
}

fn parse_optional_text(value: &Value) -> Result<Option<String>, StatusCode> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) => {
            let trimmed = text.trim();
            Ok((!trimmed.is_empty()).then(|| trimmed.to_owned()))
        }
        _ => Err(StatusCode::UNPROCESSABLE_ENTITY),
    }
}

fn parse_identifier_list(value: &Value) -> Result<Vec<String>, StatusCode> {
    let values = value.as_array().ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    let mut ids = Vec::with_capacity(values.len());
    let mut unique = HashSet::new();
    for item in values {
        let text = item.as_str().ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
        if !valid_identifier(text) || !unique.insert(text) {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        ids.push(text.to_owned());
    }
    Ok(ids)
}

fn parse_attributes(
    inner: &Map<String, Value>,
    create: bool,
    allow_empty: bool,
) -> Result<Attributes, StatusCode> {
    if (!allow_empty && inner.is_empty())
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
                    | "started_time"
                    | "ended_time"
                    | "time_zone"
                    | "tags"
                    | "clinician_name"
                    | "practice_name"
                    | "source"
                    | "action_taken"
                    | "medical_help_sought"
                    | "medication_ids"
                    | "condition_ids"
                    | "related_health_event_ids"
                    | "medication_take_ids"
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
        Some(Value::Null) => Some(None),
        Some(Value::String(value)) if value == "mild" => Some(Some(0)),
        Some(Value::String(value)) if value == "moderate" => Some(Some(1)),
        Some(Value::String(value)) if value == "severe" => Some(Some(2)),
        Some(_) => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        None => None,
    };
    let title = match inner.get("title") {
        Some(Value::String(value)) if !value.trim().is_empty() => Some(value.to_owned()),
        Some(_) => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        None => None,
    };
    let notes = inner
        .get("notes")
        .map(|v| match v {
            Value::Null => Ok(None),
            Value::String(text) => Ok(Some(text.to_owned())),
            _ => Err(StatusCode::UNPROCESSABLE_ENTITY),
        })
        .transpose()?;
    let started_on = inner.get("started_on").map(parse_date).transpose()?;
    let ended_on = inner.get("ended_on").map(parse_optional_date).transpose()?;
    let started_time = inner
        .get("started_time")
        .map(parse_optional_time)
        .transpose()?;
    let ended_time = inner
        .get("ended_time")
        .map(parse_optional_time)
        .transpose()?;
    let time_zone = inner
        .get("time_zone")
        .map(parse_optional_text)
        .transpose()?;
    let tags = inner
        .get("tags")
        .map(|v| parse_tags(v).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY))
        .transpose()?;
    let clinician_name = inner
        .get("clinician_name")
        .map(parse_optional_text)
        .transpose()?;
    let practice_name = inner
        .get("practice_name")
        .map(parse_optional_text)
        .transpose()?;
    let source = inner
        .get("source")
        .map(|v| match parse_optional_text(v)? {
            None => Ok(None),
            Some(text) => HealthEventSource::parse(&text)
                .map(|s| Some(s.as_str().to_owned()))
                .ok_or(StatusCode::UNPROCESSABLE_ENTITY),
        })
        .transpose()?;
    let action_taken = inner
        .get("action_taken")
        .map(parse_optional_text)
        .transpose()?;
    let medical_help_sought = match inner.get("medical_help_sought") {
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        None => None,
    };
    let medication_ids = inner
        .get("medication_ids")
        .map(parse_identifier_list)
        .transpose()?;
    let condition_ids = inner
        .get("condition_ids")
        .map(parse_identifier_list)
        .transpose()?;
    let related_health_event_ids = inner
        .get("related_health_event_ids")
        .map(parse_identifier_list)
        .transpose()?;
    let medication_take_ids = inner
        .get("medication_take_ids")
        .map(parse_identifier_list)
        .transpose()?;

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
        started_time,
        ended_time,
        time_zone,
        tags,
        clinician_name,
        practice_name,
        source,
        action_taken,
        medical_help_sought,
        medication_ids,
        condition_ids,
        related_health_event_ids,
        medication_take_ids,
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
    Close,
    Delete,
    Other,
}

impl HealthAction {
    fn from_str(action: &str) -> Self {
        match action {
            "create" => Self::Create,
            "update" => Self::Update,
            "close" => Self::Close,
            "delete" => Self::Delete,
            _ => Self::Other,
        }
    }
}

impl HealthInput {
    pub(crate) fn from_operation(operation: &Operation) -> Self {
        let action = HealthAction::from_str(&operation.action);
        Self {
            action,
            id: operation.id.clone(),
            if_match: operation.if_match.clone(),
            attributes: parse_attributes(
                &operation.attributes,
                matches!(action, HealthAction::Create),
                matches!(action, HealthAction::Close),
            ),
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
            attributes: parse_attributes(fields, id.is_none(), false),
            empty_attributes: fields.is_empty(),
        })
    }

    pub(crate) fn close_from_api(
        body: Option<&Value>,
        id: &str,
        if_match: Option<&str>,
    ) -> Result<Self, OperationError> {
        let attrs = match body {
            None | Some(Value::Null) => Ok(Attributes::default()),
            Some(Value::Object(map)) if map.is_empty() => Ok(Attributes::default()),
            Some(value) => {
                let fields = value
                    .as_object()
                    .filter(|outer| outer.len() == 1)
                    .and_then(|outer| outer.get("health_event"))
                    .and_then(Value::as_object)
                    .ok_or_else(|| sync_error(StatusCode::BAD_REQUEST))?;
                parse_attributes(fields, false, true)
            }
        };
        Ok(Self {
            action: HealthAction::Close,
            id: Some(id.to_owned()),
            if_match: if_match.map(str::to_owned),
            attributes: attrs,
            empty_attributes: false,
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
        let opt_trimmed = |key: &str| -> Option<String> {
            let s = field(key).trim();
            (!s.is_empty()).then(|| s.to_owned())
        };
        let attributes = (|| {
            let event_kind = match field("event_kind") {
                "illness" => Some(0),
                "suspected_side_effect" => Some(1),
                _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
            };
            let severity = match field("severity") {
                "" => Some(None),
                "mild" => Some(Some(0)),
                "moderate" => Some(Some(1)),
                "severe" => Some(Some(2)),
                _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
            };
            let title = (!field("title").trim().is_empty())
                .then(|| field("title").to_owned())
                .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
            let started_on = parse_date_text(field("started_on"))?;
            let ended_on = if ongoing {
                Some(None)
            } else {
                Some(Some(parse_date_text(field("ended_on"))?))
            };
            let started_time = if field("started_time").trim().is_empty() {
                draft.contains_key("started_time").then_some(None)
            } else {
                Some(Some(
                    parse_time_text(field("started_time"))
                        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?,
                ))
            };
            let ended_time = if ongoing || field("ended_time").trim().is_empty() {
                (ongoing || draft.contains_key("ended_time")).then_some(None)
            } else {
                Some(Some(
                    parse_time_text(field("ended_time"))
                        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?,
                ))
            };
            let tags = draft.get("tags").map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            });
            let source = match draft.get("source") {
                None => None,
                Some(raw) if raw.trim().is_empty() => Some(None),
                Some(raw) => Some(Some(
                    HealthEventSource::parse(raw.trim())
                        .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?
                        .as_str()
                        .to_owned(),
                )),
            };
            Ok(Attributes {
                person_id: Some(person_id.to_string()),
                event_kind,
                severity,
                title: Some(title),
                notes: Some(Some(field("notes").to_owned())),
                started_on: Some(started_on),
                ended_on,
                started_time,
                ended_time,
                time_zone: draft
                    .contains_key("time_zone")
                    .then(|| opt_trimmed("time_zone")),
                tags,
                clinician_name: draft
                    .contains_key("clinician_name")
                    .then(|| opt_trimmed("clinician_name")),
                practice_name: draft
                    .contains_key("practice_name")
                    .then(|| opt_trimmed("practice_name")),
                source,
                action_taken: None,
                medical_help_sought: None,
                medication_ids: None,
                condition_ids: None,
                related_health_event_ids: None,
                medication_take_ids: None,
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

    pub(crate) fn close_browser(
        id: &str,
        if_match: String,
        ended_on: NaiveDate,
        ended_time: Option<NaiveTime>,
    ) -> Self {
        Self {
            action: HealthAction::Close,
            id: Some(id.to_owned()),
            if_match: Some(if_match),
            attributes: Ok(Attributes {
                ended_on: Some(Some(ended_on)),
                ended_time: Some(ended_time),
                ..Default::default()
            }),
            empty_attributes: false,
        }
    }

    pub(crate) fn delete(id: &str, if_match: Option<String>) -> Self {
        Self {
            action: HealthAction::Delete,
            id: Some(id.to_owned()),
            if_match,
            attributes: Err(StatusCode::UNPROCESSABLE_ENTITY),
            empty_attributes: true,
        }
    }
}

pub(crate) fn event_kind(value: i32) -> HealthEventKind {
    match value {
        1 => HealthEventKind::SuspectedSideEffect,
        _ => HealthEventKind::Illness,
    }
}

pub(crate) fn severity(value: Option<i32>) -> Option<HealthEventSeverity> {
    value.map(|value| match value {
        2 => HealthEventSeverity::Severe,
        1 => HealthEventSeverity::Moderate,
        _ => HealthEventSeverity::Mild,
    })
}

pub(crate) fn snapshot(record: &health_event::Model) -> Value {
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
        "started_time": record.started_time.map(|t| t.format("%H:%M:%S").to_string()),
        "ended_time": record.ended_time.map(|t| t.format("%H:%M:%S").to_string()),
        "time_zone": record.time_zone,
        "tags": record.tags,
        "clinician_name": record.clinician_name,
        "practice_name": record.practice_name,
        "source": record.source,
        "action_taken": record.action_taken,
        "medical_help_sought": record.medical_help_sought,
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
        .await?;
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
    let household_id = records[0].household_id;
    let event_ids = records.iter().map(|record| record.id).collect::<Vec<_>>();
    let person_ids = records
        .iter()
        .map(|record| record.person_id)
        .collect::<Vec<_>>();
    let people = person_portable_ids(db, person_ids).await?;
    let links = health_event_medication::Entity::find()
        .in_tenant(household_id)
        .filter(health_event_medication::Column::HealthEventId.is_in(event_ids.clone()))
        .order_by_asc(health_event_medication::Column::Id)
        .all(db)
        .await?;
    let linked = linked_medication_ids(db, links.iter()).await?;
    let entry_rows = ordered_for_events(db, household_id, &event_ids).await?;
    let entry_views = entry_values(db, &entry_rows).await?;
    project_values(
        db,
        records,
        household_id,
        &event_ids,
        people,
        linked,
        entry_views,
    )
    .await
}

pub(in crate::models::care) struct EpisodeSubject<'a> {
    pub person: &'a crate::views::people::Person,
    pub has_links: bool,
}

pub(in crate::models::care) async fn value_for_show(
    db: &DatabaseTransaction,
    record: &health_event::Model,
    medication_links: &[health_event_medication::Model],
    subject: Option<EpisodeSubject<'_>>,
) -> Result<HealthEvent, OperationError> {
    let household_id = record.household_id;
    let event_ids = [record.id];
    let links = medication_links
        .iter()
        .filter(|link| link.health_event_id == record.id && link.household_id == household_id);
    let linked = linked_medication_ids(db, links).await?;
    let entry_rows = ordered_for_events(db, household_id, &event_ids).await?;
    let people = if let Some(ref subject) = subject {
        let person = subject.person;
        if person.id != record.person_id
            || entry_rows.iter().any(|entry| entry.person_id != person.id)
        {
            return Err(OperationError::NotFound);
        }
        HashMap::from([(person.id, person.portable_id.clone())])
    } else {
        let person_ids = std::iter::once(record.person_id)
            .chain(entry_rows.iter().map(|entry| entry.person_id))
            .collect::<HashSet<_>>();
        person_portable_ids(db, person_ids).await?
    };
    let entry_views = entry_rows
        .iter()
        .map(|entry| {
            entry_view(
                entry,
                record.portable_id.clone(),
                people.get(&entry.person_id).cloned(),
            )
        })
        .collect();
    let linked_event_ids: &[i64] = if subject.is_none_or(|subject| subject.has_links) {
        &event_ids
    } else {
        &[]
    };
    project_values(
        db,
        std::slice::from_ref(record),
        household_id,
        linked_event_ids,
        people,
        linked,
        entry_views,
    )
    .await?
    .into_iter()
    .next()
    .ok_or(OperationError::Unavailable)
}

async fn person_portable_ids(
    db: &DatabaseTransaction,
    person_ids: impl IntoIterator<Item = i64>,
) -> Result<HashMap<i64, String>, OperationError> {
    Ok(person::Entity::find()
        .filter(person::Column::Id.is_in(person_ids))
        .all(db)
        .await?
        .into_iter()
        .map(|person| (person.id, person.portable_id))
        .collect())
}

async fn linked_medication_ids<'a>(
    db: &DatabaseTransaction,
    links: impl Iterator<Item = &'a health_event_medication::Model> + Clone,
) -> Result<HashMap<i64, Vec<(i64, String)>>, OperationError> {
    let medication_ids = links
        .clone()
        .filter_map(|link| link.medication_id)
        .collect::<Vec<_>>();
    let medications = if medication_ids.is_empty() {
        HashMap::new()
    } else {
        medication::Entity::find()
            .filter(medication::Column::Id.is_in(medication_ids))
            .all(db)
            .await?
            .into_iter()
            .map(|medication| (medication.id, medication.portable_id))
            .collect::<HashMap<_, _>>()
    };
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

    Ok(linked)
}

async fn project_values(
    db: &DatabaseTransaction,
    records: &[health_event::Model],
    household_id: i64,
    event_ids: &[i64],
    people: HashMap<i64, String>,
    mut linked: HashMap<i64, Vec<(i64, String)>>,
    entry_views: Vec<HealthEventEntry>,
) -> Result<Vec<HealthEvent>, OperationError> {
    let mut entries_by_event: HashMap<i64, Vec<_>> = HashMap::new();
    for entry in entry_views {
        entries_by_event
            .entry(entry.health_event_id)
            .or_default()
            .push(entry);
    }
    let mut conditions_by_event =
        condition_link_views_for_events(db, household_id, event_ids).await?;
    let mut relations_by_event =
        relation_link_views_for_events(db, household_id, event_ids).await?;
    let mut dose_links_by_event = dose_link_views_for_events(db, household_id, event_ids).await?;

    Ok(records
        .iter()
        .map(|record| {
            let associated = linked.remove(&record.id).unwrap_or_default();
            let medication_ids = associated.iter().map(|(id, _)| *id).collect::<Vec<_>>();
            let medication_portable_ids = associated
                .into_iter()
                .map(|(_, portable_id)| portable_id)
                .collect::<Vec<_>>();
            let event_entries = entries_by_event.remove(&record.id).unwrap_or_default();
            let entry_count = event_entries.len();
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
                started_time: record
                    .started_time
                    .map(|time| time.format("%H:%M:%S").to_string()),
                ended_time: record
                    .ended_time
                    .map(|time| time.format("%H:%M:%S").to_string()),
                time_zone: record.time_zone.clone(),
                ongoing: record.ended_on.is_none(),
                tags: tags_from_json(&record.tags),
                clinician_name: record.clinician_name.clone(),
                practice_name: record.practice_name.clone(),
                source: record.source.as_deref().and_then(HealthEventSource::parse),
                action_taken: record.action_taken.clone(),
                medical_help_sought: record.medical_help_sought,
                entry_count,
                entries: event_entries,
                conditions: conditions_by_event.remove(&record.id).unwrap_or_default(),
                related_episodes: relations_by_event.remove(&record.id).unwrap_or_default(),
                dose_links: dose_links_by_event.remove(&record.id).unwrap_or_default(),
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

pub(crate) fn response_etag(response: &HealthEventResponse) -> Result<String, OperationError> {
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
    let query = access::person_queries::household_participants(context.tenant.scope().household_id);
    let query = if let Ok(id) = id.parse::<i64>() {
        query.filter(person::Column::Id.eq(id))
    } else {
        query.filter(person::Column::PortableId.eq(id))
    };
    let found = query.one(db).await?;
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
    lock: bool,
) -> Result<Option<health_event::Model>, OperationError> {
    if !valid_identifier(id) {
        return Ok(None);
    }
    let mut query = health_event::Entity::find().in_tenant(context.tenant.scope().household_id);
    if lock {
        query = query.lock_exclusive();
    }
    query = if let Ok(id) = id.parse::<i64>() {
        query.filter(health_event::Column::Id.eq(id))
    } else {
        query.filter(health_event::Column::PortableId.eq(id))
    };
    let found = query.one(db).await?;
    let Some(found) = found else {
        return Ok(None);
    };
    if access(db, context, found.person_id, PersonAccess::View).await? {
        Ok(Some(found))
    } else {
        Ok(None)
    }
}

async fn has_child_records(
    db: &DatabaseTransaction,
    household_id: i64,
    event_id: i64,
) -> Result<bool, OperationError> {
    if health_event_entry::Entity::find()
        .in_tenant(household_id)
        .filter(health_event_entry::Column::HealthEventId.eq(event_id))
        .count(db)
        .await?
        > 0
    {
        return Ok(true);
    }
    if health_event_condition::Entity::find()
        .in_tenant(household_id)
        .filter(health_event_condition::Column::HealthEventId.eq(event_id))
        .count(db)
        .await?
        > 0
    {
        return Ok(true);
    }
    if health_event_dose_link::Entity::find()
        .in_tenant(household_id)
        .filter(health_event_dose_link::Column::HealthEventId.eq(event_id))
        .count(db)
        .await?
        > 0
    {
        return Ok(true);
    }
    if health_event_relation::Entity::find()
        .in_tenant(household_id)
        .filter(
            Condition::any()
                .add(health_event_relation::Column::HealthEventId.eq(event_id))
                .add(health_event_relation::Column::RelatedHealthEventId.eq(event_id)),
        )
        .count(db)
        .await?
        > 0
    {
        return Ok(true);
    }
    Ok(false)
}

fn validate_dates_and_times(
    started_on: NaiveDate,
    ended_on: Option<NaiveDate>,
    started_time: Option<NaiveTime>,
    ended_time: Option<NaiveTime>,
) -> Result<(), OperationError> {
    if ended_time.is_some() && ended_on.is_none() {
        return Err(sync_error(StatusCode::UNPROCESSABLE_ENTITY));
    }
    if let Some(end) = ended_on {
        if end < started_on {
            return Err(sync_error(StatusCode::UNPROCESSABLE_ENTITY));
        }
        if end == started_on
            && let (Some(st), Some(et)) = (started_time, ended_time)
            && et < st
        {
            return Err(sync_error(StatusCode::UNPROCESSABLE_ENTITY));
        }
    }
    Ok(())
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
    .await?;
    Ok(())
}

async fn episode_zone(
    tenant: &TenantTransaction,
    existing: Option<String>,
    has_recorded_time: bool,
) -> Result<Option<String>, OperationError> {
    if existing.is_none() && has_recorded_time {
        return Ok(Some(care_zone(tenant).await?.name().to_owned()));
    }
    Ok(existing)
}

fn validate_journal_dates(
    entries: &[crate::views::health_events::HealthEventEntry],
    started_on: NaiveDate,
    ended_on: Option<NaiveDate>,
) -> Result<(), OperationError> {
    let first_day = started_on.to_string();
    let last_day = ended_on.map(|date| date.to_string());
    if entries.iter().any(|entry| {
        entry.occurred_on < first_day
            || last_day
                .as_ref()
                .is_some_and(|date| &entry.occurred_on > date)
    }) {
        return Err(sync_error(StatusCode::UNPROCESSABLE_ENTITY));
    }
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
        .await?;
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
            .await?;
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
            .await?;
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
        let ended_on = attrs.ended_on.flatten();
        let started_time = attrs.started_time.flatten();
        let ended_time = attrs.ended_time.flatten();
        validate_dates_and_times(started_on, ended_on, started_time, ended_time)?;

        let time_zone = episode_zone(
            context.tenant,
            attrs.time_zone.flatten(),
            started_time.is_some() || ended_time.is_some(),
        )
        .await?;

        let mut verified_takes = Vec::new();
        for take_id in attrs.medication_take_ids.as_deref().unwrap_or(&[]) {
            let res = match verify_prn_take_eligibility(db, household_id, person.id, take_id).await
            {
                Ok(v) => v,
                Err(OperationError::NotFound) => {
                    return Err(sync_error(StatusCode::UNPROCESSABLE_ENTITY));
                }
                Err(e) => return Err(e),
            };
            verified_takes.push(res.0);
        }
        let mut verified_conditions = Vec::new();
        for cond_id in attrs.condition_ids.as_deref().unwrap_or(&[]) {
            let cond = resolve_condition_for_event(db, household_id, person.id, cond_id).await?;
            verified_conditions.push(cond);
        }
        let mut verified_related = Vec::new();
        for rel_id in attrs.related_health_event_ids.as_deref().unwrap_or(&[]) {
            let rel = visible_event(db, context, rel_id, false)
                .await?
                .ok_or_else(|| sync_error(StatusCode::NOT_FOUND))?;
            if rel.person_id != person.id {
                return Err(sync_error(StatusCode::UNPROCESSABLE_ENTITY));
            }
            verified_related.push(rel);
        }

        let now = Utc::now().naive_utc();
        let record = health_event::ActiveModel {
            household_id: Set(household_id),
            person_id: Set(person.id),
            portable_id: Set(Uuid::new_v4().to_string()),
            event_kind: Set(attrs.event_kind.unwrap()),
            severity: Set(attrs.severity.flatten()),
            title: Set(attrs.title.unwrap()),
            notes: Set(attrs.notes.flatten()),
            started_on: Set(started_on),
            ended_on: Set(ended_on),
            started_time: Set(started_time),
            ended_time: Set(ended_time),
            time_zone: Set(time_zone),
            tags: Set(json!(attrs.tags.unwrap_or_default())),
            clinician_name: Set(attrs.clinician_name.flatten()),
            practice_name: Set(attrs.practice_name.flatten()),
            source: Set(attrs.source.flatten()),
            action_taken: Set(context
                .browser
                .and_then(|input| input.action_taken.clone())
                .or_else(|| attrs.action_taken.flatten())),
            medical_help_sought: Set(context
                .browser
                .map_or(attrs.medical_help_sought.unwrap_or(false), |input| {
                    input.medical_help_sought
                })),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(db)
        .await?;
        set_medications(db, context, record.id, &selected).await?;

        for take in verified_takes {
            let link = health_event_dose_link::ActiveModel {
                household_id: Set(household_id),
                person_id: Set(person.id),
                health_event_id: Set(record.id),
                medication_take_id: Set(take.id),
                entry_id: Set(None),
                reason: Set(None),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(db)
            .await?;
            record_version(
                context,
                "HealthEventDoseLink",
                link.id,
                "create",
                None,
                Some(dose_link_snapshot(&link)),
            )
            .await?;
            record_change(
                db,
                context,
                request_id,
                SyncRecord {
                    record_type: "HealthEventDoseLink",
                    record_id: link.id,
                    portable_id: &link.id.to_string(),
                    action: "create",
                    person_portable_id: Some(&person.portable_id),
                },
            )
            .await?;
        }
        for cond in verified_conditions {
            let link = health_event_condition::ActiveModel {
                household_id: Set(household_id),
                person_id: Set(person.id),
                health_event_id: Set(record.id),
                condition_id: Set(cond.id),
                notes: Set(None),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(db)
            .await?;
            record_version(
                context,
                "HealthEventCondition",
                link.id,
                "create",
                None,
                Some(condition_link_snapshot(&link)),
            )
            .await?;
            record_change(
                db,
                context,
                request_id,
                SyncRecord {
                    record_type: "HealthEventCondition",
                    record_id: link.id,
                    portable_id: &link.id.to_string(),
                    action: "create",
                    person_portable_id: Some(&person.portable_id),
                },
            )
            .await?;
        }
        for rel in verified_related {
            let link = health_event_relation::ActiveModel {
                household_id: Set(household_id),
                person_id: Set(person.id),
                health_event_id: Set(record.id),
                related_health_event_id: Set(rel.id),
                relation_kind: Set(2),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(db)
            .await?;
            record_version(
                context,
                "HealthEventRelation",
                link.id,
                "create",
                None,
                Some(relation_link_snapshot(&link)),
            )
            .await?;
            record_change(
                db,
                context,
                request_id,
                SyncRecord {
                    record_type: "HealthEventRelation",
                    record_id: link.id,
                    portable_id: &link.id.to_string(),
                    action: "create",
                    person_portable_id: Some(&person.portable_id),
                },
            )
            .await?;
        }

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
    let record = visible_event(db, context, id, true)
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
        .await?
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
                if requested.id != record.person_id
                    && has_child_records(db, household_id, record.id).await?
                {
                    return Err(sync_error(StatusCode::UNPROCESSABLE_ENTITY));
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
                attrs.ended_on.unwrap_or(record.ended_on)
            };
            let started_time = attrs.started_time.unwrap_or(record.started_time);
            let ended_time = if ended_on.is_none() {
                None
            } else {
                attrs.ended_time.unwrap_or(record.ended_time)
            };
            validate_dates_and_times(started_on, ended_on, started_time, ended_time)?;

            let severity = attrs.severity.unwrap_or(record.severity);
            let action_taken = context.browser.map_or_else(
                || {
                    attrs
                        .action_taken
                        .unwrap_or_else(|| record.action_taken.clone())
                },
                |input| input.action_taken.clone(),
            );
            let medical_help_sought = context.browser.map_or(
                attrs
                    .medical_help_sought
                    .unwrap_or(record.medical_help_sought),
                |input| input.medical_help_sought,
            );
            let time_zone = episode_zone(
                context.tenant,
                attrs.time_zone.unwrap_or_else(|| record.time_zone.clone()),
                (record.started_time.is_none() && started_time.is_some())
                    || (record.ended_time.is_none() && ended_time.is_some()),
            )
            .await?;
            let tags_json = attrs
                .tags
                .map(|t| json!(t))
                .unwrap_or_else(|| record.tags.clone());
            let clinician_name = attrs
                .clinician_name
                .unwrap_or_else(|| record.clinician_name.clone());
            let practice_name = attrs
                .practice_name
                .unwrap_or_else(|| record.practice_name.clone());
            let source = attrs.source.unwrap_or_else(|| record.source.clone());
            let title = attrs.title.unwrap_or_else(|| record.title.clone());
            let notes = attrs.notes.unwrap_or_else(|| record.notes.clone());
            let event_kind_val = attrs.event_kind.unwrap_or(record.event_kind);

            validate_journal_dates(&current.data.entries, started_on, ended_on)?;
            let selected_ids = selected
                .as_ref()
                .map(|rows| rows.iter().map(|row| row.id).collect::<HashSet<_>>());
            let mut previous_ids = health_event_medication::Entity::find()
                .filter(health_event_medication::Column::HealthEventId.eq(record.id))
                .all(db)
                .await?
                .into_iter()
                .filter_map(|link| link.medication_id)
                .collect::<HashSet<_>>();
            if let Some(input) = context.browser {
                previous_ids.retain(|id| input.editable_medication_ids.contains(id));
            }
            let unchanged = target_person.id == record.person_id
                && event_kind_val == record.event_kind
                && severity == record.severity
                && action_taken == record.action_taken
                && medical_help_sought == record.medical_help_sought
                && title == record.title
                && notes == record.notes
                && started_on == record.started_on
                && ended_on == record.ended_on
                && started_time == record.started_time
                && ended_time == record.ended_time
                && time_zone == record.time_zone
                && tags_json == record.tags
                && clinician_name == record.clinician_name
                && practice_name == record.practice_name
                && source == record.source
                && selected_ids.as_ref().is_none_or(|ids| ids == &previous_ids);
            let updated = if unchanged {
                record
            } else {
                let before = audit_snapshot(db, &record).await?;
                let mut active = record.clone().into_active_model();
                active.person_id = Set(target_person.id);
                active.event_kind = Set(event_kind_val);
                active.severity = Set(severity);
                active.title = Set(title);
                active.notes = Set(notes);
                active.started_on = Set(started_on);
                active.ended_on = Set(ended_on);
                active.started_time = Set(started_time);
                active.ended_time = Set(ended_time);
                active.time_zone = Set(time_zone);
                active.tags = Set(tags_json);
                active.clinician_name = Set(clinician_name);
                active.practice_name = Set(practice_name);
                active.source = Set(source);
                active.action_taken = Set(action_taken);
                active.medical_help_sought = Set(medical_help_sought);
                active.updated_at = Set(Utc::now().naive_utc());
                let updated = active.update(db).await?;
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
        HealthAction::Close => {
            let attrs = input
                .attributes
                .as_ref()
                .map_err(|error| sync_error(*error))?
                .clone();
            let ended_on = match attrs.ended_on.flatten() {
                Some(date) => date,
                None => Utc::now()
                    .with_timezone(&care_zone(context.tenant).await?)
                    .date_naive(),
            };
            let ended_time = attrs.ended_time.unwrap_or(record.ended_time);
            validate_dates_and_times(
                record.started_on,
                Some(ended_on),
                record.started_time,
                ended_time,
            )?;
            validate_journal_dates(&current.data.entries, record.started_on, Some(ended_on))?;
            let time_zone = episode_zone(
                context.tenant,
                attrs.time_zone.unwrap_or_else(|| record.time_zone.clone()),
                ended_time.is_some() && record.ended_time.is_none(),
            )
            .await?;
            let notes = attrs.notes.unwrap_or_else(|| record.notes.clone());
            let action_taken = attrs
                .action_taken
                .unwrap_or_else(|| record.action_taken.clone());
            let before = audit_snapshot(db, &record).await?;
            let mut active = record.into_active_model();
            active.time_zone = Set(time_zone);
            active.ended_on = Set(Some(ended_on));
            active.ended_time = Set(ended_time);
            active.notes = Set(notes);
            active.action_taken = Set(action_taken);
            active.updated_at = Set(Utc::now().naive_utc());
            let updated = active.update(db).await?;
            record_version(
                context,
                "HealthEvent",
                updated.id,
                "update",
                Some(before),
                Some(audit_snapshot(db, &updated).await?),
            )
            .await?;
            record_change(
                db,
                context,
                request_id,
                SyncRecord {
                    record_type: "HealthEvent",
                    record_id: updated.id,
                    portable_id: &updated.portable_id,
                    action: "update",
                    person_portable_id: Some(&person.portable_id),
                },
            )
            .await?;
            let (_, etag) = representation(db, &updated).await?;
            Ok(HealthWritten {
                record: updated.clone(),
                result: SyncResult {
                    record_type: "HealthEvent",
                    record_id: Some(updated.id.to_string()),
                    record_portable_id: Some(updated.portable_id),
                    etag: Some(etag),
                    replayed: Some(false),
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
                .in_tenant(household_id)
                .filter(health_event_medication::Column::HealthEventId.eq(record.id))
                .exec(db)
                .await?;
            health_event_dose_link::Entity::delete_many()
                .in_tenant(household_id)
                .filter(health_event_dose_link::Column::HealthEventId.eq(record.id))
                .exec(db)
                .await?;
            health_event_condition::Entity::delete_many()
                .in_tenant(household_id)
                .filter(health_event_condition::Column::HealthEventId.eq(record.id))
                .exec(db)
                .await?;
            health_event_relation::Entity::delete_many()
                .in_tenant(household_id)
                .filter(
                    Condition::any()
                        .add(health_event_relation::Column::HealthEventId.eq(record.id))
                        .add(health_event_relation::Column::RelatedHealthEventId.eq(record.id)),
                )
                .exec(db)
                .await?;
            health_event_summary::Entity::delete_many()
                .in_tenant(household_id)
                .filter(health_event_summary::Column::HealthEventId.eq(record.id))
                .exec(db)
                .await?;
            health_event::Entity::delete_by_id(record.id)
                .exec(db)
                .await?;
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
            .await?;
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
        .await?;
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
            .await?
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
        .await?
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
        .await?;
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
