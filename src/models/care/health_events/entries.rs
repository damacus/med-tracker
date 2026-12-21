use super::care_actions;
use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    care::{administration::persistence::record_version_as, doses, sync},
    entities::{health_event, health_event_dose_link, health_event_entry, person},
    errors::OperationError,
    identity::credentials::CredentialProvenance,
};
use crate::views::health_events::{
    HealthEventEntry, HealthEventEntryCollectionResponse, HealthEventEntryKind,
    HealthEventEntryResponse, HealthEventResponse, HealthEventSeverity,
};
use chrono::{NaiveDate, NaiveTime, Utc};
use chrono_tz::Tz;
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseTransaction, EntityTrait, IntoActiveModel, Order,
    QueryFilter, QueryOrder, QuerySelect, Set, sea_query::NullOrdering,
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Clone, Default)]
pub(crate) struct EntryAttributes {
    pub entry_kind: Option<HealthEventEntryKind>,
    pub occurred_on: Option<NaiveDate>,
    pub occurred_time: Option<Option<NaiveTime>>,
    pub time_zone: Option<Option<String>>,
    pub title: Option<Option<String>>,
    pub body: Option<Option<String>>,
    pub severity: Option<Option<HealthEventSeverity>>,
    pub measurement_kind: Option<Option<String>>,
    pub measurement_value: Option<Option<String>>,
    pub measurement_unit: Option<Option<String>>,
    pub measurement_source: Option<Option<String>>,
    pub contact_kind: Option<Option<String>>,
    pub clinician_name: Option<Option<String>>,
    pub practice_name: Option<Option<String>>,
    pub action_taken: Option<Option<String>>,
    pub care_action: Option<Option<care_actions::Selection>>,
    pub source: Option<Option<String>>,
    pub tags: Option<Vec<String>>,
    pub health_event_id: Option<String>,
}

pub(super) fn validation_err(field: &str, message: &str) -> OperationError {
    OperationError::Validation {
        details: json!({"errors":{field:[message]}}),
    }
}

pub(crate) fn parse_time_text(text: &str) -> Result<NaiveTime, OperationError> {
    let trimmed = text.trim();
    if trimmed.len() == 5 {
        if trimmed.as_bytes()[2] != b':' {
            return Err(validation_err("time", "must be HH:MM or HH:MM:SS"));
        }
        return NaiveTime::parse_from_str(trimmed, "%H:%M")
            .map_err(|_| validation_err("time", "must be HH:MM or HH:MM:SS"));
    }
    if trimmed.len() == 8 {
        if trimmed.as_bytes()[2] != b':' || trimmed.as_bytes()[5] != b':' {
            return Err(validation_err("time", "must be HH:MM or HH:MM:SS"));
        }
        return NaiveTime::parse_from_str(trimmed, "%H:%M:%S")
            .map_err(|_| validation_err("time", "must be HH:MM or HH:MM:SS"));
    }
    Err(validation_err("time", "must be HH:MM or HH:MM:SS"))
}

pub(crate) fn parse_date_text(text: &str, field: &str) -> Result<NaiveDate, OperationError> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(validation_err(field, "must be YYYY-MM-DD"));
    }
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map_err(|_| validation_err(field, "must be YYYY-MM-DD"))
}

fn optional_trimmed(value: &Value, field: &str) -> Result<Option<String>, OperationError> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) => {
            let trimmed = text.trim();
            Ok((!trimmed.is_empty()).then(|| trimmed.to_owned()))
        }
        _ => Err(validation_err(field, "must be a string or null")),
    }
}

fn optional_time(value: &Value, field: &str) -> Result<Option<NaiveTime>, OperationError> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) if text.trim().is_empty() => Ok(None),
        Value::String(text) => parse_time_text(text).map(Some),
        _ => Err(validation_err(field, "must be HH:MM or HH:MM:SS or null")),
    }
}

pub(crate) fn parse_tags(value: &Value) -> Result<Vec<String>, OperationError> {
    let items = value
        .as_array()
        .ok_or_else(|| validation_err("tags", "must be an array of strings"))?;
    let mut out = Vec::with_capacity(items.len());
    let mut seen = HashSet::new();
    for item in items {
        let raw = item
            .as_str()
            .ok_or_else(|| validation_err("tags", "must be an array of strings"))?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(validation_err("tags", "must not contain blank tags"));
        }
        if seen.insert(trimmed.to_owned()) {
            out.push(trimmed.to_owned());
        }
    }
    Ok(out)
}

