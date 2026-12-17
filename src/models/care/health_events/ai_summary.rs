use crate::models::{
    access::{self, HouseholdScope, PersonAccess, TenantTransaction},
    care::{
        administration::persistence::record_version_as,
        ai_suggestions::{
            Outbound, authorize_section, call_provider_with_instructions, configured_provider,
            section_enabled,
        },
        sync,
    },
    entities::{
        health_event, health_event_condition, health_event_dose_link, health_event_entry,
        health_event_summary, household,
    },
    errors::OperationError,
    identity::credentials::CredentialProvenance,
};
use crate::views::health_events::{
    HealthEventAiSummary, HealthEventAiSummaryResponse, HealthEventEntryKind,
};
use chrono::Utc;
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, IntoActiveModel, QueryFilter,
    QueryOrder, QuerySelect, Set,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

const SUMMARY_INSTRUCTIONS: &str = "Summarize ONLY the facts recorded in the provided episode entries, linked as-needed doses, and linked conditions. Return strict JSON with keys: summary_text (string), source_entry_ids (array of integer entry IDs), source_dose_link_ids (array of integer dose link IDs). Never diagnose, never speculate on causation, and never cite IDs outside the input.";

pub(crate) fn feature_enabled(settings: Option<&Value>) -> bool {
    section_enabled(settings, "ai_health_summaries")
}

pub(crate) async fn available(
    tenant: &TenantTransaction,
    settings: Option<&Value>,
    person_id: i64,
) -> Result<bool, OperationError> {
    if !feature_enabled(settings) {
        return Ok(false);
    }
    if !access::can_access_person(tenant, person_id, PersonAccess::View).await? {
        return Ok(false);
    }
    let hh = household::Entity::find_by_id(tenant.scope().household_id)
        .one(tenant.transaction())
        .await?;
    Ok(hh.is_some_and(|h| h.subscription_plan == "family_plus" && h.ai_suggestions_enabled))
}

fn to_view(row: health_event_summary::Model) -> HealthEventAiSummary {
    let source_entry_ids = row
        .source_entry_ids
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .collect();
    let source_dose_link_ids = row
        .source_dose_link_ids
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .collect();
    HealthEventAiSummary {
        id: row.id,
        health_event_id: row.health_event_id,
        is_ai_generated: true,
        label: "AI summary".to_owned(),
        summary_text: row.summary_text,
        source_entry_ids,
        source_dose_link_ids,
        model_name: row.model_name,
        content_etag: row.content_etag,
        generated_at: row.generated_at.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
    }
}

pub(crate) async fn read_optional(
    tenant: &TenantTransaction,
    settings: Option<&Value>,
    event: &health_event::Model,
) -> Result<Option<HealthEventAiSummary>, OperationError> {
    if !available(tenant, settings, event.person_id).await? {
        return Ok(None);
    }
    let row = health_event_summary::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_summary::Column::HealthEventId.eq(event.id))
        .one(tenant.transaction())
        .await?;
    Ok(row.map(to_view))
}

pub async fn read(
    tenant: &TenantTransaction,
    settings: Option<&Value>,
    event_id: &str,
) -> Result<HealthEventAiSummaryResponse, OperationError> {
    authorize_section(tenant, settings, "ai_health_summaries").await?;
    let event = super::selected(tenant, event_id).await?;
    let row = health_event_summary::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_summary::Column::HealthEventId.eq(event.id))
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    Ok(HealthEventAiSummaryResponse { data: to_view(row) })
}

struct ParsedSummary {
    summary_text: String,
    source_entry_ids: Vec<i64>,
    source_dose_link_ids: Vec<i64>,
}

