use super::entries::lock_event_for_person;
use crate::models::{
    access::{PersonAccess, TenantTransaction},
    care::{administration::persistence::record_version_as, dose_occurrences, doses, sync},
    entities::{
        condition, health_event, health_event_condition, health_event_dose_link,
        health_event_relation, medication, medication_take, person, person_medication, schedule,
    },
    errors::OperationError,
    identity::credentials::CredentialProvenance,
};
use crate::views::{
    conditions::{ConditionActivityStatus, ConditionCertainty, ConditionProvenance},
    health_events::{
        HealthEventConditionLink, HealthEventConditionLinkResponse, HealthEventDoseLink,
        HealthEventDoseLinkResponse, HealthEventKind, HealthEventRelationKind,
        HealthEventRelationLink, HealthEventRelationLinkResponse, HealthEventResponse,
    },
};
use chrono::Utc;
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, DatabaseTransaction, EntityTrait, IntoActiveModel,
    QueryFilter, QueryOrder, QuerySelect, Set,
};
use serde_json::{Value, json};
use std::collections::HashMap;

fn validation_err(field: &str, message: &str) -> OperationError {
    OperationError::Validation {
        details: json!({"errors":{field:[message]}}),
    }
}

pub(crate) async fn verify_prn_take_eligibility(
    db: &DatabaseTransaction,
    household_id: i64,
    expected_person_id: i64,
    take_identifier: &str,
) -> Result<(medication_take::Model, Option<i64>, Option<String>), OperationError> {
    if !doses::valid_identifier(take_identifier) {
        return Err(validation_err("medication_take_id", "is invalid"));
    }
    let query = medication_take::Entity::find().in_tenant(household_id);
    let query = if let Ok(id) = take_identifier.parse::<i64>() {
        query.filter(medication_take::Column::Id.eq(id))
    } else {
        query.filter(medication_take::Column::PortableId.eq(take_identifier))
    };
    let take = query.one(db).await?.ok_or(OperationError::NotFound)?;

    if take.taken_at.is_none() {
        return Err(validation_err(
            "medication_take_id",
            "must be a completed administration",
        ));
    }

    let (source_person_id, source_med_id, is_prn) =
        match (take.schedule_id, take.person_medication_id) {
            (Some(sid), None) => {
                let sched = schedule::Entity::find()
                    .in_tenant(household_id)
                    .filter(schedule::Column::Id.eq(sid))
                    .one(db)
                    .await?
                    .ok_or_else(|| validation_err("medication_take_id", "has no valid source"))?;
                (
                    sched.person_id,
                    sched.medication_id,
                    dose_occurrences::schedule_as_needed(&sched),
                )
            }
            (None, Some(pmid)) => {
                let pm = person_medication::Entity::find()
                    .in_tenant(household_id)
                    .filter(person_medication::Column::Id.eq(pmid))
                    .one(db)
                    .await?
                    .ok_or_else(|| validation_err("medication_take_id", "has no valid source"))?;
                (pm.person_id, pm.medication_id, pm.administration_kind == 1)
            }
            _ => return Err(validation_err("medication_take_id", "has ambiguous source")),
        };

    if source_person_id != expected_person_id {
        return Err(validation_err(
            "medication_take_id",
            "does not belong to this person",
        ));
    }
    if !is_prn {
        return Err(validation_err(
            "medication_take_id",
            "must be an as-needed dose",
        ));
    }

    let med_id = take.taken_from_medication_id.or(Some(source_med_id));
    let med_name = if let Some(id) = med_id {
        medication::Entity::find()
            .in_tenant(household_id)
            .filter(medication::Column::Id.eq(id))
            .one(db)
            .await?
            .and_then(|m| m.friendly_name.filter(|s| !s.is_empty()).or(m.name))
    } else {
        None
    };
    Ok((take, med_id, med_name))
}