pub(crate) fn parse_attributes(
    fields: &Map<String, Value>,
    create: bool,
    require_event_ref: bool,
) -> Result<EntryAttributes, OperationError> {
    if fields.is_empty()
        || fields.keys().any(|key| {
            !matches!(
                key.as_str(),
                "health_event_id"
                    | "entry_kind"
                    | "occurred_on"
                    | "occurred_time"
                    | "time_zone"
                    | "title"
                    | "body"
                    | "severity"
                    | "measurement_kind"
                    | "measurement_value"
                    | "measurement_unit"
                    | "measurement_source"
                    | "contact_kind"
                    | "clinician_name"
                    | "practice_name"
                    | "action_taken"
                    | "care_action"
                    | "source"
                    | "tags"
            )
        })
    {
        return Err(validation_err(
            "health_event_entry",
            "contains unsupported fields",
        ));
    }

    let health_event_id = match fields.get("health_event_id") {
        Some(Value::String(text)) if doses::valid_identifier(text) => Some(text.clone()),
        Some(_) => return Err(validation_err("health_event_id", "is invalid")),
        None => None,
    };
    let entry_kind = match fields.get("entry_kind") {
        Some(Value::String(text)) => Some(
            HealthEventEntryKind::parse(text)
                .ok_or_else(|| validation_err("entry_kind", "is invalid"))?,
        ),
        Some(_) => return Err(validation_err("entry_kind", "is invalid")),
        None => None,
    };
    let occurred_on = match fields.get("occurred_on") {
        Some(Value::String(text)) => Some(parse_date_text(text, "occurred_on")?),
        Some(_) => return Err(validation_err("occurred_on", "must be YYYY-MM-DD")),
        None => None,
    };
    let occurred_time = fields
        .get("occurred_time")
        .map(|v| optional_time(v, "occurred_time"))
        .transpose()?;
    let time_zone = fields
        .get("time_zone")
        .map(|v| optional_trimmed(v, "time_zone"))
        .transpose()?;
    let title = fields
        .get("title")
        .map(|v| optional_trimmed(v, "title"))
        .transpose()?;
    let body = fields
        .get("body")
        .map(|value| match value {
            Value::Null => Ok(None),
            Value::String(text) if !text.contains('\0') && text.chars().count() <= 10_000 => {
                let body = text.replace("\r\n", "\n").replace('\r', "\n");
                Ok((!body.trim().is_empty()).then_some(body))
            }
            _ => Err(validation_err(
                "body",
                "must be valid text of at most 10,000 characters",
            )),
        })
        .transpose()?;
    let severity = match fields.get("severity") {
        Some(Value::Null) => Some(None),
        Some(Value::String(text)) => {
            let sev = match text.as_str() {
                "mild" => HealthEventSeverity::Mild,
                "moderate" => HealthEventSeverity::Moderate,
                "severe" => HealthEventSeverity::Severe,
                _ => return Err(validation_err("severity", "is invalid")),
            };
            Some(Some(sev))
        }
        Some(_) => return Err(validation_err("severity", "is invalid")),
        None => None,
    };
    let measurement_kind = fields
        .get("measurement_kind")
        .map(|v| optional_trimmed(v, "measurement_kind"))
        .transpose()?;
    let measurement_value = fields
        .get("measurement_value")
        .map(|v| optional_trimmed(v, "measurement_value"))
        .transpose()?;
    let measurement_unit = fields
        .get("measurement_unit")
        .map(|v| optional_trimmed(v, "measurement_unit"))
        .transpose()?;
    let measurement_source = fields
        .get("measurement_source")
        .map(|v| -> Result<Option<String>, OperationError> {
            let opt = optional_trimmed(v, "measurement_source")?;
            if let Some(ref s) = opt
                && !matches!(s.as_str(), "manual" | "device" | "clinician")
            {
                return Err(validation_err("measurement_source", "is invalid"));
            }
            Ok(opt)
        })
        .transpose()?;
    let contact_kind = fields
        .get("contact_kind")
        .map(|v| -> Result<Option<String>, OperationError> {
            let opt = optional_trimmed(v, "contact_kind")?;
            if let Some(ref s) = opt
                && !matches!(
                    s.as_str(),
                    "gp_visit"
                        | "clinic_visit"
                        | "phone_call"
                        | "urgent_care"
                        | "hospital"
                        | "pharmacy"
                        | "other"
                )
            {
                return Err(validation_err("contact_kind", "is invalid"));
            }
            Ok(opt)
        })
        .transpose()?;
    let clinician_name = fields
        .get("clinician_name")
        .map(|v| optional_trimmed(v, "clinician_name"))
        .transpose()?;
    let practice_name = fields
        .get("practice_name")
        .map(|v| optional_trimmed(v, "practice_name"))
        .transpose()?;
    let action_taken = fields
        .get("action_taken")
        .map(|v| optional_trimmed(v, "action_taken"))
        .transpose()?;
    let source = fields
        .get("source")
        .map(|v| -> Result<Option<String>, OperationError> {
            let opt = optional_trimmed(v, "source")?;
            if let Some(ref s) = opt
                && !matches!(
                    s.as_str(),
                    "patient" | "carer" | "clinician" | "device" | "imported"
                )
            {
                return Err(validation_err("source", "is invalid"));
            }
            Ok(opt)
        })
        .transpose()?;
    let tags = fields.get("tags").map(parse_tags).transpose()?;

    if create && (entry_kind.is_none() || occurred_on.is_none()) {
        return Err(validation_err(
            "health_event_entry",
            "entry_kind and occurred_on are required",
        ));
    }
    if require_event_ref && health_event_id.is_none() {
        return Err(validation_err("health_event_id", "is required"));
    }

    Ok(EntryAttributes {
        entry_kind,
        occurred_on,
        occurred_time,
        time_zone,
        title,
        body,
        severity,
        measurement_kind,
        measurement_value,
        measurement_unit,
        measurement_source,
        contact_kind,
        clinician_name,
        practice_name,
        action_taken,
        care_action: fields
            .get("care_action")
            .map(|value| {
                if !value.is_object() && !value.is_null() {
                    return Err(validation_err("care_action", "is invalid"));
                }
                serde_json::from_value(value.clone())
                    .map_err(|_| validation_err("care_action", "is invalid"))
            })
            .transpose()?,
        source,
        tags,
        health_event_id,
    })
}

