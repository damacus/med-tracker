pub mod browser;

use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    care::{administration::persistence::record_version_as, doses, people::Pagination, sync},
    entities::{condition, health_event, health_event_condition, person},
    errors::OperationError,
    identity::credentials::CredentialProvenance,
};
use crate::views::{
    PaginationMeta,
    conditions::{
        Condition, ConditionActivityStatus, ConditionCertainty, ConditionCollectionResponse,
        ConditionProvenance, ConditionResponse,
    },
};
use chrono::{NaiveDate, Utc};
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseTransaction, EntityTrait, IntoActiveModel,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Set,
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct ConditionListFilter {
    pub person_id: Option<String>,
    pub activity_status: Option<String>,
}

#[derive(Clone, Copy)]
pub(super) enum DiagnosticSource {
    Unknown,
    Consultation,
}

impl DiagnosticSource {
    pub(super) fn parse(value: &str) -> Result<Self, OperationError> {
        match value {
            "unknown" => Ok(Self::Unknown),
            "consultation" => Ok(Self::Consultation),
            _ => Err(validation_err("diagnostic_source", "is invalid")),
        }
    }

    fn stored(self) -> String {
        match self {
            Self::Unknown => "unknown",
            Self::Consultation => "consultation",
        }
        .to_owned()
    }
}

#[derive(Clone)]
pub(crate) struct ConditionAttributes {
    pub person_id: Option<String>,
    pub title: Option<String>,
    pub activity_status: Option<ConditionActivityStatus>,
    pub certainty: Option<ConditionCertainty>,
    pub provenance: Option<ConditionProvenance>,
    diagnostic_source: Option<Option<DiagnosticSource>>,
    consulted_on: Option<Option<NaiveDate>>,
    service_type: Option<Option<String>>,
    pub started_on: Option<Option<NaiveDate>>,
    pub ended_on: Option<Option<NaiveDate>>,
    pub clinician_name: Option<Option<String>>,
    pub practice_name: Option<Option<String>>,
    pub notes: Option<Option<String>>,
}

fn validation_err(field: &str, message: &str) -> OperationError {
    OperationError::Validation {
        details: json!({"errors":{field:[message]}}),
    }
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

fn parse_optional_date(value: &Value, field: &str) -> Result<Option<NaiveDate>, OperationError> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) if text.trim().is_empty() => Ok(None),
        Value::String(text) => {
            let bytes = text.as_bytes();
            if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
                return Err(validation_err(field, "must be YYYY-MM-DD"));
            }
            NaiveDate::parse_from_str(text, "%Y-%m-%d")
                .map(Some)
                .map_err(|_| validation_err(field, "must be YYYY-MM-DD"))
        }
        _ => Err(validation_err(field, "must be YYYY-MM-DD or null")),
    }
}

