use super::*;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize)]
pub struct BrowserLinkedEpisodeSummary {
    pub id: i64,
    pub portable_id: String,
    pub title: String,
    pub event_kind: &'static str,
    pub started_on: String,
    pub ended_on: Option<String>,
    pub ongoing: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserConditionSummary {
    pub id: i64,
    pub portable_id: String,
    pub person_id: i64,
    pub title: String,
    pub activity_status: &'static str,
    pub certainty: &'static str,
    pub provenance: &'static str,
    pub diagnostic_source: Option<String>,
    pub consulted_on: Option<String>,
    pub service_type: Option<String>,
    pub started_on: Option<String>,
    pub ended_on: Option<String>,
    pub clinician_name: Option<String>,
    pub practice_name: Option<String>,
    pub notes: Option<String>,
    pub etag: String,
    pub linked_episodes: Vec<BrowserLinkedEpisodeSummary>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserConditionOption {
    pub id: i64,
    pub portable_id: String,
    pub title: String,
    pub activity_status: &'static str,
}

fn to_browser_summary(
    row: &condition::Model,
    etag: String,
    linked_episodes: Vec<BrowserLinkedEpisodeSummary>,
) -> BrowserConditionSummary {
    BrowserConditionSummary {
        id: row.id,
        portable_id: row.portable_id.clone(),
        person_id: row.person_id,
        title: row.title.clone(),
        activity_status: ConditionActivityStatus::from_db(row.activity_status).as_str(),
        certainty: ConditionCertainty::from_db(row.certainty).as_str(),
        provenance: ConditionProvenance::from_db(row.provenance).as_str(),
        diagnostic_source: row.diagnostic_source.clone(),
        consulted_on: row.consulted_on.map(|day| day.to_string()),
        service_type: row.service_type.clone(),
        started_on: row.started_on.map(|d| d.format("%Y-%m-%d").to_string()),
        ended_on: row.ended_on.map(|d| d.format("%Y-%m-%d").to_string()),
        clinician_name: row.clinician_name.clone(),
        practice_name: row.practice_name.clone(),
        notes: row.notes.clone(),
        etag,
        linked_episodes,
    }
}

pub async fn collection(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<Vec<BrowserConditionSummary>, OperationError> {
    access::recheck(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::View).await?;
    let rows = condition::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(condition::Column::PersonId.eq(person_id))
        .order_by_asc(condition::Column::ActivityStatus)
        .order_by_asc(condition::Column::Title)
        .order_by_asc(condition::Column::Id)
        .all(tenant.transaction())
        .await?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let cond_ids = rows.iter().map(|r| r.id).collect::<Vec<_>>();
    let links = health_event_condition::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_condition::Column::ConditionId.is_in(cond_ids))
        .order_by_asc(health_event_condition::Column::Id)
        .all(tenant.transaction())
        .await?;
    let event_ids = links.iter().map(|l| l.health_event_id).collect::<Vec<_>>();
    let events_by_id = if event_ids.is_empty() {
        HashMap::new()
    } else {
        health_event::Entity::find()
            .in_tenant(tenant.scope().household_id)
            .filter(health_event::Column::Id.is_in(event_ids))
            .all(tenant.transaction())
            .await?
            .into_iter()
            .map(|e| (e.id, e))
            .collect::<HashMap<_, _>>()
    };
    let mut linked_by_cond: HashMap<i64, Vec<BrowserLinkedEpisodeSummary>> = HashMap::new();
    for link in links {
        if let Some(ev) = events_by_id.get(&link.health_event_id) {
            linked_by_cond.entry(link.condition_id).or_default().push(
                BrowserLinkedEpisodeSummary {
                    id: ev.id,
                    portable_id: ev.portable_id.clone(),
                    title: ev.title.clone(),
                    event_kind: if ev.event_kind == 0 {
                        "illness"
                    } else {
                        "suspected_side_effect"
                    },
                    started_on: ev.started_on.format("%Y-%m-%d").to_string(),
                    ended_on: ev.ended_on.map(|d| d.format("%Y-%m-%d").to_string()),
                    ongoing: ev.ended_on.is_none(),
                },
            );
        }
    }
    let api_values = values(tenant.transaction(), &rows).await?;
    let mut out = Vec::with_capacity(rows.len());
    for (row, api_val) in rows.iter().zip(api_values) {
        let etag = response_etag(&ConditionResponse { data: api_val })?;
        let episodes = linked_by_cond.remove(&row.id).unwrap_or_default();
        out.push(to_browser_summary(row, etag, episodes));
    }
    Ok(out)
}

pub async fn options(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<Vec<BrowserConditionOption>, OperationError> {
    access::recheck(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::View).await?;
    let rows = condition::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(condition::Column::PersonId.eq(person_id))
        .order_by_asc(condition::Column::ActivityStatus)
        .order_by_asc(condition::Column::Title)
        .order_by_asc(condition::Column::Id)
        .all(tenant.transaction())
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| BrowserConditionOption {
            id: row.id,
            portable_id: row.portable_id,
            title: row.title,
            activity_status: ConditionActivityStatus::from_db(row.activity_status).as_str(),
        })
        .collect())
}

pub async fn show(
    tenant: &TenantTransaction,
    person_id: i64,
    id: &str,
) -> Result<BrowserConditionSummary, OperationError> {
    let row = selected(tenant, id).await?;
    if row.person_id != person_id {
        return Err(OperationError::NotFound);
    }
    let links = health_event_condition::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_condition::Column::ConditionId.eq(row.id))
        .order_by_asc(health_event_condition::Column::Id)
        .all(tenant.transaction())
        .await?;
    let event_ids = links.iter().map(|l| l.health_event_id).collect::<Vec<_>>();
    let events = if event_ids.is_empty() {
        Vec::new()
    } else {
        health_event::Entity::find()
            .in_tenant(tenant.scope().household_id)
            .filter(health_event::Column::Id.is_in(event_ids))
            .order_by_desc(health_event::Column::StartedOn)
            .order_by_desc(health_event::Column::Id)
            .all(tenant.transaction())
            .await?
    };
    let linked_episodes = events
        .into_iter()
        .map(|ev| BrowserLinkedEpisodeSummary {
            id: ev.id,
            portable_id: ev.portable_id,
            title: ev.title,
            event_kind: if ev.event_kind == 0 {
                "illness"
            } else {
                "suspected_side_effect"
            },
            started_on: ev.started_on.format("%Y-%m-%d").to_string(),
            ended_on: ev.ended_on.map(|d| d.format("%Y-%m-%d").to_string()),
            ongoing: ev.ended_on.is_none(),
        })
        .collect();
    let (_, etag) = representation(tenant.transaction(), &row).await?;
    Ok(to_browser_summary(&row, etag, linked_episodes))
}