pub(crate) fn parse_api_body(
    body: &Value,
    create: bool,
) -> Result<EntryAttributes, OperationError> {
    let fields = body
        .as_object()
        .filter(|outer| outer.len() == 1)
        .and_then(|outer| outer.get("health_event_entry"))
        .and_then(Value::as_object)
        .ok_or_else(|| OperationError::Validation {
            details: json!({"status": 400, "error": "Expected health_event_entry object"}),
        })?;
    parse_attributes(fields, create, false)
}

pub(crate) fn snapshot(row: &health_event_entry::Model) -> Value {
    json!({
        "id": row.id,
        "household_id": row.household_id,
        "health_event_id": row.health_event_id,
        "person_id": row.person_id,
        "portable_id": row.portable_id,
        "entry_kind": HealthEventEntryKind::from_db(row.entry_kind).as_str(),
        "occurred_on": row.occurred_on,
        "occurred_time": row.occurred_time.map(|t| t.format("%H:%M:%S").to_string()),
        "time_zone": row.time_zone,
        "title": row.title,
        "body": (!row.body.is_empty()).then_some(&row.body),
        "severity": row.severity,
        "measurement_kind": row.measurement_kind,
        "measurement_value": row.measurement_value,
        "measurement_unit": row.measurement_unit,
        "measurement_source": row.measurement_source,
        "contact_kind": row.contact_kind,
        "clinician_name": row.clinician_name,
        "practice_name": row.practice_name,
        "action_taken": row.action_taken,
        "care_action": care_actions::snapshot(row),
        "source": row.source,
        "tags": row.tags,
        "recorded_by_membership_id": row.recorded_by_membership_id,
        "created_at": row.created_at,
        "updated_at": row.updated_at,
    })
}