pub(crate) fn parse_attributes(
    fields: &Map<String, Value>,
    create: bool,
) -> Result<ConditionAttributes, OperationError> {
    if fields.is_empty()
        || fields.keys().any(|key| {
            !matches!(
                key.as_str(),
                "person_id"
                    | "title"
                    | "activity_status"
                    | "certainty"
                    | "provenance"
                    | "diagnostic_source"
                    | "consulted_on"
                    | "service_type"
                    | "started_on"
                    | "ended_on"
                    | "clinician_name"
                    | "practice_name"
                    | "notes"
            )
        })
    {
        return Err(validation_err("condition", "contains unsupported fields"));
    }

    let person_id = match fields.get("person_id") {
        Some(Value::String(text)) if doses::valid_identifier(text) => Some(text.clone()),
        Some(_) => return Err(validation_err("person_id", "is invalid")),
        None => None,
    };
    let title = match fields.get("title") {
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.trim().to_owned()),
        Some(_) => return Err(validation_err("title", "must not be blank")),
        None => None,
    };
    let activity_status = match fields.get("activity_status") {
        Some(Value::String(text)) => Some(
            ConditionActivityStatus::parse(text)
                .ok_or_else(|| validation_err("activity_status", "is invalid"))?,
        ),
        Some(_) => return Err(validation_err("activity_status", "is invalid")),
        None => None,
    };
    let certainty = match fields.get("certainty") {
        Some(Value::String(text)) => Some(
            ConditionCertainty::parse(text)
                .ok_or_else(|| validation_err("certainty", "is invalid"))?,
        ),
        Some(_) => return Err(validation_err("certainty", "is invalid")),
        None => None,
    };
    let provenance = match fields.get("provenance") {
        Some(Value::String(text)) => Some(
            ConditionProvenance::parse(text)
                .ok_or_else(|| validation_err("provenance", "is invalid"))?,
        ),
        Some(_) => return Err(validation_err("provenance", "is invalid")),
        None => None,
    };
    let diagnostic_source = fields
        .get("diagnostic_source")
        .map(|v| {
            optional_trimmed(v, "diagnostic_source")?
                .as_deref()
                .map(DiagnosticSource::parse)
                .transpose()
        })
        .transpose()?;
    let consulted_on = fields
        .get("consulted_on")
        .map(|v| parse_optional_date(v, "consulted_on"))
        .transpose()?;
    let service_type = fields
        .get("service_type")
        .map(|v| optional_trimmed(v, "service_type"))
        .transpose()?;
    let started_on = fields
        .get("started_on")
        .map(|val| parse_optional_date(val, "started_on"))
        .transpose()?;
    let ended_on = fields
        .get("ended_on")
        .map(|val| parse_optional_date(val, "ended_on"))
        .transpose()?;
    let clinician_name = fields
        .get("clinician_name")
        .map(|val| optional_trimmed(val, "clinician_name"))
        .transpose()?;
    let practice_name = fields
        .get("practice_name")
        .map(|val| optional_trimmed(val, "practice_name"))
        .transpose()?;
    let notes = fields
        .get("notes")
        .map(|val| optional_trimmed(val, "notes"))
        .transpose()?;

    if create
        && (person_id.is_none()
            || title.is_none()
            || activity_status.is_none()
            || certainty.is_none()
            || provenance.is_none())
    {
        return Err(validation_err("condition", "is missing required fields"));
    }

    Ok(ConditionAttributes {
        person_id,
        title,
        activity_status,
        certainty,
        provenance,
        diagnostic_source,
        consulted_on,
        service_type,
        started_on,
        ended_on,
        clinician_name,
        practice_name,
        notes,
    })
}

pub(crate) fn parse_api_body(
    body: &Value,
    create: bool,
) -> Result<ConditionAttributes, OperationError> {
    let fields = body
        .as_object()
        .filter(|outer| outer.len() == 1)
        .and_then(|outer| outer.get("condition"))
        .and_then(Value::as_object)
        .ok_or_else(|| OperationError::Validation {
            details: json!({"status": 400, "error": "Expected condition object"}),
        })?;
    parse_attributes(fields, create)
}

fn scope(tenant: &TenantTransaction) -> sea_orm::Select<condition::Entity> {
    condition::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(
            condition::Column::PersonId
                .in_subquery(access::participating_people(tenant.membership())),
        )
}

async fn resolve_person(
    tenant: &TenantTransaction,
    identifier: &str,
) -> Result<person::Model, OperationError> {
    if !doses::valid_identifier(identifier) {
        return Err(OperationError::NotFound);
    }
    let query = access::person_queries::household_participants(tenant.scope().household_id);
    let query = if let Ok(id) = identifier.parse::<i64>() {
        query.filter(person::Column::Id.eq(id))
    } else {
        query.filter(person::Column::PortableId.eq(identifier))
    };
    query
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)
}

pub(crate) async fn selected(
    tenant: &TenantTransaction,
    id: &str,
) -> Result<condition::Model, OperationError> {
    access::recheck(tenant).await?;
    if !doses::valid_identifier(id) {
        return Err(OperationError::NotFound);
    }
    let query = scope(tenant);
    let query = if let Ok(id) = id.parse::<i64>() {
        query.filter(condition::Column::Id.eq(id))
    } else {
        query.filter(condition::Column::PortableId.eq(id))
    };
    let row = query
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    access::require_person_access(tenant, row.person_id, PersonAccess::View).await?;
    Ok(row)
}