async fn check_parent_if_match(
    db: &DatabaseTransaction,
    event: &health_event::Model,
    if_match: Option<&str>,
    require: bool,
) -> Result<(), OperationError> {
    if !require && if_match.is_none() {
        return Ok(());
    }
    let expected = if_match
        .filter(|v| !v.is_empty())
        .ok_or_else(|| OperationError::Conflict {
            code: "precondition_required".into(),
            details: json!({"error": "If-Match header is required"}),
        })?;
    let (_, current_etag) = sync::health_events::representation(db, event).await?;
    if expected != current_etag {
        return Err(OperationError::Conflict {
            code: "sync_conflict".into(),
            details: json!({"error":"Record has changed since it was last read"}),
        });
    }
    Ok(())
}

async fn bump_event(
    tenant: &TenantTransaction,
    event: health_event::Model,
) -> Result<(health_event::Model, String), OperationError> {
    let now = Utc::now().naive_utc();
    let mut active = event.into_active_model();
    active.updated_at = Set(now);
    let updated = active.update(tenant.transaction()).await?;
    let person = person::Entity::find_by_id(updated.person_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    sync::persistence::change(
        tenant,
        "HealthEvent",
        updated.id,
        &updated.portable_id,
        "update",
        Some(&person.portable_id),
    )
    .await?;
    Ok((updated, person.portable_id))
}

pub(crate) async fn dose_link_views_for_events(
    db: &DatabaseTransaction,
    household_id: i64,
    event_ids: &[i64],
) -> Result<HashMap<i64, Vec<HealthEventDoseLink>>, OperationError> {
    if event_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let links = health_event_dose_link::Entity::find()
        .in_tenant(household_id)
        .filter(health_event_dose_link::Column::HealthEventId.is_in(event_ids.iter().copied()))
        .order_by_asc(health_event_dose_link::Column::Id)
        .all(db)
        .await?;
    if links.is_empty() {
        return Ok(HashMap::new());
    }
    let take_ids = links
        .iter()
        .map(|l| l.medication_take_id)
        .collect::<Vec<_>>();
    let takes = medication_take::Entity::find()
        .in_tenant(household_id)
        .filter(medication_take::Column::Id.is_in(take_ids))
        .all(db)
        .await?
        .into_iter()
        .map(|t| (t.id, t))
        .collect::<HashMap<_, _>>();
    let sched_ids = takes
        .values()
        .filter_map(|t| t.schedule_id)
        .collect::<Vec<_>>();
    let pm_ids = takes
        .values()
        .filter_map(|t| t.person_medication_id)
        .collect::<Vec<_>>();
    let sched_meds = if sched_ids.is_empty() {
        HashMap::new()
    } else {
        schedule::Entity::find()
            .in_tenant(household_id)
            .filter(schedule::Column::Id.is_in(sched_ids))
            .all(db)
            .await?
            .into_iter()
            .map(|s| (s.id, s.medication_id))
            .collect::<HashMap<_, _>>()
    };
    let pm_meds = if pm_ids.is_empty() {
        HashMap::new()
    } else {
        person_medication::Entity::find()
            .in_tenant(household_id)
            .filter(person_medication::Column::Id.is_in(pm_ids))
            .all(db)
            .await?
            .into_iter()
            .map(|p| (p.id, p.medication_id))
            .collect::<HashMap<_, _>>()
    };
    let mut med_ids = Vec::new();
    for take in takes.values() {
        if let Some(id) = take
            .taken_from_medication_id
            .or_else(|| take.schedule_id.and_then(|id| sched_meds.get(&id).copied()))
            .or_else(|| {
                take.person_medication_id
                    .and_then(|id| pm_meds.get(&id).copied())
            })
        {
            med_ids.push(id);
        }
    }
    let meds = if med_ids.is_empty() {
        HashMap::new()
    } else {
        medication::Entity::find()
            .in_tenant(household_id)
            .filter(medication::Column::Id.is_in(med_ids))
            .all(db)
            .await?
            .into_iter()
            .filter_map(|m| {
                m.friendly_name
                    .filter(|s| !s.is_empty())
                    .or(m.name)
                    .map(|name| (m.id, name))
            })
            .collect::<HashMap<_, _>>()
    };

    let mut out: HashMap<i64, Vec<HealthEventDoseLink>> = HashMap::new();
    for link in links {
        if let Some(take) = takes.get(&link.medication_take_id) {
            let med_id = take
                .taken_from_medication_id
                .or_else(|| take.schedule_id.and_then(|id| sched_meds.get(&id).copied()))
                .or_else(|| {
                    take.person_medication_id
                        .and_then(|id| pm_meds.get(&id).copied())
                });
            let med_name = med_id.and_then(|id| meds.get(&id).cloned());
            let taken_at = take
                .taken_at
                .map(|dt| dt.format("%Y-%m-%dT%H:%M:%SZ").to_string())
                .unwrap_or_default();
            out.entry(link.health_event_id)
                .or_default()
                .push(HealthEventDoseLink {
                    id: link.id,
                    health_event_id: link.health_event_id,
                    medication_take_id: link.medication_take_id,
                    medication_take_portable_id: take.portable_id.clone(),
                    medication_id: med_id,
                    medication_name: med_name,
                    dose_amount: take.dose_amount.map(|d| d.normalize().to_string()),
                    dose_unit: take.dose_unit.clone(),
                    taken_at,
                    entry_id: link.entry_id,
                    reason: link.reason.clone(),
                });
        }
    }
    Ok(out)
}

pub(crate) async fn condition_link_views_for_events(
    db: &DatabaseTransaction,
    household_id: i64,
    event_ids: &[i64],
) -> Result<HashMap<i64, Vec<HealthEventConditionLink>>, OperationError> {
    if event_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let links = health_event_condition::Entity::find()
        .in_tenant(household_id)
        .filter(health_event_condition::Column::HealthEventId.is_in(event_ids.iter().copied()))
        .order_by_asc(health_event_condition::Column::Id)
        .all(db)
        .await?;
    if links.is_empty() {
        return Ok(HashMap::new());
    }
    let cond_ids = links.iter().map(|l| l.condition_id).collect::<Vec<_>>();
    let conds = condition::Entity::find()
        .in_tenant(household_id)
        .filter(condition::Column::Id.is_in(cond_ids))
        .all(db)
        .await?
        .into_iter()
        .map(|c| (c.id, c))
        .collect::<HashMap<_, _>>();
    let mut out: HashMap<i64, Vec<HealthEventConditionLink>> = HashMap::new();
    for link in links {
        if let Some(cond) = conds.get(&link.condition_id) {
            out.entry(link.health_event_id)
                .or_default()
                .push(HealthEventConditionLink {
                    id: link.id,
                    condition_id: cond.id,
                    condition_portable_id: cond.portable_id.clone(),
                    title: cond.title.clone(),
                    activity_status: ConditionActivityStatus::from_db(cond.activity_status),
                    certainty: ConditionCertainty::from_db(cond.certainty),
                    provenance: ConditionProvenance::from_db(cond.provenance),
                    notes: link.notes.clone(),
                });
        }
    }
    Ok(out)
}

pub(crate) async fn relation_link_views_for_events(
    db: &DatabaseTransaction,
    household_id: i64,
    event_ids: &[i64],
) -> Result<HashMap<i64, Vec<HealthEventRelationLink>>, OperationError> {
    if event_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let relations = health_event_relation::Entity::find()
        .in_tenant(household_id)
        .filter(
            Condition::any()
                .add(health_event_relation::Column::HealthEventId.is_in(event_ids.iter().copied()))
                .add(
                    health_event_relation::Column::RelatedHealthEventId
                        .is_in(event_ids.iter().copied()),
                ),
        )
        .order_by_asc(health_event_relation::Column::Id)
        .all(db)
        .await?;
    if relations.is_empty() {
        return Ok(HashMap::new());
    }
    let mut peer_ids = Vec::new();
    for rel in &relations {
        peer_ids.push(rel.health_event_id);
        peer_ids.push(rel.related_health_event_id);
    }
    let peers = health_event::Entity::find()
        .in_tenant(household_id)
        .filter(health_event::Column::Id.is_in(peer_ids))
        .all(db)
        .await?
        .into_iter()
        .map(|e| (e.id, e))
        .collect::<HashMap<_, _>>();
    let target_set: std::collections::HashSet<i64> = event_ids.iter().copied().collect();
    let mut out: HashMap<i64, Vec<HealthEventRelationLink>> = HashMap::new();
    for rel in relations {
        let stored_kind = HealthEventRelationKind::from_db(rel.relation_kind);
        if target_set.contains(&rel.health_event_id)
            && let Some(peer) = peers.get(&rel.related_health_event_id)
        {
            out.entry(rel.health_event_id)
                .or_default()
                .push(HealthEventRelationLink {
                    id: rel.id,
                    related_health_event_id: peer.id,
                    related_health_event_portable_id: peer.portable_id.clone(),
                    title: peer.title.clone(),
                    event_kind: if peer.event_kind == 0 {
                        HealthEventKind::Illness
                    } else {
                        HealthEventKind::SuspectedSideEffect
                    },
                    started_on: peer.started_on.format("%Y-%m-%d").to_string(),
                    ended_on: peer.ended_on.map(|d| d.format("%Y-%m-%d").to_string()),
                    relation_kind: stored_kind,
                });
        }
        if target_set.contains(&rel.related_health_event_id)
            && let Some(peer) = peers.get(&rel.health_event_id)
        {
            out.entry(rel.related_health_event_id)
                .or_default()
                .push(HealthEventRelationLink {
                    id: rel.id,
                    related_health_event_id: peer.id,
                    related_health_event_portable_id: peer.portable_id.clone(),
                    title: peer.title.clone(),
                    event_kind: if peer.event_kind == 0 {
                        HealthEventKind::Illness
                    } else {
                        HealthEventKind::SuspectedSideEffect
                    },
                    started_on: peer.started_on.format("%Y-%m-%d").to_string(),
                    ended_on: peer.ended_on.map(|d| d.format("%Y-%m-%d").to_string()),
                    relation_kind: stored_kind.invert(),
                });
        }
    }
    Ok(out)
}

pub(crate) fn dose_link_snapshot(row: &health_event_dose_link::Model) -> Value {
    json!({
        "id": row.id,
        "household_id": row.household_id,
        "person_id": row.person_id,
        "health_event_id": row.health_event_id,
        "medication_take_id": row.medication_take_id,
        "entry_id": row.entry_id,
        "reason": row.reason,
        "created_at": row.created_at,
        "updated_at": row.updated_at,
    })
}

pub(crate) fn condition_link_snapshot(row: &health_event_condition::Model) -> Value {
    json!({
        "id": row.id,
        "household_id": row.household_id,
        "person_id": row.person_id,
        "health_event_id": row.health_event_id,
        "condition_id": row.condition_id,
        "notes": row.notes,
        "created_at": row.created_at,
        "updated_at": row.updated_at,
    })
}

pub(crate) fn relation_link_snapshot(row: &health_event_relation::Model) -> Value {
    json!({
        "id": row.id,
        "household_id": row.household_id,
        "person_id": row.person_id,
        "health_event_id": row.health_event_id,
        "related_health_event_id": row.related_health_event_id,
        "relation_kind": HealthEventRelationKind::from_db(row.relation_kind).as_str(),
        "created_at": row.created_at,
        "updated_at": row.updated_at,
    })
}

pub(crate) struct DoseLinkInput<'a> {
    pub medication_take_id: &'a str,
    pub entry_id: Option<&'a str>,
    pub reason: Option<String>,
}