pub(crate) fn tags_from_json(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

pub(crate) fn to_view(
    row: &health_event_entry::Model,
    event_portable_id: String,
    person_portable_id: Option<String>,
) -> HealthEventEntry {
    HealthEventEntry {
        id: row.id,
        portable_id: row.portable_id.clone(),
        health_event_id: row.health_event_id,
        health_event_portable_id: event_portable_id,
        person_id: row.person_id,
        person_portable_id,
        entry_kind: HealthEventEntryKind::from_db(row.entry_kind),
        occurred_on: row.occurred_on.format("%Y-%m-%d").to_string(),
        occurred_time: row.occurred_time.map(|t| t.format("%H:%M:%S").to_string()),
        time_zone: row.time_zone.clone(),
        title: row.title.clone(),
        body: (!row.body.is_empty()).then(|| row.body.clone()),
        severity: row.severity.map(|s| match s {
            0 => HealthEventSeverity::Mild,
            1 => HealthEventSeverity::Moderate,
            _ => HealthEventSeverity::Severe,
        }),
        measurement_kind: row.measurement_kind.clone(),
        measurement_value: row.measurement_value.clone(),
        measurement_unit: row.measurement_unit.clone(),
        measurement_source: row.measurement_source.clone(),
        contact_kind: row.contact_kind.clone(),
        clinician_name: row.clinician_name.clone(),
        practice_name: row.practice_name.clone(),
        action_taken: row.action_taken.clone(),
        care_action: care_actions::snapshot(row),
        source: row.source.clone(),
        tags: tags_from_json(&row.tags),
        recorded_by_membership_id: row.recorded_by_membership_id,
        created_at: row
            .created_at
            .to_utc()
            .to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
        updated_at: row
            .updated_at
            .and_utc()
            .to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
    }
}

pub(crate) async fn values(
    db: &DatabaseTransaction,
    records: &[health_event_entry::Model],
) -> Result<Vec<HealthEventEntry>, OperationError> {
    if records.is_empty() {
        return Ok(Vec::new());
    }
    let event_ids = records
        .iter()
        .map(|r| r.health_event_id)
        .collect::<Vec<_>>();
    let person_ids = records.iter().map(|r| r.person_id).collect::<Vec<_>>();
    let events = health_event::Entity::find()
        .filter(health_event::Column::Id.is_in(event_ids))
        .all(db)
        .await?
        .into_iter()
        .map(|e| (e.id, e.portable_id))
        .collect::<HashMap<_, _>>();
    let people = person::Entity::find()
        .filter(person::Column::Id.is_in(person_ids))
        .all(db)
        .await?
        .into_iter()
        .map(|p| (p.id, p.portable_id))
        .collect::<HashMap<_, _>>();

    Ok(records
        .iter()
        .map(|row| {
            let ev_pid = events
                .get(&row.health_event_id)
                .cloned()
                .unwrap_or_default();
            let p_pid = people.get(&row.person_id).cloned();
            to_view(row, ev_pid, p_pid)
        })
        .collect())
}

pub(crate) fn response_etag(response: &HealthEventEntryResponse) -> Result<String, OperationError> {
    let mut value = serde_json::to_value(response).map_err(|_| OperationError::Unavailable)?;
    value.sort_all_objects();
    Ok(format!(
        "\"{}\"",
        hex::encode(Sha256::digest(value.to_string().as_bytes()))
    ))
}

pub(crate) async fn representation(
    db: &DatabaseTransaction,
    record: &health_event_entry::Model,
) -> Result<(HealthEventEntryResponse, String), OperationError> {
    let item = values(db, std::slice::from_ref(record))
        .await?
        .into_iter()
        .next()
        .ok_or(OperationError::Unavailable)?;
    let resp = HealthEventEntryResponse { data: item };
    let etag = response_etag(&resp)?;
    Ok((resp, etag))
}

pub(crate) async fn ordered_for_events(
    db: &DatabaseTransaction,
    household_id: i64,
    event_ids: &[i64],
) -> Result<Vec<health_event_entry::Model>, OperationError> {
    if event_ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(health_event_entry::Entity::find()
        .in_tenant(household_id)
        .filter(health_event_entry::Column::HealthEventId.is_in(event_ids.iter().copied()))
        .order_by_desc(health_event_entry::Column::OccurredOn)
        .order_by_with_nulls(
            health_event_entry::Column::OccurredTime,
            Order::Desc,
            NullOrdering::First,
        )
        .order_by_desc(health_event_entry::Column::CreatedAt)
        .order_by_desc(health_event_entry::Column::Id)
        .all(db)
        .await?)
}

pub async fn list(
    tenant: &TenantTransaction,
    event_id: &str,
) -> Result<HealthEventEntryCollectionResponse, OperationError> {
    let event = super::selected(tenant, event_id).await?;
    let rows = ordered_for_events(
        tenant.transaction(),
        tenant.scope().household_id,
        &[event.id],
    )
    .await?;
    let data = values(tenant.transaction(), &rows).await?;
    Ok(HealthEventEntryCollectionResponse { data })
}

pub(crate) async fn lock_event_for_person(
    tenant: &TenantTransaction,
    event_id: &str,
    expected_person_id: Option<i64>,
    required_access: PersonAccess,
) -> Result<health_event::Model, OperationError> {
    access::recheck(tenant).await?;
    if !doses::valid_identifier(event_id) {
        return Err(OperationError::NotFound);
    }
    let query = health_event::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(
            health_event::Column::PersonId
                .in_subquery(access::participating_people(tenant.membership())),
        )
        .lock_exclusive();
    let query = if let Ok(id) = event_id.parse::<i64>() {
        query.filter(health_event::Column::Id.eq(id))
    } else {
        query.filter(health_event::Column::PortableId.eq(event_id))
    };
    let row = query
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    if expected_person_id.is_some_and(|pid| pid != row.person_id) {
        return Err(OperationError::NotFound);
    }
    access::require_person_access(tenant, row.person_id, required_access).await?;
    Ok(row)
}

pub(crate) async fn find_entry(
    tenant: &TenantTransaction,
    event_id: i64,
    entry_id: &str,
) -> Result<health_event_entry::Model, OperationError> {
    if !doses::valid_identifier(entry_id) {
        return Err(OperationError::NotFound);
    }
    let query = health_event_entry::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_entry::Column::HealthEventId.eq(event_id))
        .lock_exclusive();
    let query = if let Ok(id) = entry_id.parse::<i64>() {
        query.filter(health_event_entry::Column::Id.eq(id))
    } else {
        query.filter(health_event_entry::Column::PortableId.eq(entry_id))
    };
    query
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)
}