fn validate_model_output(
    content: &str,
    allowed_entries: &HashSet<i64>,
    allowed_links: &HashSet<i64>,
) -> Result<ParsedSummary, OperationError> {
    let raw: Value = serde_json::from_str(content).map_err(|_| OperationError::Unavailable)?;
    let obj = raw.as_object().ok_or(OperationError::Unavailable)?;
    let summary_text = obj
        .get("summary_text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or(OperationError::Unavailable)?
        .to_owned();
    let mut seen_entries = HashSet::new();
    let source_entry_ids: Vec<i64> = obj
        .get("source_entry_ids")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .filter(|id| allowed_entries.contains(id) && seen_entries.insert(*id))
        .collect();
    let mut seen_links = HashSet::new();
    let source_dose_link_ids: Vec<i64> = obj
        .get("source_dose_link_ids")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .filter(|id| allowed_links.contains(id) && seen_links.insert(*id))
        .collect();
    if source_entry_ids.is_empty() && source_dose_link_ids.is_empty() {
        return Err(OperationError::Unavailable);
    }
    Ok(ParsedSummary {
        summary_text,
        source_entry_ids,
        source_dose_link_ids,
    })
}

pub(crate) async fn generate(
    db: &DatabaseConnection,
    scope: &HouseholdScope,
    settings: Option<&Value>,
    event_id: &str,
    provenance: &CredentialProvenance,
) -> Result<HealthEventAiSummaryResponse, OperationError> {
    let (event_pk, prompt, model_name, content_etag, allowed_entries, allowed_links) = {
        let tenant = access::begin(db, scope, settings).await?;
        authorize_section(&tenant, settings, "ai_health_summaries").await?;
        let event = super::selected(&tenant, event_id).await?;
        let (_, event_etag) =
            sync::health_events::representation(tenant.transaction(), &event).await?;
        let entries = super::entries::ordered_for_events(
            tenant.transaction(),
            scope.household_id,
            &[event.id],
        )
        .await?;
        let dose_links = super::links::dose_link_views_for_events(
            tenant.transaction(),
            scope.household_id,
            &[event.id],
        )
        .await?
        .remove(&event.id)
        .unwrap_or_default();
        let conditions = super::links::condition_link_views_for_events(
            tenant.transaction(),
            scope.household_id,
            &[event.id],
        )
        .await?
        .remove(&event.id)
        .unwrap_or_default();
        let allowed_entries = entries.iter().map(|e| e.id).collect::<HashSet<_>>();
        let allowed_links = dose_links.iter().map(|d| d.id).collect::<HashSet<_>>();
        if allowed_entries.is_empty() && allowed_links.is_empty() {
            return Err(OperationError::Validation {
                details: json!({"errors":{"ai_summary":["requires at least one entry or linked dose"]}}),
            });
        }
        let prompt = json!({
            "episode": {
                "id": event.id,
                "title": event.title,
                "event_kind": if event.event_kind == 0 { "illness" } else { "suspected_side_effect" },
                "started_on": event.started_on,
                "ended_on": event.ended_on,
                "notes": event.notes,
            },
            "entries": entries.iter().map(|e| json!({
                "id": e.id,
                "entry_kind": HealthEventEntryKind::from_db(e.entry_kind).as_str(),
                "occurred_on": e.occurred_on,
                "occurred_time": e.occurred_time.map(|t| t.format("%H:%M:%S").to_string()),
                "title": e.title,
                "body": e.body,
                "measurement_kind": e.measurement_kind,
                "measurement_value": e.measurement_value,
                "measurement_unit": e.measurement_unit,
                "contact_kind": e.contact_kind,
                "clinician_name": e.clinician_name,
                "practice_name": e.practice_name,
                "action_taken": e.action_taken,
            })).collect::<Vec<_>>(),
            "linked_doses": dose_links,
            "linked_conditions": conditions,
        })
        .to_string();
        let config = configured_provider(settings).map_err(|_| OperationError::Unavailable)?;
        tenant.rollback().await?;
        (
            event.id,
            prompt,
            config.model.clone(),
            event_etag,
            allowed_entries,
            allowed_links,
        )
    };

    let config = configured_provider(settings).map_err(|_| OperationError::Unavailable)?;
    let outbound = Outbound {
        db,
        scope,
        settings,
    };
    let raw_content = outbound
        .run_for_section(
            "ai_health_summaries",
            call_provider_with_instructions(&config, SUMMARY_INSTRUCTIONS, &prompt),
        )
        .await?
        .map_err(|()| OperationError::Unavailable)?;

    let parsed = validate_model_output(&raw_content, &allowed_entries, &allowed_links)?;

    // Persistence race protection: re-acquire shared household lock, re-check consent/plan,
    // lock the episode FOR UPDATE, and re-verify every cited ID before saving.
    let tenant = access::begin(db, scope, settings).await?;
    household::Entity::find_by_id(scope.household_id)
        .lock_shared()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    authorize_section(&tenant, settings, "ai_health_summaries").await?;
    let event = health_event::Entity::find()
        .in_tenant(scope.household_id)
        .filter(health_event::Column::Id.eq(event_pk))
        .lock_exclusive()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    access::require_person_access(&tenant, event.person_id, PersonAccess::View).await?;

    let live_entry_ids: HashSet<i64> = health_event_entry::Entity::find()
        .in_tenant(scope.household_id)
        .filter(health_event_entry::Column::HealthEventId.eq(event.id))
        .all(tenant.transaction())
        .await?
        .into_iter()
        .map(|e| e.id)
        .collect();
    let live_link_ids: HashSet<i64> = health_event_dose_link::Entity::find()
        .in_tenant(scope.household_id)
        .filter(health_event_dose_link::Column::HealthEventId.eq(event.id))
        .all(tenant.transaction())
        .await?
        .into_iter()
        .map(|l| l.id)
        .collect();
    let verified_entries: Vec<i64> = parsed
        .source_entry_ids
        .into_iter()
        .filter(|id| live_entry_ids.contains(id))
        .collect();
    let verified_links: Vec<i64> = parsed
        .source_dose_link_ids
        .into_iter()
        .filter(|id| live_link_ids.contains(id))
        .collect();
    if verified_entries.is_empty() && verified_links.is_empty() {
        return Err(OperationError::Unavailable);
    }

    let now = Utc::now().naive_utc();
    let existing = health_event_summary::Entity::find()
        .in_tenant(scope.household_id)
        .filter(health_event_summary::Column::HealthEventId.eq(event.id))
        .lock_exclusive()
        .one(tenant.transaction())
        .await?;

    let saved = if let Some(row) = existing {
        let mut active = row.into_active_model();
        active.summary_text = Set(parsed.summary_text);
        active.source_entry_ids = Set(json!(verified_entries));
        active.source_dose_link_ids = Set(json!(verified_links));
        active.model_name = Set(model_name);
        active.content_etag = Set(content_etag);
        active.generated_at = Set(now);
        active.updated_at = Set(now);
        active.update(tenant.transaction()).await?
    } else {
        health_event_summary::ActiveModel {
            household_id: Set(scope.household_id),
            health_event_id: Set(event.id),
            person_id: Set(event.person_id),
            summary_text: Set(parsed.summary_text),
            source_entry_ids: Set(json!(verified_entries)),
            source_dose_link_ids: Set(json!(verified_links)),
            model_name: Set(model_name),
            content_etag: Set(content_etag),
            generated_at: Set(now),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(tenant.transaction())
        .await?
    };

    let _ = health_event_condition::Entity::find()
        .in_tenant(scope.household_id)
        .filter(health_event_condition::Column::HealthEventId.eq(event.id))
        .order_by_asc(health_event_condition::Column::Id)
        .all(tenant.transaction())
        .await?;
    let event_hash = hex::encode(Sha256::digest(event.id.to_string().as_bytes()));
    let audit_obj = json!({
        "event_hash": event_hash,
        "source_entry_count": verified_entries.len(),
        "source_dose_link_count": verified_links.len(),
        "result_status": "generated"
    });
    record_version_as(
        &tenant,
        "AiHealthSummary",
        saved.id,
        "ai_health_summary/generate",
        None,
        audit_obj,
        Some(provenance),
    )
    .await?;
    tenant.commit().await?;
    Ok(HealthEventAiSummaryResponse {
        data: to_view(saved),
    })
}