pub(crate) async fn create_dose_link(
    tenant: &TenantTransaction,
    event_id: &str,
    expected_person_id: Option<i64>,
    if_match: Option<&str>,
    input: DoseLinkInput<'_>,
    provenance: &CredentialProvenance,
) -> Result<
    (
        health_event_dose_link::Model,
        HealthEventDoseLinkResponse,
        String,
    ),
    OperationError,
> {
    let DoseLinkInput {
        medication_take_id,
        entry_id,
        reason,
    } = input;
    sync::lock(tenant).await?;
    let event =
        lock_event_for_person(tenant, event_id, expected_person_id, PersonAccess::Record).await?;
    check_parent_if_match(tenant.transaction(), &event, if_match, false).await?;

    let (take, med_id, med_name) = verify_prn_take_eligibility(
        tenant.transaction(),
        tenant.scope().household_id,
        event.person_id,
        medication_take_id,
    )
    .await?;

    let existing = health_event_dose_link::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_dose_link::Column::HealthEventId.eq(event.id))
        .filter(health_event_dose_link::Column::MedicationTakeId.eq(take.id))
        .one(tenant.transaction())
        .await?;
    if existing.is_some() {
        return Err(validation_err(
            "medication_take_id",
            "is already linked to this episode",
        ));
    }

    let resolved_entry_id = if let Some(eid) = entry_id {
        let entry = super::entries::find_entry(tenant, event.id, eid).await?;
        Some(entry.id)
    } else {
        None
    };

    let now = Utc::now().naive_utc();
    let link = health_event_dose_link::ActiveModel {
        household_id: Set(tenant.scope().household_id),
        person_id: Set(event.person_id),
        health_event_id: Set(event.id),
        medication_take_id: Set(take.id),
        entry_id: Set(resolved_entry_id),
        reason: Set(reason.and_then(|r| {
            let t = r.trim().to_owned();
            (!t.is_empty()).then_some(t)
        })),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(tenant.transaction())
    .await?;

    let (updated_event, person_pid) = bump_event(tenant, event).await?;
    record_version_as(
        tenant,
        "HealthEventDoseLink",
        link.id,
        "create",
        None,
        dose_link_snapshot(&link),
        Some(provenance),
    )
    .await?;
    sync::persistence::change(
        tenant,
        "HealthEventDoseLink",
        link.id,
        &link.id.to_string(),
        "create",
        Some(&person_pid),
    )
    .await?;
    let (_, etag) =
        sync::health_events::representation(tenant.transaction(), &updated_event).await?;
    let view = HealthEventDoseLink {
        id: link.id,
        health_event_id: link.health_event_id,
        medication_take_id: link.medication_take_id,
        medication_take_portable_id: take.portable_id,
        medication_id: med_id,
        medication_name: med_name,
        dose_amount: take.dose_amount.map(|d| d.normalize().to_string()),
        dose_unit: take.dose_unit,
        taken_at: take
            .taken_at
            .map(|dt| dt.format("%Y-%m-%dT%H:%M:%SZ").to_string())
            .unwrap_or_default(),
        entry_id: link.entry_id,
        reason: link.reason.clone(),
    };
    Ok((link, HealthEventDoseLinkResponse { data: view }, etag))
}

