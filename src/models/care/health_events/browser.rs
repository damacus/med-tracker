use super::*;
use crate::models::entities::health_event_medication;
use loco_rs::model::TenantQueryExt;
use serde_json::Value;
use std::collections::HashMap;

pub async fn collection(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<Vec<Value>, OperationError> {
    event_rows(tenant, person_id, None, None, true).await
}

pub(crate) async fn recent(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<Vec<Value>, OperationError> {
    event_rows(tenant, person_id, Some(3), None, false).await
}

pub(crate) async fn other_episodes(
    tenant: &TenantTransaction,
    person_id: i64,
    event_id: i64,
) -> Result<Vec<Value>, OperationError> {
    event_rows(tenant, person_id, Some(3), Some(event_id), false).await
}

async fn event_rows(
    tenant: &TenantTransaction,
    person_id: i64,
    limit: Option<u64>,
    exclude: Option<i64>,
    include_search_entries: bool,
) -> Result<Vec<Value>, OperationError> {
    access::recheck(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::View).await?;
    let rows = health_event::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event::Column::PersonId.eq(person_id))
        .filter(
            sea_orm::Condition::all().add_option(exclude.map(|id| health_event::Column::Id.ne(id))),
        )
        .order_by_desc(health_event::Column::StartedOn)
        .order_by_desc(health_event::Column::Id)
        .limit(limit)
        .all(tenant.transaction())
        .await?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let links = health_event_medication::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_medication::Column::HealthEventId.is_in(rows.iter().map(|row| row.id)))
        .order_by_asc(health_event_medication::Column::Id)
        .all(tenant.transaction())
        .await?;
    let mut links_by_event: HashMap<i64, Vec<health_event_medication::Model>> = HashMap::new();
    for link in links {
        links_by_event
            .entry(link.health_event_id)
            .or_default()
            .push(link);
    }
    let mut entries_by_event =
        entries::rows(tenant.transaction(), rows.iter().map(|row| row.id)).await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let links = links_by_event.remove(&row.id).unwrap_or_default();
            let entries = entries_by_event.remove(&row.id).unwrap_or_default();
            let mut event = display(&row, &links, &entries);
            if include_search_entries {
                event["search_entries"] = json!(entries.iter().rev().map(|entry| json!({
                    "id": entry.portable_id,
                    "date": entry.occurred_on,
                    "time": entry.occurred_time.map(|time| time.format("%H:%M").to_string()),
                    "time_zone": entry.time_zone,
                    "body": entry.body,
                })).collect::<Vec<_>>());
            }
            event
        })
        .collect())
}

pub(crate) fn display(
    row: &health_event::Model,
    links: &[health_event_medication::Model],
    entries: &[crate::models::_entities::health_event_entries::Model],
) -> Value {
    let etag = sync::health_events::browser_etag(row, links, entries);
    let has_entries = !entries.is_empty();
    let medication_names = links
        .iter()
        .map(|link| &link.medication_name)
        .collect::<Vec<_>>();
    json!({
            "id":row.id,"portable_id":row.portable_id,"title":row.title,
            "event_kind":if row.event_kind==0 {"illness"} else {"suspected_side_effect"},
            "severity":row.severity.map(|severity| match severity {0=>"mild",1=>"moderate",_=>"severe"}),
            "started_on":row.started_on,"ended_on":row.ended_on,"ongoing":row.ended_on.is_none(),
            "notes":row.notes,"action_taken":row.action_taken,"medical_help_sought":row.medical_help_sought,
            "medication_names":medication_names,"etag":etag,"has_entries":has_entries
    })
}

pub async fn event(
    tenant: &TenantTransaction,
    person_id: i64,
    id: &str,
) -> Result<
    (
        health_event::Model,
        Vec<health_event_medication::Model>,
        String,
    ),
    OperationError,
> {
    let (row, links, entries) = event_details(tenant, person_id, id, false).await?;
    let etag = sync::health_events::browser_etag(&row, &links, &entries);
    Ok((row, links, etag))
}

pub(crate) async fn event_details(
    tenant: &TenantTransaction,
    person_id: i64,
    id: &str,
    lock: bool,
) -> Result<
    (
        health_event::Model,
        Vec<health_event_medication::Model>,
        Vec<crate::models::_entities::health_event_entries::Model>,
    ),
    OperationError,
> {
    let row = super::selected_for(tenant, id, Some(person_id), lock).await?;
    let links = health_event_medication::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_medication::Column::HealthEventId.eq(row.id))
        .order_by_asc(health_event_medication::Column::Id)
        .all(tenant.transaction())
        .await?;
    let entries = entries::for_event(tenant.transaction(), row.id).await?;
    Ok((row, links, entries))
}