async fn lock_selected(
    tenant: &TenantTransaction,
    id: &str,
) -> Result<condition::Model, OperationError> {
    access::recheck(tenant).await?;
    if !doses::valid_identifier(id) {
        return Err(OperationError::NotFound);
    }
    let query = scope(tenant).lock_exclusive();
    let query = if let Ok(id) = id.parse::<i64>() {
        query.filter(condition::Column::Id.eq(id))
    } else {
        query.filter(condition::Column::PortableId.eq(id))
    };
    let row = query
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    access::require_person_access(tenant, row.person_id, PersonAccess::Manage).await?;
    Ok(row)
}

pub(crate) fn snapshot(row: &condition::Model) -> Value {
    json!({
        "id": row.id,
        "household_id": row.household_id,
        "person_id": row.person_id,
        "portable_id": row.portable_id,
        "title": row.title,
        "activity_status": ConditionActivityStatus::from_db(row.activity_status).as_str(),
        "certainty": ConditionCertainty::from_db(row.certainty).as_str(),
        "provenance": ConditionProvenance::from_db(row.provenance).as_str(),
        "diagnostic_source": row.diagnostic_source,
        "consulted_on": row.consulted_on,
        "service_type": row.service_type,
        "started_on": row.started_on,
        "ended_on": row.ended_on,
        "clinician_name": row.clinician_name,
        "practice_name": row.practice_name,
        "notes": row.notes,
        "created_at": row.created_at,
        "updated_at": row.updated_at,
    })
}

pub(crate) async fn values(
    db: &DatabaseTransaction,
    records: &[condition::Model],
) -> Result<Vec<Condition>, OperationError> {
    if records.is_empty() {
        return Ok(Vec::new());
    }
    let cond_ids = records.iter().map(|r| r.id).collect::<Vec<_>>();
    let person_ids = records.iter().map(|r| r.person_id).collect::<Vec<_>>();
    let people = person::Entity::find()
        .filter(person::Column::Id.is_in(person_ids))
        .all(db)
        .await?
        .into_iter()
        .map(|p| (p.id, p.portable_id))
        .collect::<HashMap<_, _>>();
    let event_links = health_event_condition::Entity::find()
        .filter(health_event_condition::Column::ConditionId.is_in(cond_ids))
        .order_by_asc(health_event_condition::Column::Id)
        .all(db)
        .await?;
    let event_ids = event_links
        .iter()
        .map(|l| l.health_event_id)
        .collect::<Vec<_>>();
    let event_portables = if event_ids.is_empty() {
        HashMap::new()
    } else {
        health_event::Entity::find()
            .filter(health_event::Column::Id.is_in(event_ids))
            .all(db)
            .await?
            .into_iter()
            .map(|e| (e.id, e.portable_id))
            .collect::<HashMap<_, _>>()
    };
    let mut linked_by_cond: HashMap<i64, Vec<(i64, String)>> = HashMap::new();
    for link in event_links {
        if let Some(portable_id) = event_portables.get(&link.health_event_id) {
            linked_by_cond
                .entry(link.condition_id)
                .or_default()
                .push((link.health_event_id, portable_id.clone()));
        }
    }
    Ok(records
        .iter()
        .map(|row| {
            let linked = linked_by_cond.remove(&row.id).unwrap_or_default();
            let linked_event_ids = linked.iter().map(|(id, _)| *id).collect();
            let linked_event_portable_ids = linked.into_iter().map(|(_, p)| p).collect();
            Condition {
                id: row.id,
                portable_id: row.portable_id.clone(),
                person_id: row.person_id,
                person_portable_id: people.get(&row.person_id).cloned(),
                title: row.title.clone(),
                activity_status: ConditionActivityStatus::from_db(row.activity_status),
                certainty: ConditionCertainty::from_db(row.certainty),
                provenance: ConditionProvenance::from_db(row.provenance),
                diagnostic_source: row.diagnostic_source.clone(),
                consulted_on: row.consulted_on,
                service_type: row.service_type.clone(),
                started_on: row.started_on.map(|d| d.format("%Y-%m-%d").to_string()),
                ended_on: row.ended_on.map(|d| d.format("%Y-%m-%d").to_string()),
                clinician_name: row.clinician_name.clone(),
                practice_name: row.practice_name.clone(),
                notes: row.notes.clone(),
                linked_event_ids,
                linked_event_portable_ids,
                updated_at: row.updated_at.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            }
        })
        .collect())
}