pub(crate) async fn delete_dose_link(
    tenant: &TenantTransaction,
    event_id: &str,
    link_id: &str,
    expected_person_id: Option<i64>,
    if_match: Option<&str>,
    provenance: &CredentialProvenance,
) -> Result<(HealthEventResponse, String), OperationError> {
    sync::lock(tenant).await?;
    let event =
        lock_event_for_person(tenant, event_id, expected_person_id, PersonAccess::Manage).await?;
    check_parent_if_match(tenant.transaction(), &event, if_match, true).await?;
    let lid = link_id
        .parse::<i64>()
        .map_err(|_| OperationError::NotFound)?;
    let link = health_event_dose_link::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_dose_link::Column::HealthEventId.eq(event.id))
        .filter(health_event_dose_link::Column::Id.eq(lid))
        .lock_exclusive()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;

    let before = dose_link_snapshot(&link);
    health_event_dose_link::Entity::delete_by_id(link.id)
        .exec(tenant.transaction())
        .await?;
    let (updated_event, person_pid) = bump_event(tenant, event).await?;
    record_version_as(
        tenant,
        "HealthEventDoseLink",
        link.id,
        "destroy",
        Some(before),
        json!({}),
        Some(provenance),
    )
    .await?;
    sync::persistence::tombstone(
        tenant,
        "HealthEventDoseLink",
        link.id,
        &link.id.to_string(),
        &person_pid,
    )
    .await?;
    sync::health_events::representation(tenant.transaction(), &updated_event).await
}

