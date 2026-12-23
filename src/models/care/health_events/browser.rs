use super::*;
use crate::models::{
    care::{conditions, dose_occurrences},
    entities::{health_event_medication, medication, medication_take, person_medication, schedule},
};
use crate::views::health_events::{
    HealthEventEntryResponse, HealthEventRelationKind, HealthEventSeverity,
};
use chrono::{TimeZone, Utc};
use loco_rs::app::AppContext;
use loco_rs::model::TenantQueryExt;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub(crate) mod pages;
mod read;
pub(crate) use read::read_episode;

#[derive(Clone, Default)]
pub struct BrowserEventFilter {
    pub q: Option<String>,
    pub status: Option<String>,
    pub kind: Option<String>,
    pub condition_id: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserHealthEventSummary {
    pub id: i64,
    pub portable_id: String,
    pub person_id: i64,
    pub title: String,
    pub event_kind: &'static str,
    pub severity: Option<&'static str>,
    pub started_on: String,
    pub ended_on: Option<String>,
    pub started_time: Option<String>,
    pub ended_time: Option<String>,
    pub time_zone: Option<String>,
    pub ongoing: bool,
    pub tags: Vec<String>,
    pub clinician_name: Option<String>,
    pub practice_name: Option<String>,
    pub source: Option<String>,
    pub notes: Option<String>,
    pub action_taken: Option<String>,
    pub medical_help_sought: bool,
    pub medication_names: Vec<String>,
    pub entry_count: usize,
    pub condition_titles: Vec<String>,
    pub etag: String,
    pub api_etag: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserEntryView {
    pub id: i64,
    pub portable_id: String,
    pub entry_kind: &'static str,
    pub occurred_on: String,
    pub occurred_time: Option<String>,
    pub time_zone: Option<String>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub severity: Option<&'static str>,
    pub measurement_kind: Option<String>,
    pub measurement_value: Option<String>,
    pub measurement_unit: Option<String>,
    pub measurement_source: Option<String>,
    pub contact_kind: Option<String>,
    pub care_action: Option<crate::views::health_events::CareAction>,
    pub clinician_name: Option<String>,
    pub practice_name: Option<String>,
    pub action_taken: Option<String>,
    pub source: Option<String>,
    pub tags: Vec<String>,
    pub etag: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserConditionLinkView {
    pub id: i64,
    pub condition_id: i64,
    pub condition_portable_id: String,
    pub title: String,
    pub activity_status: &'static str,
    pub certainty: &'static str,
    pub provenance: &'static str,
    pub notes: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserDoseLinkView {
    pub id: i64,
    pub medication_take_id: i64,
    pub medication_name: Option<String>,
    pub dose_amount: Option<String>,
    pub dose_unit: Option<String>,
    pub taken_at: String,
    pub entry_id: Option<i64>,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserRelationView {
    pub id: i64,
    pub related_health_event_id: i64,
    pub related_health_event_portable_id: String,
    pub title: String,
    pub event_kind: &'static str,
    pub started_on: String,
    pub ended_on: Option<String>,
    pub relation_kind: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserAiSummaryView {
    pub id: i64,
    pub is_ai_generated: bool,
    pub label: String,
    pub summary_text: String,
    pub source_entry_ids: Vec<i64>,
    pub source_dose_link_ids: Vec<i64>,
    pub model_name: String,
    pub generated_at: String,
}

impl From<crate::views::health_events::HealthEventAiSummary> for BrowserAiSummaryView {
    fn from(summary: crate::views::health_events::HealthEventAiSummary) -> Self {
        Self {
            id: summary.id,
            is_ai_generated: summary.is_ai_generated,
            label: summary.label,
            summary_text: summary.summary_text,
            source_entry_ids: summary.source_entry_ids,
            source_dose_link_ids: summary.source_dose_link_ids,
            model_name: summary.model_name,
            generated_at: summary.generated_at,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct DosePage {
    pub other_dates: bool,
    pub before: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserPrnTakeOption {
    pub id: i64,
    pub portable_id: String,
    pub medication_name: String,
    pub dose_amount: Option<String>,
    pub dose_unit: Option<String>,
    pub taken_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserRelatedEpisodeOption {
    pub id: i64,
    pub portable_id: String,
    pub title: String,
    pub started_on: String,
    pub ended_on: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserHealthEventDetail {
    pub event: BrowserHealthEventSummary,
    pub entries: Vec<BrowserEntryView>,
    pub conditions: Vec<BrowserConditionLinkView>,
    pub dose_links: Vec<BrowserDoseLinkView>,
    pub related_episodes: Vec<BrowserRelationView>,
    pub ai_summary: Option<BrowserAiSummaryView>,
    pub ai_summary_enabled: bool,
    pub condition_options: Vec<conditions::browser::BrowserConditionOption>,
    pub prn_take_options: Vec<BrowserPrnTakeOption>,
    pub older_doses_before: Option<i64>,
    pub related_episode_options: Vec<BrowserRelatedEpisodeOption>,
}

fn severity_str(value: Option<i32>) -> Option<&'static str> {
    value.map(|s| match s {
        0 => "mild",
        1 => "moderate",
        _ => "severe",
    })
}

async fn medication_links_for_events(
    tenant: &TenantTransaction,
    event_ids: &[i64],
) -> Result<HashMap<i64, Vec<health_event_medication::Model>>, OperationError> {
    let links = health_event_medication::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_medication::Column::HealthEventId.is_in(event_ids.iter().copied()))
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

    Ok(links_by_event)
}

fn summarize_row(
    row: &health_event::Model,
    med_links: Vec<health_event_medication::Model>,
    response: &HealthEventResponse,
) -> Result<BrowserHealthEventSummary, OperationError> {
    let etag = sync::health_events::browser_etag(row, &med_links);
    let medication_names = med_links
        .into_iter()
        .map(|link| link.medication_name)
        .collect();
    let condition_titles = response
        .data
        .conditions
        .iter()
        .map(|c| c.title.clone())
        .collect();
    let entry_count = response.data.entry_count;
    let api_etag = sync::health_events::response_etag(response)?;
    Ok(BrowserHealthEventSummary {
        id: row.id,
        portable_id: row.portable_id.clone(),
        person_id: row.person_id,
        title: row.title.clone(),
        event_kind: if row.event_kind == 0 {
            "illness"
        } else {
            "suspected_side_effect"
        },
        severity: severity_str(row.severity),
        started_on: row.started_on.format("%Y-%m-%d").to_string(),
        ended_on: row.ended_on.map(|d| d.format("%Y-%m-%d").to_string()),
        started_time: row.started_time.map(|t| t.format("%H:%M:%S").to_string()),
        ended_time: row.ended_time.map(|t| t.format("%H:%M:%S").to_string()),
        time_zone: row.time_zone.clone(),
        ongoing: row.ended_on.is_none(),
        tags: entries::tags_from_json(&row.tags),
        clinician_name: row.clinician_name.clone(),
        practice_name: row.practice_name.clone(),
        source: row.source.clone(),
        notes: row.notes.clone(),
        action_taken: row.action_taken.clone(),
        medical_help_sought: row.medical_help_sought,
        medication_names,
        entry_count,
        condition_titles,
        etag,
        api_etag,
    })
}

async fn summarize_rows(
    tenant: &TenantTransaction,
    rows: &[health_event::Model],
) -> Result<Vec<BrowserHealthEventSummary>, OperationError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let event_ids = rows.iter().map(|r| r.id).collect::<Vec<_>>();
    let mut links_by_event = medication_links_for_events(tenant, &event_ids).await?;
    let api_values = sync::health_events::values(tenant.transaction(), rows).await?;
    rows.iter()
        .zip(api_values)
        .map(|(row, data)| {
            let med_links = links_by_event.remove(&row.id).unwrap_or_default();
            summarize_row(row, med_links, &HealthEventResponse { data })
        })
        .collect()
}

pub async fn collection(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<Vec<BrowserHealthEventSummary>, OperationError> {
    collection_filtered(tenant, person_id, &BrowserEventFilter::default(), None).await
}

pub async fn collection_filtered(
    tenant: &TenantTransaction,
    person_id: i64,
    filter: &BrowserEventFilter,
    limit: Option<u64>,
) -> Result<Vec<BrowserHealthEventSummary>, OperationError> {
    access::recheck(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::View).await?;
    let rows = filtered_rows(tenant, person_id, filter, limit).await?;
    summarize_rows(tenant, &rows).await
}

async fn filtered_rows(
    tenant: &TenantTransaction,
    person_id: i64,
    filter: &BrowserEventFilter,
    limit: Option<u64>,
) -> Result<Vec<health_event::Model>, OperationError> {
    let household_id = tenant.scope().household_id;
    let mut query = health_event::Entity::find()
        .in_tenant(household_id)
        .filter(health_event::Column::PersonId.eq(person_id));
    if let Some(status) = filter.status.as_deref() {
        match status {
            "ongoing" => query = query.filter(health_event::Column::EndedOn.is_null()),
            "ended" => query = query.filter(health_event::Column::EndedOn.is_not_null()),
            _ => {}
        }
    }
    if let Some(kind) = filter.kind.as_deref() {
        match kind {
            "illness" => query = query.filter(health_event::Column::EventKind.eq(0)),
            "suspected_side_effect" => query = query.filter(health_event::Column::EventKind.eq(1)),
            _ => {}
        }
    }
    if let Some(cond_id) = filter.condition_id {
        let sub = health_event_condition::Entity::find()
            .select_only()
            .column(health_event_condition::Column::HealthEventId)
            .in_tenant(household_id)
            .filter(health_event_condition::Column::ConditionId.eq(cond_id))
            .into_query();
        query = query.filter(health_event::Column::Id.in_subquery(sub));
    }
    if let Some(q) = filter.q.as_deref().filter(|s| !s.trim().is_empty()) {
        query = query.filter(super::search_condition(household_id, q));
    }
    Ok(query
        .order_by_desc(health_event::Column::StartedOn)
        .order_by_desc(health_event::Column::Id)
        .limit(limit)
        .all(tenant.transaction())
        .await?)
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
    let row = super::selected_for(tenant, id, Some(person_id), false).await?;
    let links = health_event_medication::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(health_event_medication::Column::HealthEventId.eq(row.id))
        .order_by_asc(health_event_medication::Column::Id)
        .all(tenant.transaction())
        .await?;
    let etag = sync::health_events::browser_etag(&row, &links);
    Ok((row, links, etag))
}

fn dose_day_start(
    date: chrono::NaiveDate,
    zone: chrono_tz::Tz,
) -> Result<chrono::NaiveDateTime, OperationError> {
    let midnight = date.and_time(chrono::NaiveTime::MIN);
    zone.from_local_datetime(&midnight)
        .earliest()
        .or_else(|| chrono_tz::GapInfo::new(&midnight, &zone).and_then(|gap| gap.end))
        .map(|time| time.naive_utc())
        .ok_or(OperationError::Unavailable)
}

async fn prn_take_options_for_event(
    tenant: &TenantTransaction,
    event: &health_event::Model,
    linked_take_ids: &HashSet<i64>,
    page: DosePage,
) -> Result<(Vec<BrowserPrnTakeOption>, Option<i64>), OperationError> {
    let person_id = event.person_id;
    if !access::can_access_person(tenant, person_id, PersonAccess::Record).await? {
        return Ok((Vec::new(), None));
    }
    let household_id = tenant.scope().household_id;
    let db = tenant.transaction();
    let scheds = schedule::Entity::find()
        .in_tenant(household_id)
        .filter(schedule::Column::PersonId.eq(person_id))
        .all(db)
        .await?;
    let prn_sched_ids: Vec<i64> = scheds
        .iter()
        .filter(|s| dose_occurrences::schedule_as_needed(s))
        .map(|s| s.id)
        .collect();
    let sched_meds: HashMap<i64, i64> = scheds
        .into_iter()
        .map(|s| (s.id, s.medication_id))
        .collect();

    let pms = person_medication::Entity::find()
        .in_tenant(household_id)
        .filter(person_medication::Column::PersonId.eq(person_id))
        .filter(person_medication::Column::AdministrationKind.eq(1))
        .all(db)
        .await?;
    let prn_pm_ids: Vec<i64> = pms.iter().map(|p| p.id).collect();
    let pm_meds: HashMap<i64, i64> = pms.into_iter().map(|p| (p.id, p.medication_id)).collect();

    if prn_sched_ids.is_empty() && prn_pm_ids.is_empty() {
        return Ok((Vec::new(), None));
    }
    let mut source_cond = Condition::any();
    if !prn_sched_ids.is_empty() {
        source_cond = source_cond.add(
            Condition::all()
                .add(medication_take::Column::ScheduleId.is_in(prn_sched_ids))
                .add(medication_take::Column::PersonMedicationId.is_null()),
        );
    }
    if !prn_pm_ids.is_empty() {
        source_cond = source_cond.add(
            Condition::all()
                .add(medication_take::Column::PersonMedicationId.is_in(prn_pm_ids))
                .add(medication_take::Column::ScheduleId.is_null()),
        );
    }

    let zone = care_zone(tenant).await?;
    let start = dose_day_start(event.started_on, zone)?;
    let end = event
        .ended_on
        .unwrap_or_else(|| Utc::now().with_timezone(&zone).date_naive());
    let until = dose_day_start(end.succ_opt().ok_or(OperationError::Unavailable)?, zone)?;
    use medication_take::Column::{Id, TakenAt};
    let dates = Condition::all()
        .add(TakenAt.gte(start))
        .add(TakenAt.lt(until));
    let mut query = medication_take::Entity::find()
        .in_tenant(household_id)
        .filter(source_cond)
        .filter(medication_take::Column::TakenAt.is_not_null())
        .filter(if page.other_dates { dates.not() } else { dates });
    if !linked_take_ids.is_empty() {
        query = query.filter(Id.is_not_in(linked_take_ids.iter().copied()));
    }
    if let Some(id) = page.before
        && let Some(anchor) = query.clone().filter(Id.eq(id)).one(db).await?
        && let Some(time) = anchor.taken_at
    {
        query = query.filter(
            Condition::any()
                .add(TakenAt.lt(time))
                .add(Condition::all().add(TakenAt.eq(time)).add(Id.lt(id))),
        );
    }
    let mut takes = query
        .order_by_desc(medication_take::Column::TakenAt)
        .order_by_desc(medication_take::Column::Id)
        .limit(51)
        .all(db)
        .await?;
    let older = if takes.len() > 50 {
        takes.pop();
        takes.last().map(|take| take.id)
    } else {
        None
    };

    let mut med_ids = Vec::new();
    for take in &takes {
        if let Some(id) = take
            .taken_from_medication_id
            .or_else(|| {
                take.schedule_id
                    .and_then(|sid| sched_meds.get(&sid).copied())
            })
            .or_else(|| {
                take.person_medication_id
                    .and_then(|pid| pm_meds.get(&pid).copied())
            })
        {
            med_ids.push(id);
        }
    }
    let meds: HashMap<i64, String> = if med_ids.is_empty() {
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
            .collect()
    };

    let options = takes
        .into_iter()
        .filter_map(|t| {
            let taken_at = t.taken_at?;
            let med_id = t
                .taken_from_medication_id
                .or_else(|| t.schedule_id.and_then(|sid| sched_meds.get(&sid).copied()))
                .or_else(|| {
                    t.person_medication_id
                        .and_then(|pid| pm_meds.get(&pid).copied())
                });
            let med_name = med_id
                .and_then(|id| meds.get(&id).cloned())
                .unwrap_or_else(|| "Medication".to_owned());
            Some(BrowserPrnTakeOption {
                id: t.id,
                portable_id: t.portable_id,
                medication_name: med_name,
                dose_amount: t.dose_amount.map(|d| d.normalize().to_string()),
                dose_unit: t.dose_unit,
                taken_at: taken_at
                    .and_utc()
                    .with_timezone(&zone)
                    .format("%Y-%m-%d %H:%M UTC%:z")
                    .to_string(),
            })
        })
        .collect();
    Ok((options, older))
}

pub async fn show(
    ctx: &AppContext,
    tenant: &TenantTransaction,
    person_id: i64,
    id: &str,
    page: DosePage,
) -> Result<BrowserHealthEventDetail, OperationError> {
    show_with_projection(ctx, tenant, person_id, id, page, false).await
}

pub(crate) async fn show_for_read(
    ctx: &AppContext,
    tenant: &TenantTransaction,
    person_id: i64,
    id: &str,
    page: DosePage,
) -> Result<BrowserHealthEventDetail, OperationError> {
    show_with_projection(ctx, tenant, person_id, id, page, true).await
}

async fn show_with_projection(
    ctx: &AppContext,
    tenant: &TenantTransaction,
    person_id: i64,
    id: &str,
    page: DosePage,
    reuse_medication_links: bool,
) -> Result<BrowserHealthEventDetail, OperationError> {
    let row = super::selected(tenant, id).await?;
    if row.person_id != person_id {
        return Err(OperationError::NotFound);
    }
    let db = tenant.transaction();
    let med_links = medication_links_for_events(tenant, &[row.id])
        .await?
        .remove(&row.id)
        .unwrap_or_default();
    let data = if reuse_medication_links {
        sync::health_events::value_for_show(db, &row, &med_links, None).await?
    } else {
        sync::health_events::values(db, std::slice::from_ref(&row))
            .await?
            .into_iter()
            .next()
            .ok_or(OperationError::Unavailable)?
    };
    assemble_detail(ctx, tenant, page, &row, med_links, data, None).await
}

fn entry_view(
    data: crate::views::health_events::HealthEventEntry,
) -> Result<BrowserEntryView, OperationError> {
    let response = HealthEventEntryResponse { data };
    let entry_etag = entries::response_etag(&response)?;
    let entry = response.data;
    Ok(BrowserEntryView {
        id: entry.id,
        portable_id: entry.portable_id,
        entry_kind: entry.entry_kind.as_str(),
        occurred_on: entry.occurred_on,
        occurred_time: entry.occurred_time,
        time_zone: entry.time_zone,
        title: entry.title,
        body: entry.body,
        severity: entry.severity.map(|severity| match severity {
            HealthEventSeverity::Mild => "mild",
            HealthEventSeverity::Moderate => "moderate",
            HealthEventSeverity::Severe => "severe",
        }),
        measurement_kind: entry.measurement_kind,
        measurement_value: entry.measurement_value,
        measurement_unit: entry.measurement_unit,
        measurement_source: entry.measurement_source,
        contact_kind: entry.contact_kind,
        care_action: entry.care_action,
        clinician_name: entry.clinician_name,
        practice_name: entry.practice_name,
        action_taken: entry.action_taken,
        source: entry.source,
        tags: entry.tags,
        etag: entry_etag,
    })
}

async fn assemble_detail(
    ctx: &AppContext,
    tenant: &TenantTransaction,
    page: DosePage,
    row: &health_event::Model,
    med_links: Vec<health_event_medication::Model>,
    data: crate::views::health_events::HealthEvent,
    options: Option<read::EpisodeOptions>,
) -> Result<BrowserHealthEventDetail, OperationError> {
    let person_id = row.person_id;
    let household_id = tenant.scope().household_id;
    let db = tenant.transaction();
    let response = HealthEventResponse { data };
    let summary = summarize_row(row, med_links, &response)?;
    let api_value = response.data;

    let entry_views = api_value
        .entries
        .into_iter()
        .map(entry_view)
        .collect::<Result<Vec<_>, _>>()?;
    let cond_links = api_value.conditions;
    let linked_cond_ids: HashSet<i64> = cond_links.iter().map(|c| c.condition_id).collect();
    let conditions_out = cond_links
        .into_iter()
        .map(|c| BrowserConditionLinkView {
            id: c.id,
            condition_id: c.condition_id,
            condition_portable_id: c.condition_portable_id,
            title: c.title,
            activity_status: c.activity_status.as_str(),
            certainty: c.certainty.as_str(),
            provenance: c.provenance.as_str(),
            notes: c.notes,
        })
        .collect();

    let dose_links = api_value.dose_links;
    let linked_take_ids: HashSet<i64> = dose_links.iter().map(|d| d.medication_take_id).collect();
    let dose_links_out = dose_links
        .into_iter()
        .map(|d| BrowserDoseLinkView {
            id: d.id,
            medication_take_id: d.medication_take_id,
            medication_name: d.medication_name,
            dose_amount: d.dose_amount,
            dose_unit: d.dose_unit,
            taken_at: d.taken_at,
            entry_id: d.entry_id,
            reason: d.reason,
        })
        .collect();

    let rel_links = api_value.related_episodes;
    let linked_rel_ids: HashSet<i64> = rel_links
        .iter()
        .map(|r| r.related_health_event_id)
        .collect();
    let related_out = rel_links
        .into_iter()
        .map(|r| BrowserRelationView {
            id: r.id,
            related_health_event_id: r.related_health_event_id,
            related_health_event_portable_id: r.related_health_event_portable_id,
            title: r.title,
            event_kind: match r.event_kind {
                crate::views::health_events::HealthEventKind::Illness => "illness",
                crate::views::health_events::HealthEventKind::SuspectedSideEffect => {
                    "suspected_side_effect"
                }
            },
            started_on: r.started_on,
            ended_on: r.ended_on,
            relation_kind: r.relation_kind.as_str(),
        })
        .collect();

    let settings = ctx.config.settings.as_ref();
    let ai_summary_enabled = ai_summary::available(tenant, settings, person_id).await?;
    let ai_summary_view = if ai_summary_enabled && options.is_none() {
        ai_summary::read_optional(tenant, settings, row)
            .await?
            .map(BrowserAiSummaryView::from)
    } else {
        None
    };

    let condition_options = if options.is_none_or(|options| options.conditions) {
        conditions::browser::options(tenant, person_id)
            .await?
            .into_iter()
            .filter(|c| !linked_cond_ids.contains(&c.id))
            .collect()
    } else {
        Vec::new()
    };

    let (prn_take_options, older_doses_before) = if options.is_none_or(|options| options.doses) {
        prn_take_options_for_event(tenant, row, &linked_take_ids, page).await?
    } else {
        (Vec::new(), None)
    };

    let other_events = if options.is_none_or(|options| options.other_events) {
        health_event::Entity::find()
            .in_tenant(household_id)
            .filter(health_event::Column::PersonId.eq(person_id))
            .filter(health_event::Column::Id.ne(row.id))
            .order_by_desc(health_event::Column::StartedOn)
            .order_by_desc(health_event::Column::Id)
            .limit(50)
            .all(db)
            .await?
    } else {
        Vec::new()
    };
    let related_episode_options = other_events
        .into_iter()
        .filter(|e| !linked_rel_ids.contains(&e.id))
        .map(|e| BrowserRelatedEpisodeOption {
            id: e.id,
            portable_id: e.portable_id,
            title: e.title,
            started_on: e.started_on.format("%Y-%m-%d").to_string(),
            ended_on: e.ended_on.map(|d| d.format("%Y-%m-%d").to_string()),
        })
        .collect();

    Ok(BrowserHealthEventDetail {
        event: summary,
        entries: entry_views,
        conditions: conditions_out,
        dose_links: dose_links_out,
        related_episodes: related_out,
        ai_summary: ai_summary_view,
        ai_summary_enabled,
        condition_options,
        prn_take_options,
        older_doses_before,
        related_episode_options,
    })
}

pub async fn medication_options(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<Vec<medication::Model>, OperationError> {
    access::recheck(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::View).await?;
    medication_choices(tenant, person_id)
        .order_by_asc(medication::Column::Name)
        .order_by_asc(medication::Column::Id)
        .all(tenant.transaction())
        .await
        .map_err(Into::into)
}

fn medication_choices(
    tenant: &TenantTransaction,
    person_id: i64,
) -> sea_orm::Select<medication::Entity> {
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
    access::medication_scope(tenant).filter(
        Condition::any()
            .add(medication::Column::Id.in_subquery(schedules))
            .add(medication::Column::Id.in_subquery(assignments)),
    )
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
        let (_, api_etag) = sync::health_events::representation(tenant.transaction(), &row).await?;
        let supplied = draft.get("etag").map(String::as_str);
        if supplied != Some(etag.as_str()) && supplied != Some(api_etag.as_str()) {
            return Err(OperationError::Conflict {
                code: "sync_conflict".into(),
                details: json!({"error":"Record has changed since it was last read"}),
            });
        }
        Some(api_etag)
    } else {
        None
    };
    let field = |key: &str| draft.get(key).map_or("", String::as_str);
    if !matches!(field("ongoing"), "" | "1") || !matches!(field("medical_help_sought"), "" | "1") {
        return Err(invalid("health_event"));
    }
    let mut ids = HashSet::new();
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

pub(crate) async fn care_zone(tenant: &TenantTransaction) -> Result<chrono_tz::Tz, OperationError> {
    crate::models::care::weekly_recap::household_zone(tenant).await
}

pub async fn close(
    tenant: &TenantTransaction,
    person_id: i64,
    id: &str,
    draft: &HashMap<String, String>,
    provenance: &CredentialProvenance,
) -> Result<health_event::Model, OperationError> {
    sync::lock(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::Manage).await?;
    if draft.keys().any(|key| {
        !matches!(
            key.as_str(),
            "authenticity_token" | "etag" | "ended_on" | "ended_time" | "locale"
        )
    }) {
        return Err(invalid("health_event"));
    }
    let supplied = draft
        .get("etag")
        .filter(|tag| !tag.trim().is_empty())
        .ok_or_else(|| invalid("etag"))?;
    let (row, _, etag) = event(tenant, person_id, id).await?;
    let (_, api_etag) = sync::health_events::representation(tenant.transaction(), &row).await?;
    if row.ended_on.is_some() || (supplied != &etag && supplied != &api_etag) {
        return Err(OperationError::Conflict {
            code: "sync_conflict".into(),
            details: json!({"error":"Record has changed since it was last read"}),
        });
    }
    let today = Utc::now()
        .with_timezone(&care_zone(tenant).await?)
        .date_naive();
    let latest_entry =
        entries::ordered_for_events(tenant.transaction(), row.household_id, &[row.id])
            .await?
            .into_iter()
            .map(|entry| entry.occurred_on)
            .max();
    let earliest_end = std::cmp::max(latest_entry.unwrap_or(row.started_on), row.started_on);
    let date = draft.get("ended_on").ok_or_else(|| invalid("ended_on"))?;
    let ended_on = entries::parse_date_text(date, "ended_on")?;
    if !(earliest_end..=today).contains(&ended_on) {
        return Err(invalid("ended_on"));
    }
    let ended_time = match draft.get("ended_time").map(|s| s.trim()) {
        Some(raw) if !raw.is_empty() => Some(entries::parse_time_text(raw)?),
        _ => None,
    };
    sync::health_events::apply_typed(
        tenant,
        &sync::health_events::HealthInput::close_browser(id, api_etag, ended_on, ended_time),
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
    let (_, api_etag) = sync::health_events::representation(tenant.transaction(), &row).await?;
    if expected != etag && expected != api_etag {
        return Err(OperationError::Conflict {
            code: "sync_conflict".into(),
            details: json!({"error":"Record has changed since it was last read"}),
        });
    }
    sync::health_events::apply_typed(
        tenant,
        &sync::health_events::HealthInput::delete(id, Some(api_etag)),
        provenance,
    )
    .await?;
    Ok(())
}

fn entry_attrs_from_draft(
    draft: &HashMap<String, String>,
    create: bool,
) -> Result<entries::EntryAttributes, OperationError> {
    let mut map = Map::new();
    for key in [
        "entry_kind",
        "occurred_on",
        "occurred_time",
        "time_zone",
        "title",
        "body",
        "severity",
        "measurement_kind",
        "measurement_value",
        "measurement_unit",
        "measurement_source",
        "contact_kind",
        "clinician_name",
        "practice_name",
        "action_taken",
        "source",
    ] {
        if let Some(raw) = draft.get(key) {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                if !create {
                    map.insert(key.to_owned(), Value::Null);
                }
            } else {
                let value = if key == "body" { raw.as_str() } else { trimmed };
                map.insert(key.to_owned(), Value::String(value.to_owned()));
            }
        }
    }
    if let Some(code) = draft.get("care_action")
        && (create || code != "saved")
    {
        let choice = if code.is_empty() {
            Value::Null
        } else {
            let catalogue = draft
                .get("care_catalogue")
                .ok_or_else(|| invalid("care_action"))?;
            serde_json::json!({"code":code,"catalogue":catalogue})
        };
        map.insert("care_action".into(), choice);
    }
    if let Some(raw) = draft.get("tags") {
        let tags: Vec<Value> = raw
            .split(',')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(|t| Value::String(t.to_owned()))
            .collect();
        if !tags.is_empty() || !create {
            map.insert("tags".to_owned(), Value::Array(tags));
        }
    }
    if !create {
        let selected_kind = draft.get("entry_kind").map(String::as_str);
        for (kind, fields) in [
            (
                "observation",
                &[
                    "severity",
                    "measurement_kind",
                    "measurement_value",
                    "measurement_unit",
                    "measurement_source",
                ][..],
            ),
            (
                "care_contact",
                &[
                    "care_action",
                    "contact_kind",
                    "clinician_name",
                    "practice_name",
                    "action_taken",
                ][..],
            ),
        ] {
            if selected_kind != Some(kind) {
                for field in fields {
                    map.entry((*field).to_owned()).or_insert(Value::Null);
                }
            }
        }
        if map.get("occurred_time").is_some_and(Value::is_null) {
            map.entry("time_zone".to_owned()).or_insert(Value::Null);
        }
    }
    if create {
        map.entry("entry_kind".to_owned())
            .or_insert_with(|| Value::String("note".to_owned()));
    }
    entries::parse_attributes(&map, create, false)
}

pub async fn create_entry(
    tenant: &TenantTransaction,
    person_id: i64,
    event_id: &str,
    draft: &HashMap<String, String>,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    let attrs = entry_attrs_from_draft(draft, true)?;
    let expected = draft.get("etag").map_or("", String::as_str);
    entries::create_browser(tenant, event_id, person_id, expected, attrs, provenance).await?;
    Ok(())
}

pub async fn update_entry(
    tenant: &TenantTransaction,
    person_id: i64,
    event_id: &str,
    entry_id: &str,
    draft: &HashMap<String, String>,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    let attrs = entry_attrs_from_draft(draft, false)?;
    let expected = draft.get("etag").map(String::as_str);
    entries::update(
        tenant,
        event_id,
        entry_id,
        Some(person_id),
        expected,
        attrs,
        provenance,
    )
    .await?;
    Ok(())
}

pub async fn delete_entry(
    tenant: &TenantTransaction,
    person_id: i64,
    event_id: &str,
    entry_id: &str,
    expected: &str,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    entries::delete(
        tenant,
        event_id,
        entry_id,
        Some(person_id),
        Some(expected),
        provenance,
    )
    .await?;
    Ok(())
}

pub async fn link_dose(
    tenant: &TenantTransaction,
    person_id: i64,
    event_id: &str,
    draft: &HashMap<String, String>,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    let take_id = draft
        .get("medication_take_id")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| invalid("medication_take_id"))?;
    let entry_id = draft
        .get("entry_id")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty());
    let reason = draft
        .get("reason")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    links::create_dose_link(
        tenant,
        event_id,
        Some(person_id),
        draft.get("etag").map(String::as_str),
        links::DoseLinkInput {
            medication_take_id: take_id,
            entry_id,
            reason,
        },
        provenance,
    )
    .await?;
    Ok(())
}

pub async fn unlink_dose(
    tenant: &TenantTransaction,
    person_id: i64,
    event_id: &str,
    link_id: &str,
    expected: &str,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    links::delete_dose_link(
        tenant,
        event_id,
        link_id,
        Some(person_id),
        Some(expected),
        provenance,
    )
    .await?;
    Ok(())
}

pub async fn link_condition(
    tenant: &TenantTransaction,
    person_id: i64,
    event_id: &str,
    draft: &HashMap<String, String>,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    let condition_id = draft
        .get("condition_id")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| invalid("condition_id"))?;
    let notes = draft
        .get("notes")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    links::link_condition(
        tenant,
        event_id,
        Some(person_id),
        draft.get("etag").map(String::as_str),
        condition_id,
        notes,
        provenance,
    )
    .await?;
    Ok(())
}

pub async fn unlink_condition(
    tenant: &TenantTransaction,
    person_id: i64,
    event_id: &str,
    condition_id: &str,
    expected: &str,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    links::unlink_condition(
        tenant,
        event_id,
        condition_id,
        Some(person_id),
        Some(expected),
        provenance,
    )
    .await?;
    Ok(())
}

pub async fn link_relation(
    tenant: &TenantTransaction,
    person_id: i64,
    event_id: &str,
    draft: &HashMap<String, String>,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    let related_id = draft
        .get("related_health_event_id")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| invalid("related_health_event_id"))?;
    let relation_kind = draft
        .get("relation_kind")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| HealthEventRelationKind::parse(s).ok_or_else(|| invalid("relation_kind")))
        .transpose()?
        .unwrap_or(HealthEventRelationKind::Related);
    links::link_relation(
        tenant,
        event_id,
        Some(person_id),
        draft.get("etag").map(String::as_str),
        related_id,
        relation_kind,
        provenance,
    )
    .await?;
    Ok(())
}

pub async fn unlink_relation(
    tenant: &TenantTransaction,
    person_id: i64,
    event_id: &str,
    related_id: &str,
    expected: &str,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    links::unlink_relation(
        tenant,
        event_id,
        related_id,
        Some(person_id),
        Some(expected),
        provenance,
    )
    .await?;
    Ok(())
}

pub async fn refresh_ai_summary(
    ctx: &AppContext,
    scope: &crate::models::access::HouseholdScope,
    person_id: i64,
    event_id: &str,
    provenance: &CredentialProvenance,
) -> Result<BrowserAiSummaryView, OperationError> {
    let res = ai_summary::generate(
        &ctx.db,
        scope,
        ctx.config.settings.as_ref(),
        event_id,
        Some(person_id),
        provenance,
    )
    .await?;
    Ok(BrowserAiSummaryView {
        id: res.data.id,
        is_ai_generated: res.data.is_ai_generated,
        label: res.data.label,
        summary_text: res.data.summary_text,
        source_entry_ids: res.data.source_entry_ids,
        source_dose_link_ids: res.data.source_dose_link_ids,
        model_name: res.data.model_name,
        generated_at: res.data.generated_at,
    })
}