pub(crate) fn response_etag(response: &ConditionResponse) -> Result<String, OperationError> {
    let mut value = serde_json::to_value(response).map_err(|_| OperationError::Unavailable)?;
    value.sort_all_objects();
    Ok(format!(
        "\"{}\"",
        hex::encode(Sha256::digest(value.to_string().as_bytes()))
    ))
}

pub(crate) async fn representation(
    db: &DatabaseTransaction,
    record: &condition::Model,
) -> Result<(ConditionResponse, String), OperationError> {
    let value = values(db, std::slice::from_ref(record))
        .await?
        .into_iter()
        .next()
        .ok_or(OperationError::Unavailable)?;
    let body = ConditionResponse { data: value };
    let etag = response_etag(&body)?;
    Ok((body, etag))
}

pub async fn list(
    tenant: &TenantTransaction,
    filter: ConditionListFilter,
    page: Pagination,
) -> Result<ConditionCollectionResponse, OperationError> {
    access::recheck(tenant).await?;
    let number = page.page.unwrap_or(1);
    let size = page.per_page.unwrap_or(20);
    if number < 1 || !(1..=100).contains(&size) {
        return Err(validation_err(
            "page",
            "page must be positive and per_page must be between 1 and 100",
        ));
    }
    let mut query = scope(tenant);
    if let Some(person_identifier) = filter.person_id.as_deref() {
        let person = resolve_person(tenant, person_identifier).await?;
        access::require_person_access(tenant, person.id, PersonAccess::View).await?;
        query = query.filter(condition::Column::PersonId.eq(person.id));
    }
    if let Some(status_raw) = filter.activity_status.as_deref() {
        let status = ConditionActivityStatus::parse(status_raw)
            .ok_or_else(|| validation_err("activity_status", "is invalid"))?;
        query = query.filter(condition::Column::ActivityStatus.eq(status.to_db()));
    }
    if let Some(value) = page.updated_since {
        let date = chrono::DateTime::parse_from_rfc3339(&value)
            .map_err(|_| validation_err("updated_since", "is invalid"))?
            .naive_utc();
        query = query.filter(condition::Column::UpdatedAt.gte(date));
    }
    let total = query.clone().count(tenant.transaction()).await?;
    let rows = query
        .order_by_asc(condition::Column::Id)
        .limit(size as u64)
        .offset(((number - 1) as u64).saturating_mul(size as u64))
        .all(tenant.transaction())
        .await?;
    Ok(ConditionCollectionResponse {
        data: values(tenant.transaction(), &rows).await?,
        meta: PaginationMeta {
            page: number,
            per_page: size,
            total_count: total,
        },
    })
}

pub async fn read(
    tenant: &TenantTransaction,
    id: &str,
) -> Result<(ConditionResponse, String), OperationError> {
    let row = selected(tenant, id).await?;
    representation(tenant.transaction(), &row).await
}