pub(crate) async fn resolve_condition_for_event(
    db: &DatabaseTransaction,
    household_id: i64,
    person_id: i64,
    identifier: &str,
) -> Result<condition::Model, OperationError> {
    if !doses::valid_identifier(identifier) {
        return Err(OperationError::NotFound);
    }
    let query = condition::Entity::find().in_tenant(household_id);
    let query = if let Ok(id) = identifier.parse::<i64>() {
        query.filter(condition::Column::Id.eq(id))
    } else {
        query.filter(condition::Column::PortableId.eq(identifier))
    };
    let cond = query.one(db).await?.ok_or(OperationError::NotFound)?;
    if cond.person_id != person_id {
        return Err(validation_err(
            "condition_id",
            "does not belong to this person",
        ));
    }
    Ok(cond)
}

pub(crate) async fn link_condition(
    tenant: &TenantTransaction,
    event_id: &str,
    expected_person_id: Option<i64>,
    if_match: Option<&str>,
    condition_id: &str,
    notes: Option<String>,
    provenance: &CredentialProvenance,
) -> Result<
    (
        health_event_condition::Model,
        HealthEventConditionLinkResponse,
        String,
    ),
    OperationError,
> {
    sync::lock(tenant).await?;
    let event =
        lock_event_for_person(tenant, event_id, expected_person_id, PersonAccess::Manage).await?;
    check_parent_if_match(tenant.transaction(), &event, if_match, false).await?;
    let cond = resolve_condition_for_event(
        tenant.transaction(),
        tenant.scope().household_id,
        event.person_id,
        condition_id,
    )
    .await?;

    let existing = health_event_condition::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_condition::Column::HealthEventId.eq(event.id))
        .filter(health_event_condition::Column::ConditionId.eq(cond.id))
        .one(tenant.transaction())
        .await?;
    if existing.is_some() {
        return Err(validation_err(
            "condition_id",
            "is already linked to this episode",
        ));
    }

    let now = Utc::now().naive_utc();
    let link = health_event_condition::ActiveModel {
        household_id: Set(tenant.scope().household_id),
        person_id: Set(event.person_id),
        health_event_id: Set(event.id),
        condition_id: Set(cond.id),
        notes: Set(notes.and_then(|n| {
            let t = n.trim().to_owned();
            (!t.is_empty()).then_some(t)
        })),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(tenant.transaction())
    .await?;

    let (updated_event, person_pid) = bump_event(tenant, event).await?;
    record_version_as(
        tenant,
        "HealthEventCondition",
        link.id,
        "create",
        None,
        condition_link_snapshot(&link),
        Some(provenance),
    )
    .await?;
    sync::persistence::change(
        tenant,
        "HealthEventCondition",
        link.id,
        &link.id.to_string(),
        "create",
        Some(&person_pid),
    )
    .await?;
    let (_, etag) =
        sync::health_events::representation(tenant.transaction(), &updated_event).await?;
    let view = HealthEventConditionLink {
        id: link.id,
        condition_id: cond.id,
        condition_portable_id: cond.portable_id,
        title: cond.title,
        activity_status: ConditionActivityStatus::from_db(cond.activity_status),
        certainty: ConditionCertainty::from_db(cond.certainty),
        provenance: ConditionProvenance::from_db(cond.provenance),
        notes: link.notes.clone(),
    };
    Ok((link, HealthEventConditionLinkResponse { data: view }, etag))
}