pub async fn medication_options(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<Vec<crate::models::entities::medication::Model>, OperationError> {
    use crate::models::entities::{medication, person_medication, schedule};
    use sea_orm::{Condition, QueryTrait};
    access::recheck(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::View).await?;
    let schedules = schedule::Entity::find()
        .select_only()
        .column(schedule::Column::MedicationId)
        .in_tenant(tenant.scope().household_id)
        .filter(schedule::Column::PersonId.eq(person_id))
        .into_query();
    let assignments = person_medication::Entity::find()
        .select_only()
        .column(person_medication::Column::MedicationId)
        .in_tenant(tenant.scope().household_id)
        .filter(person_medication::Column::PersonId.eq(person_id))
        .into_query();
    access::medication_scope(tenant)
        .filter(
            Condition::any()
                .add(medication::Column::Id.in_subquery(schedules))
                .add(medication::Column::Id.in_subquery(assignments)),
        )
        .order_by_asc(medication::Column::Name)
        .order_by_asc(medication::Column::Id)
        .all(tenant.transaction())
        .await
        .map_err(Into::into)
}

fn invalid(field: &str) -> OperationError {
    OperationError::Validation {
        details: json!({"errors":{field:["is invalid"]}}),
    }
}

pub async fn save(
    tenant: &TenantTransaction,
    person_id: i64,
    id: Option<&str>,
    draft: &HashMap<String, String>,
    provenance: &CredentialProvenance,
) -> Result<health_event::Model, OperationError> {
    sync::lock(tenant).await?;
    access::require_person_access(
        tenant,
        person_id,
        if id.is_some() {
            PersonAccess::Manage
        } else {
            PersonAccess::Record
        },
    )
    .await?;
    let if_match = if let Some(id) = id {
        let (row, _, etag) = event(tenant, person_id, id).await?;
        if draft.get("etag").map(String::as_str) != Some(etag.as_str()) {
            return Err(OperationError::Conflict {
                code: "sync_conflict".into(),
                details: json!({"error":"Record has changed since it was last read"}),
            });
        }
        Some(
            sync::health_events::representation(tenant.transaction(), &row)
                .await?
                .1,
        )
    } else {
        None
    };
    let field = |key: &str| draft.get(key).map_or("", String::as_str);
    if !matches!(field("ongoing"), "" | "1") || !matches!(field("medical_help_sought"), "" | "1") {
        return Err(invalid("health_event"));
    }
    let mut ids = std::collections::HashSet::new();
    for (key, value) in draft {
        if let Some(id) = key.strip_prefix("medication_") {
            if value != "1" {
                return Err(invalid("medication_ids"));
            }
            let id = id.parse::<i64>().map_err(|_| invalid("medication_ids"))?;
            if id <= 0 || !ids.insert(id) {
                return Err(invalid("medication_ids"));
            }
        }
    }
    let options = medication_options(tenant, person_id).await?;
    let editable_medication_ids = options.iter().map(|row| row.id).collect();
    let medications = options
        .into_iter()
        .filter(|row| ids.contains(&row.id))
        .collect::<Vec<_>>();
    if medications.len() != ids.len()
        || (field("event_kind") != "suspected_side_effect" && !ids.is_empty())
    {
        return Err(invalid("medication_ids"));
    }
    let ongoing = field("ongoing") == "1" || field("ended_on").is_empty();
    let input = sync::health_events::BrowserInput {
        person_id,
        medications,
        editable_medication_ids,
        action_taken: (!field("action_taken").trim().is_empty())
            .then(|| field("action_taken").to_owned()),
        medical_help_sought: field("medical_help_sought") == "1",
        ongoing,
    };
    sync::health_events::apply_browser(
        tenant,
        &sync::health_events::HealthInput::from_browser(id, if_match, person_id, draft, ongoing),
        &input,
        provenance,
    )
    .await
}

pub async fn delete(
    tenant: &TenantTransaction,
    person_id: i64,
    id: &str,
    expected: &str,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    sync::lock(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::Manage).await?;
    let (row, _, etag) = event(tenant, person_id, id).await?;
    if expected != etag {
        return Err(OperationError::Conflict {
            code: "sync_conflict".into(),
            details: json!({"error":"Record has changed since it was last read"}),
        });
    }
    let (_, api_etag) = sync::health_events::representation(tenant.transaction(), &row).await?;
    sync::health_events::apply_typed(
        tenant,
        &sync::health_events::HealthInput::delete(id, api_etag),
        provenance,
    )
    .await?;
    Ok(())
}

pub(crate) async fn end_episode(
    tenant: &TenantTransaction,
    person_id: i64,
    id: &str,
    expected: &str,
    date: &str,
    today: chrono::NaiveDate,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    sync::lock(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::Manage).await?;
    let (row, _, revision) = event(tenant, person_id, id).await?;
    if expected != revision || row.ended_on.is_some() {
        return Err(OperationError::Conflict {
            code: "sync_conflict".into(),
            details: json!({"error":"Record has changed since it was last read"}),
        });
    }
    let ended_on = date
        .parse::<chrono::NaiveDate>()
        .ok()
        .filter(|value| value.to_string() == date && (row.started_on..=today).contains(value))
        .ok_or_else(|| invalid("ended_on"))?;
    let (_, api_etag) = sync::health_events::representation(tenant.transaction(), &row).await?;
    sync::health_events::apply_typed(
        tenant,
        &sync::health_events::HealthInput::end_episode(id, api_etag, ended_on),
        provenance,
    )
    .await?;
    Ok(())
}