fn draft_attributes(
    person_id: i64,
    draft: &HashMap<String, String>,
    create: bool,
) -> Result<ConditionAttributes, OperationError> {
    let field = |key: &str| draft.get(key).map(|v| v.trim()).unwrap_or("");
    let title = {
        let t = field("title");
        if t.is_empty() {
            return Err(validation_err("title", "must not be blank"));
        }
        Some(t.to_owned())
    };
    let activity_status = ConditionActivityStatus::parse(field("activity_status"))
        .ok_or_else(|| validation_err("activity_status", "is invalid"))?;
    let certainty = ConditionCertainty::parse(field("certainty"))
        .ok_or_else(|| validation_err("certainty", "is invalid"))?;
    let provenance = ConditionProvenance::parse(field("provenance"))
        .ok_or_else(|| validation_err("provenance", "is invalid"))?;
    let started_on =
        parse_optional_date(&Value::String(field("started_on").to_owned()), "started_on")?;
    let ended_on = parse_optional_date(&Value::String(field("ended_on").to_owned()), "ended_on")?;
    let opt = |key: &str| -> Option<String> {
        let s = field(key);
        (!s.is_empty()).then(|| s.to_owned())
    };
    Ok(ConditionAttributes {
        person_id: create.then(|| person_id.to_string()),
        title,
        activity_status: Some(activity_status),
        certainty: Some(certainty),
        provenance: Some(provenance),
        diagnostic_source: draft
            .get("diagnostic_source")
            .map(|_| {
                opt("diagnostic_source")
                    .as_deref()
                    .map(DiagnosticSource::parse)
                    .transpose()
            })
            .transpose()?,
        consulted_on: draft
            .get("consulted_on")
            .map(|raw| parse_optional_date(&Value::String(raw.clone()), "consulted_on"))
            .transpose()?,
        service_type: draft.get("service_type").map(|_| opt("service_type")),
        started_on: Some(started_on),
        ended_on: Some(ended_on),
        clinician_name: Some(opt("clinician_name")),
        practice_name: Some(opt("practice_name")),
        notes: Some(opt("notes")),
    })
}

pub async fn save(
    tenant: &TenantTransaction,
    person_id: i64,
    id: Option<&str>,
    draft: &HashMap<String, String>,
    provenance: &CredentialProvenance,
) -> Result<condition::Model, OperationError> {
    sync::lock(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::Manage).await?;
    if let Some(id) = id {
        let row = selected(tenant, id).await?;
        if row.person_id != person_id {
            return Err(OperationError::NotFound);
        }
        let attrs = draft_attributes(person_id, draft, false)?;
        let expected = draft.get("etag").map(String::as_str);
        let (updated, _, _, _) = update(tenant, id, expected, attrs, provenance).await?;
        Ok(updated)
    } else {
        let attrs = draft_attributes(person_id, draft, true)?;
        let (created, _, _) = create(tenant, attrs, provenance).await?;
        Ok(created)
    }
}

pub async fn delete_for_person(
    tenant: &TenantTransaction,
    person_id: i64,
    id: &str,
    expected: &str,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    sync::lock(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::Manage).await?;
    let row = selected(tenant, id).await?;
    if row.person_id != person_id {
        return Err(OperationError::NotFound);
    }
    delete(tenant, id, Some(expected), provenance).await?;
    Ok(())
}