pub(crate) async fn unlink_condition(
    tenant: &TenantTransaction,
    event_id: &str,
    condition_id: &str,
    expected_person_id: Option<i64>,
    if_match: Option<&str>,
    provenance: &CredentialProvenance,
) -> Result<(HealthEventResponse, String), OperationError> {
    sync::lock(tenant).await?;
    let event =
        lock_event_for_person(tenant, event_id, expected_person_id, PersonAccess::Manage).await?;
    check_parent_if_match(tenant.transaction(), &event, if_match, true).await?;
    let cond = resolve_condition_for_event(
        tenant.transaction(),
        tenant.scope().household_id,
        event.person_id,
        condition_id,
    )
    .await?;
    let link = health_event_condition::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_condition::Column::HealthEventId.eq(event.id))
        .filter(health_event_condition::Column::ConditionId.eq(cond.id))
        .lock_exclusive()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;

    let before = condition_link_snapshot(&link);
    health_event_condition::Entity::delete_by_id(link.id)
        .exec(tenant.transaction())
        .await?;
    let (updated_event, person_pid) = bump_event(tenant, event).await?;
    record_version_as(
        tenant,
        "HealthEventCondition",
        link.id,
        "destroy",
        Some(before),
        json!({}),
        Some(provenance),
    )
    .await?;
    sync::persistence::tombstone(
        tenant,
        "HealthEventCondition",
        link.id,
        &link.id.to_string(),
        &person_pid,
    )
    .await?;
    sync::health_events::representation(tenant.transaction(), &updated_event).await
}