pub(in crate::models::care) fn validate_entry_fields(
    kind: HealthEventEntryKind,
    attrs: &EntryAttributes,
) -> Result<(), OperationError> {
    let has_body = attrs.body.as_ref().is_some_and(Option::is_some);
    let has_title = attrs.title.as_ref().is_some_and(Option::is_some);
    let has_severity = attrs.severity.flatten().is_some();
    let measurement_kind = attrs.measurement_kind.as_ref().is_some_and(Option::is_some);
    let measurement_value = attrs
        .measurement_value
        .as_ref()
        .is_some_and(Option::is_some);
    let measurement_details = attrs.measurement_unit.as_ref().is_some_and(Option::is_some)
        || attrs
            .measurement_source
            .as_ref()
            .is_some_and(Option::is_some);
    let contact_details = [
        &attrs.contact_kind,
        &attrs.clinician_name,
        &attrs.practice_name,
        &attrs.action_taken,
    ]
    .into_iter()
    .any(|value| value.as_ref().is_some_and(Option::is_some));

    if kind != HealthEventEntryKind::Observation
        && (has_severity || measurement_kind || measurement_value || measurement_details)
    {
        return Err(validation_err(
            "measurement_kind",
            "observation fields require an observation",
        ));
    }
    if kind != HealthEventEntryKind::CareContact && contact_details {
        return Err(validation_err(
            "contact_kind",
            "contact fields require a care contact",
        ));
    }
    match kind {
        HealthEventEntryKind::Note if !has_body && !has_title => Err(validation_err(
            "body",
            "note entries require a title or body",
        )),
        HealthEventEntryKind::Observation
            if measurement_kind != measurement_value
                || (measurement_details && !measurement_kind) =>
        {
            Err(validation_err(
                "measurement_value",
                "measurement kind and value must both be provided",
            ))
        }
        _ => Ok(()),
    }
}

async fn validate_entry_occurrence(
    tenant: &TenantTransaction,
    event: &health_event::Model,
    date: NaiveDate,
    time: Option<NaiveTime>,
    zone: Option<String>,
) -> Result<Option<String>, OperationError> {
    let now = Utc::now();
    if date < event.started_on || event.ended_on.is_some_and(|end| date > end) {
        return Err(validation_err(
            "occurred_on",
            "must be within the episode's dates",
        ));
    }
    match (time, zone) {
        (None, None) => {
            let care_zone = crate::models::care::weekly_recap::household_zone(tenant).await?;
            if date > now.with_timezone(&care_zone).date_naive() {
                return Err(validation_err("occurred_on", "must be on or before today"));
            }
            Ok(None)
        }
        (None, Some(_)) => Err(validation_err("time_zone", "requires a time")),
        (Some(time), zone) => {
            let time_zone = match zone.as_deref() {
                Some(name) => name
                    .parse::<Tz>()
                    .map_err(|_| validation_err("time_zone", "must be an IANA time zone"))?,
                None => crate::models::care::weekly_recap::household_zone(tenant).await?,
            };
            if date
                .and_time(time)
                .and_local_timezone(time_zone)
                .single()
                .is_none_or(|instant| instant.to_utc() > now)
            {
                return Err(validation_err(
                    "occurred_time",
                    "must identify a local time at or before now",
                ));
            }
            Ok(Some(zone.unwrap_or_else(|| time_zone.to_string())))
        }
    }
}

fn episode_changed() -> OperationError {
    OperationError::Conflict {
        code: "sync_conflict".into(),
        details: json!({"error":"Record has changed since it was last read"}),
    }
}

pub(crate) async fn create(
    tenant: &TenantTransaction,
    event_id: &str,
    expected_person_id: Option<i64>,
    attrs: EntryAttributes,
    provenance: &CredentialProvenance,
) -> Result<(health_event_entry::Model, HealthEventEntryResponse, String), OperationError> {
    sync::lock(tenant).await?;
    let event =
        lock_event_for_person(tenant, event_id, expected_person_id, PersonAccess::Record).await?;
    create_for_event(tenant, event, attrs, provenance).await
}