pub(crate) async fn create(
    tenant: &TenantTransaction,
    attrs: ConditionAttributes,
    provenance: &CredentialProvenance,
) -> Result<(condition::Model, ConditionResponse, String), OperationError> {
    sync::lock(tenant).await?;
    access::recheck(tenant).await?;
    let person = resolve_person(tenant, attrs.person_id.as_deref().unwrap()).await?;
    access::require_person_access(tenant, person.id, PersonAccess::Manage).await?;
    let started_on = attrs.started_on.flatten();
    let ended_on = attrs.ended_on.flatten();
    if let (Some(s), Some(e)) = (started_on, ended_on)
        && e < s
    {
        return Err(validation_err("ended_on", "must be on or after started_on"));
    }
    let now = Utc::now().naive_utc();
    let record = condition::ActiveModel {
        household_id: Set(tenant.scope().household_id),
        person_id: Set(person.id),
        portable_id: Set(Uuid::new_v4().to_string()),
        title: Set(attrs.title.unwrap()),
        activity_status: Set(attrs.activity_status.unwrap().to_db()),
        certainty: Set(attrs.certainty.unwrap().to_db()),
        provenance: Set(attrs.provenance.unwrap().to_db()),
        diagnostic_source: Set(attrs
            .diagnostic_source
            .flatten()
            .map(DiagnosticSource::stored)),
        consulted_on: Set(attrs.consulted_on.flatten()),
        service_type: Set(attrs.service_type.flatten()),
        started_on: Set(started_on),
        ended_on: Set(ended_on),
        clinician_name: Set(attrs.clinician_name.flatten()),
        practice_name: Set(attrs.practice_name.flatten()),
        notes: Set(attrs.notes.flatten()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(tenant.transaction())
    .await?;

    record_version_as(
        tenant,
        "Condition",
        record.id,
        "create",
        None,
        snapshot(&record),
        Some(provenance),
    )
    .await?;
    sync::persistence::change(
        tenant,
        "Condition",
        record.id,
        &record.portable_id,
        "create",
        Some(&person.portable_id),
    )
    .await?;
    let (resp, etag) = representation(tenant.transaction(), &record).await?;
    Ok((record, resp, etag))
}

pub(crate) async fn update(
    tenant: &TenantTransaction,
    id: &str,
    if_match: Option<&str>,
    attrs: ConditionAttributes,
    provenance: &CredentialProvenance,
) -> Result<(condition::Model, ConditionResponse, String, bool), OperationError> {
    sync::lock(tenant).await?;
    let record = lock_selected(tenant, id).await?;
    let (_, current_etag) = representation(tenant.transaction(), &record).await?;
    let expected =
        if_match
            .filter(|value| !value.is_empty())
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
    let person = person::Entity::find_by_id(record.person_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    let target_person = if let Some(pid) = attrs.person_id.as_deref() {
        let requested = resolve_person(tenant, pid).await?;
        access::require_person_access(tenant, requested.id, PersonAccess::Manage).await?;
        if requested.id != record.person_id {
            let has_links = health_event_condition::Entity::find()
                .in_tenant(tenant.scope().household_id)
                .filter(health_event_condition::Column::ConditionId.eq(record.id))
                .count(tenant.transaction())
                .await?
                > 0;
            if has_links {
                return Err(validation_err(
                    "person_id",
                    "cannot be changed when linked to episodes",
                ));
            }
        }
        requested
    } else {
        person.clone()
    };

    let title = attrs.title.unwrap_or_else(|| record.title.clone());
    let activity_status = attrs
        .activity_status
        .map_or(record.activity_status, ConditionActivityStatus::to_db);
    let certainty = attrs
        .certainty
        .map_or(record.certainty, ConditionCertainty::to_db);
    let provenance_val = attrs
        .provenance
        .map_or(record.provenance, ConditionProvenance::to_db);
    let diagnostic_source = attrs
        .diagnostic_source
        .map(|value| value.map(DiagnosticSource::stored))
        .unwrap_or_else(|| record.diagnostic_source.clone());
    let consulted_on = attrs.consulted_on.unwrap_or(record.consulted_on);
    let service_type = attrs
        .service_type
        .unwrap_or_else(|| record.service_type.clone());
    let started_on = attrs.started_on.unwrap_or(record.started_on);
    let ended_on = attrs.ended_on.unwrap_or(record.ended_on);
    if let (Some(s), Some(e)) = (started_on, ended_on)
        && e < s
    {
        return Err(validation_err("ended_on", "must be on or after started_on"));
    }
    let clinician_name = attrs
        .clinician_name
        .unwrap_or_else(|| record.clinician_name.clone());
    let practice_name = attrs
        .practice_name
        .unwrap_or_else(|| record.practice_name.clone());
    let notes = attrs.notes.unwrap_or_else(|| record.notes.clone());

    let unchanged = target_person.id == record.person_id
        && title == record.title
        && activity_status == record.activity_status
        && certainty == record.certainty
        && provenance_val == record.provenance
        && diagnostic_source == record.diagnostic_source
        && consulted_on == record.consulted_on
        && service_type == record.service_type
        && started_on == record.started_on
        && ended_on == record.ended_on
        && clinician_name == record.clinician_name
        && practice_name == record.practice_name
        && notes == record.notes;

    if unchanged {
        let (resp, etag) = representation(tenant.transaction(), &record).await?;
        return Ok((record, resp, etag, true));
    }

    let before = snapshot(&record);
    let mut active = record.into_active_model();
    active.person_id = Set(target_person.id);
    active.title = Set(title);
    active.activity_status = Set(activity_status);
    active.certainty = Set(certainty);
    active.provenance = Set(provenance_val);
    active.diagnostic_source = Set(diagnostic_source);
    active.consulted_on = Set(consulted_on);
    active.service_type = Set(service_type);
    active.started_on = Set(started_on);
    active.ended_on = Set(ended_on);
    active.clinician_name = Set(clinician_name);
    active.practice_name = Set(practice_name);
    active.notes = Set(notes);
    active.updated_at = Set(Utc::now().naive_utc());
    let updated = active.update(tenant.transaction()).await?;

    record_version_as(
        tenant,
        "Condition",
        updated.id,
        "update",
        Some(before),
        snapshot(&updated),
        Some(provenance),
    )
    .await?;
    sync::persistence::change(
        tenant,
        "Condition",
        updated.id,
        &updated.portable_id,
        "update",
        Some(&target_person.portable_id),
    )
    .await?;
    let (resp, etag) = representation(tenant.transaction(), &updated).await?;
    Ok((updated, resp, etag, false))
}

pub(crate) async fn delete(
    tenant: &TenantTransaction,
    id: &str,
    if_match: Option<&str>,
    provenance: &CredentialProvenance,
) -> Result<(condition::Model, person::Model), OperationError> {
    sync::lock(tenant).await?;
    let record = lock_selected(tenant, id).await?;
    let (_, current_etag) = representation(tenant.transaction(), &record).await?;
    let expected =
        if_match
            .filter(|value| !value.is_empty())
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
    let person = person::Entity::find_by_id(record.person_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;

    let links = health_event_condition::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_condition::Column::ConditionId.eq(record.id))
        .all(tenant.transaction())
        .await?;
    let now = Utc::now().naive_utc();
    for link in &links {
        if let Some(ev) = health_event::Entity::find_by_id(link.health_event_id)
            .in_tenant(tenant.scope().household_id)
            .one(tenant.transaction())
            .await?
        {
            let mut active_ev = ev.into_active_model();
            active_ev.updated_at = Set(now);
            active_ev.update(tenant.transaction()).await?;
        }
    }

    let before = snapshot(&record);
    health_event_condition::Entity::delete_many()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_condition::Column::ConditionId.eq(record.id))
        .exec(tenant.transaction())
        .await?;
    condition::Entity::delete_by_id(record.id)
        .exec(tenant.transaction())
        .await?;

    record_version_as(
        tenant,
        "Condition",
        record.id,
        "destroy",
        Some(before),
        json!({}),
        Some(provenance),
    )
    .await?;
    sync::persistence::tombstone(
        tenant,
        "Condition",
        record.id,
        &record.portable_id,
        &person.portable_id,
    )
    .await?;
    Ok((record, person))
}