pub(crate) async fn link_relation(
    tenant: &TenantTransaction,
    event_id: &str,
    expected_person_id: Option<i64>,
    if_match: Option<&str>,
    related_event_id: &str,
    relation_kind: HealthEventRelationKind,
    provenance: &CredentialProvenance,
) -> Result<
    (
        health_event_relation::Model,
        HealthEventRelationLinkResponse,
        String,
    ),
    OperationError,
> {
    sync::lock(tenant).await?;
    let event =
        lock_event_for_person(tenant, event_id, expected_person_id, PersonAccess::Manage).await?;
    check_parent_if_match(tenant.transaction(), &event, if_match, false).await?;

    if !doses::valid_identifier(related_event_id) {
        return Err(OperationError::NotFound);
    }
    let related_query = health_event::Entity::find().in_tenant(tenant.scope().household_id);
    let related_query = if let Ok(id) = related_event_id.parse::<i64>() {
        related_query.filter(health_event::Column::Id.eq(id))
    } else {
        related_query.filter(health_event::Column::PortableId.eq(related_event_id))
    };
    let related = related_query
        .lock_exclusive()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;

    if related.id == event.id {
        return Err(validation_err(
            "related_health_event_id",
            "cannot link an episode to itself",
        ));
    }
    if related.person_id != event.person_id {
        return Err(validation_err(
            "related_health_event_id",
            "does not belong to this person",
        ));
    }

    let existing = health_event_relation::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(
            Condition::any()
                .add(
                    Condition::all()
                        .add(health_event_relation::Column::HealthEventId.eq(event.id))
                        .add(health_event_relation::Column::RelatedHealthEventId.eq(related.id)),
                )
                .add(
                    Condition::all()
                        .add(health_event_relation::Column::HealthEventId.eq(related.id))
                        .add(health_event_relation::Column::RelatedHealthEventId.eq(event.id)),
                ),
        )
        .one(tenant.transaction())
        .await?;
    if existing.is_some() {
        return Err(validation_err(
            "related_health_event_id",
            "episodes are already linked",
        ));
    }

    let now = Utc::now().naive_utc();
    let link = health_event_relation::ActiveModel {
        household_id: Set(tenant.scope().household_id),
        person_id: Set(event.person_id),
        health_event_id: Set(event.id),
        related_health_event_id: Set(related.id),
        relation_kind: Set(relation_kind.to_db()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(tenant.transaction())
    .await?;

    let (updated_event, person_pid) = bump_event(tenant, event).await?;
    record_version_as(
        tenant,
        "HealthEventRelation",
        link.id,
        "create",
        None,
        relation_link_snapshot(&link),
        Some(provenance),
    )
    .await?;
    sync::persistence::change(
        tenant,
        "HealthEventRelation",
        link.id,
        &link.id.to_string(),
        "create",
        Some(&person_pid),
    )
    .await?;
    let (_, etag) =
        sync::health_events::representation(tenant.transaction(), &updated_event).await?;
    let view = HealthEventRelationLink {
        id: link.id,
        related_health_event_id: related.id,
        related_health_event_portable_id: related.portable_id,
        title: related.title,
        event_kind: if related.event_kind == 0 {
            HealthEventKind::Illness
        } else {
            HealthEventKind::SuspectedSideEffect
        },
        started_on: related.started_on.format("%Y-%m-%d").to_string(),
        ended_on: related.ended_on.map(|d| d.format("%Y-%m-%d").to_string()),
        relation_kind,
    };
    Ok((link, HealthEventRelationLinkResponse { data: view }, etag))
}

pub(crate) async fn unlink_relation(
    tenant: &TenantTransaction,
    event_id: &str,
    related_event_id: &str,
    expected_person_id: Option<i64>,
    if_match: Option<&str>,
    provenance: &CredentialProvenance,
) -> Result<(HealthEventResponse, String), OperationError> {
    sync::lock(tenant).await?;
    let event =
        lock_event_for_person(tenant, event_id, expected_person_id, PersonAccess::Manage).await?;
    check_parent_if_match(tenant.transaction(), &event, if_match, true).await?;
    if !doses::valid_identifier(related_event_id) {
        return Err(OperationError::NotFound);
    }
    let related_query = health_event::Entity::find().in_tenant(tenant.scope().household_id);
    let related_query = if let Ok(id) = related_event_id.parse::<i64>() {
        related_query.filter(health_event::Column::Id.eq(id))
    } else {
        related_query.filter(health_event::Column::PortableId.eq(related_event_id))
    };
    let related = related_query
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;

    let link = health_event_relation::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(
            Condition::any()
                .add(
                    Condition::all()
                        .add(health_event_relation::Column::HealthEventId.eq(event.id))
                        .add(health_event_relation::Column::RelatedHealthEventId.eq(related.id)),
                )
                .add(
                    Condition::all()
                        .add(health_event_relation::Column::HealthEventId.eq(related.id))
                        .add(health_event_relation::Column::RelatedHealthEventId.eq(event.id)),
                ),
        )
        .lock_exclusive()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;

    let before = relation_link_snapshot(&link);
    health_event_relation::Entity::delete_by_id(link.id)
        .exec(tenant.transaction())
        .await?;
    let (updated_event, person_pid) = bump_event(tenant, event).await?;
    record_version_as(
        tenant,
        "HealthEventRelation",
        link.id,
        "destroy",
        Some(before),
        json!({}),
        Some(provenance),
    )
    .await?;
    sync::persistence::tombstone(
        tenant,
        "HealthEventRelation",
        link.id,
        &link.id.to_string(),
        &person_pid,
    )
    .await?;
    sync::health_events::representation(tenant.transaction(), &updated_event).await
}