pub(crate) async fn create_browser(
    tenant: &TenantTransaction,
    event_id: &str,
    person_id: i64,
    expected: &str,
    attrs: EntryAttributes,
    provenance: &CredentialProvenance,
) -> Result<(health_event_entry::Model, HealthEventEntryResponse, String), OperationError> {
    sync::lock(tenant).await?;
    let event =
        lock_event_for_person(tenant, event_id, Some(person_id), PersonAccess::Record).await?;
    let (_, revision) = sync::health_events::representation(tenant.transaction(), &event).await?;
    if expected != revision {
        return Err(episode_changed());
    }
    create_for_event(tenant, event, attrs, provenance).await
}

async fn create_for_event(
    tenant: &TenantTransaction,
    event: health_event::Model,
    attrs: EntryAttributes,
    provenance: &CredentialProvenance,
) -> Result<(health_event_entry::Model, HealthEventEntryResponse, String), OperationError> {
    if event.ended_on.is_some() {
        return Err(episode_changed());
    }
    let kind = attrs
        .entry_kind
        .ok_or_else(|| validation_err("entry_kind", "is required"))?;
    let occurred_on = attrs
        .occurred_on
        .ok_or_else(|| validation_err("occurred_on", "is required"))?;
    validate_entry_fields(kind, &attrs)?;
    let action = care_actions::resolve(tenant.settings(), kind, attrs.care_action, None)?;
    let occurred_time = attrs.occurred_time.flatten();
    let time_zone = validate_entry_occurrence(
        tenant,
        &event,
        occurred_on,
        occurred_time,
        attrs.time_zone.flatten(),
    )
    .await?;
    let now = Utc::now().naive_utc();
    let entry = health_event_entry::ActiveModel {
        household_id: Set(tenant.scope().household_id),
        health_event_id: Set(event.id),
        person_id: Set(event.person_id),
        portable_id: Set(Uuid::new_v4().to_string()),
        entry_kind: Set(kind.to_db()),
        occurred_on: Set(occurred_on),
        occurred_time: Set(occurred_time),
        time_zone: Set(time_zone),
        title: Set(attrs.title.flatten()),
        body: Set(attrs.body.flatten().unwrap_or_default()),
        severity: Set(attrs.severity.flatten().map(|s| match s {
            HealthEventSeverity::Mild => 0,
            HealthEventSeverity::Moderate => 1,
            HealthEventSeverity::Severe => 2,
        })),
        measurement_kind: Set(attrs.measurement_kind.flatten()),
        measurement_value: Set(attrs.measurement_value.flatten()),
        measurement_unit: Set(attrs.measurement_unit.flatten()),
        measurement_source: Set(attrs.measurement_source.flatten()),
        contact_kind: Set(attrs.contact_kind.flatten()),
        clinician_name: Set(attrs.clinician_name.flatten()),
        practice_name: Set(attrs.practice_name.flatten()),
        action_taken: Set(attrs.action_taken.flatten()),
        action_jurisdiction: Set(action.as_ref().map(|a| a.jurisdiction.clone())),
        action_code: Set(action.as_ref().map(|a| a.code.clone())),
        action_display: Set(action.map(|a| a.display)),
        source: Set(attrs.source.flatten()),
        tags: Set(json!(attrs.tags.unwrap_or_default())),
        recorded_by_membership_id: Set(Some(tenant.membership().id)),
        created_at: Set(now.and_utc().fixed_offset()),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(tenant.transaction())
    .await?;

    let mut active_event = event.into_active_model();
    active_event.updated_at = Set(now);
    let updated_event = active_event.update(tenant.transaction()).await?;
    let person = person::Entity::find_by_id(updated_event.person_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;

    record_version_as(
        tenant,
        "HealthEventEntry",
        entry.id,
        "create",
        None,
        snapshot(&entry),
        Some(provenance),
    )
    .await?;
    sync::persistence::change(
        tenant,
        "HealthEventEntry",
        entry.id,
        &entry.portable_id,
        "create",
        Some(&person.portable_id),
    )
    .await?;
    sync::persistence::change(
        tenant,
        "HealthEvent",
        updated_event.id,
        &updated_event.portable_id,
        "update",
        Some(&person.portable_id),
    )
    .await?;

    let (resp, etag) = representation(tenant.transaction(), &entry).await?;
    Ok((entry, resp, etag))
}

pub(crate) async fn update(
    tenant: &TenantTransaction,
    event_id: &str,
    entry_id: &str,
    expected_person_id: Option<i64>,
    if_match: Option<&str>,
    mut attrs: EntryAttributes,
    provenance: &CredentialProvenance,
) -> Result<
    (
        health_event_entry::Model,
        HealthEventEntryResponse,
        String,
        bool,
    ),
    OperationError,
> {
    sync::lock(tenant).await?;
    let event =
        lock_event_for_person(tenant, event_id, expected_person_id, PersonAccess::Manage).await?;
    let record = find_entry(tenant, event.id, entry_id).await?;
    let (_, current_etag) = representation(tenant.transaction(), &record).await?;
    let expected = if_match
        .filter(|v| !v.is_empty())
        .ok_or_else(|| OperationError::Conflict {
            code: "precondition_required".into(),
            details: json!({"error": "If-Match header is required"}),
        })?;
    if expected != current_etag {
        return Err(OperationError::Conflict {
            code: "sync_conflict".into(),
            details: json!({"error":"Record has changed since it was last read"}),
        });
    }

    let kind = attrs
        .entry_kind
        .unwrap_or_else(|| HealthEventEntryKind::from_db(record.entry_kind));
    attrs.title.get_or_insert_with(|| record.title.clone());
    attrs
        .body
        .get_or_insert_with(|| (!record.body.is_empty()).then(|| record.body.clone()));
    attrs.severity.get_or_insert_with(|| {
        record.severity.map(|severity| match severity {
            0 => HealthEventSeverity::Mild,
            1 => HealthEventSeverity::Moderate,
            _ => HealthEventSeverity::Severe,
        })
    });
    attrs
        .measurement_kind
        .get_or_insert_with(|| record.measurement_kind.clone());
    attrs
        .measurement_value
        .get_or_insert_with(|| record.measurement_value.clone());
    attrs
        .measurement_unit
        .get_or_insert_with(|| record.measurement_unit.clone());
    attrs
        .measurement_source
        .get_or_insert_with(|| record.measurement_source.clone());
    attrs
        .contact_kind
        .get_or_insert_with(|| record.contact_kind.clone());
    attrs
        .clinician_name
        .get_or_insert_with(|| record.clinician_name.clone());
    attrs
        .practice_name
        .get_or_insert_with(|| record.practice_name.clone());
    attrs
        .action_taken
        .get_or_insert_with(|| record.action_taken.clone());
    validate_entry_fields(kind, &attrs)?;
    let saved = care_actions::snapshot(&record);
    let action = care_actions::resolve(tenant.settings(), kind, attrs.care_action, saved.clone())?;

    let entry_kind = kind.to_db();
    let occurred_on = attrs.occurred_on.unwrap_or(record.occurred_on);
    let occurred_time = attrs.occurred_time.unwrap_or(record.occurred_time);
    let time_zone = attrs
        .time_zone
        .unwrap_or_else(|| occurred_time.and(record.time_zone.clone()));
    let time_zone =
        validate_entry_occurrence(tenant, &event, occurred_on, occurred_time, time_zone).await?;
    let title = attrs.title.flatten();
    let body = attrs.body.flatten().unwrap_or_default();
    let severity = attrs.severity.flatten().map(|severity| match severity {
        HealthEventSeverity::Mild => 0,
        HealthEventSeverity::Moderate => 1,
        HealthEventSeverity::Severe => 2,
    });
    let measurement_kind = attrs.measurement_kind.flatten();
    let measurement_value = attrs.measurement_value.flatten();
    let measurement_unit = attrs.measurement_unit.flatten();
    let measurement_source = attrs.measurement_source.flatten();
    let contact_kind = attrs.contact_kind.flatten();
    let clinician_name = attrs.clinician_name.flatten();
    let practice_name = attrs.practice_name.flatten();
    let action_taken = attrs.action_taken.flatten();
    let source = attrs.source.unwrap_or_else(|| record.source.clone());
    let tags = attrs
        .tags
        .map(|t| json!(t))
        .unwrap_or_else(|| record.tags.clone());

    let unchanged = entry_kind == record.entry_kind
        && occurred_on == record.occurred_on
        && occurred_time == record.occurred_time
        && time_zone == record.time_zone
        && title == record.title
        && body == record.body
        && severity == record.severity
        && measurement_kind == record.measurement_kind
        && measurement_value == record.measurement_value
        && measurement_unit == record.measurement_unit
        && measurement_source == record.measurement_source
        && contact_kind == record.contact_kind
        && clinician_name == record.clinician_name
        && practice_name == record.practice_name
        && action_taken == record.action_taken
        && action == saved
        && source == record.source
        && tags == record.tags;

    if unchanged {
        let (resp, etag) = representation(tenant.transaction(), &record).await?;
        return Ok((record, resp, etag, true));
    }

    let now = Utc::now().naive_utc();
    let before = snapshot(&record);
    let mut active = record.into_active_model();
    active.entry_kind = Set(entry_kind);
    active.occurred_on = Set(occurred_on);
    active.occurred_time = Set(occurred_time);
    active.time_zone = Set(time_zone);
    active.title = Set(title);
    active.body = Set(body);
    active.severity = Set(severity);
    active.measurement_kind = Set(measurement_kind);
    active.measurement_value = Set(measurement_value);
    active.measurement_unit = Set(measurement_unit);
    active.measurement_source = Set(measurement_source);
    active.contact_kind = Set(contact_kind);
    active.clinician_name = Set(clinician_name);
    active.practice_name = Set(practice_name);
    active.action_taken = Set(action_taken);
    active.action_jurisdiction = Set(action.as_ref().map(|a| a.jurisdiction.clone()));
    active.action_code = Set(action.as_ref().map(|a| a.code.clone()));
    active.action_display = Set(action.map(|a| a.display));
    active.source = Set(source);
    active.tags = Set(tags);
    active.updated_at = Set(now);
    let updated = active.update(tenant.transaction()).await?;

    let mut active_event = event.into_active_model();
    active_event.updated_at = Set(now);
    let updated_event = active_event.update(tenant.transaction()).await?;
    let person = person::Entity::find_by_id(updated_event.person_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;

    record_version_as(
        tenant,
        "HealthEventEntry",
        updated.id,
        "update",
        Some(before),
        snapshot(&updated),
        Some(provenance),
    )
    .await?;
    sync::persistence::change(
        tenant,
        "HealthEventEntry",
        updated.id,
        &updated.portable_id,
        "update",
        Some(&person.portable_id),
    )
    .await?;
    sync::persistence::change(
        tenant,
        "HealthEvent",
        updated_event.id,
        &updated_event.portable_id,
        "update",
        Some(&person.portable_id),
    )
    .await?;

    let (resp, etag) = representation(tenant.transaction(), &updated).await?;
    Ok((updated, resp, etag, false))
}

pub(crate) async fn delete(
    tenant: &TenantTransaction,
    event_id: &str,
    entry_id: &str,
    expected_person_id: Option<i64>,
    if_match: Option<&str>,
    provenance: &CredentialProvenance,
) -> Result<(HealthEventResponse, String), OperationError> {
    sync::lock(tenant).await?;
    let event =
        lock_event_for_person(tenant, event_id, expected_person_id, PersonAccess::Manage).await?;
    let record = find_entry(tenant, event.id, entry_id).await?;
    let (_, current_etag) = representation(tenant.transaction(), &record).await?;
    let expected = if_match
        .filter(|v| !v.is_empty())
        .ok_or_else(|| OperationError::Conflict {
            code: "precondition_required".into(),
            details: json!({"error": "If-Match header is required"}),
        })?;
    if expected != current_etag {
        return Err(OperationError::Conflict {
            code: "sync_conflict".into(),
            details: json!({"error":"Record has changed since it was last read"}),
        });
    }

    let now = Utc::now().naive_utc();
    let before = snapshot(&record);
    health_event_dose_link::Entity::update_many()
        .col_expr(
            health_event_dose_link::Column::EntryId,
            sea_orm::sea_query::Expr::value(Option::<i64>::None),
        )
        .filter(health_event_dose_link::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(health_event_dose_link::Column::EntryId.eq(record.id))
        .exec(tenant.transaction())
        .await?;
    health_event_entry::Entity::delete_by_id(record.id)
        .exec(tenant.transaction())
        .await?;

    let mut active_event = event.into_active_model();
    active_event.updated_at = Set(now);
    let updated_event = active_event.update(tenant.transaction()).await?;
    let person = person::Entity::find_by_id(updated_event.person_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;

    record_version_as(
        tenant,
        "HealthEventEntry",
        record.id,
        "destroy",
        Some(before),
        json!({}),
        Some(provenance),
    )
    .await?;
    sync::persistence::tombstone(
        tenant,
        "HealthEventEntry",
        record.id,
        &record.portable_id,
        &person.portable_id,
    )
    .await?;
    sync::persistence::change(
        tenant,
        "HealthEvent",
        updated_event.id,
        &updated_event.portable_id,
        "update",
        Some(&person.portable_id),
    )
    .await?;

    sync::health_events::representation(tenant.transaction(), &updated_event).await
}
