use crate::models::{
    access::{self, TenantTransaction},
    care::{dose_occurrences, doses, person_selector, treatments},
    entities::{medication, medication_take, person, person_medication, schedule},
    errors::OperationError,
    ids::{MedicationId, PersonId},
};
use chrono::{Timelike, Utc};
use sea_orm::{ColumnTrait, Condition, EntityTrait, QueryFilter, QueryOrder};
use std::collections::{HashMap, HashSet};

mod page;
pub(super) use page::disclosure;
pub(crate) use page::{PageRead, Reader, Selection, read_page};

struct DashboardSource {
    key: SourceKey,
    person_id: i64,
    medication_id: i64,
    active: bool,
    paused: bool,
    as_needed: bool,
    dose_amount: Option<String>,
    dose_unit: Option<String>,
}

struct Sources {
    schedules: Vec<schedule::Model>,
    assignments: Vec<person_medication::Model>,
    read: dose_occurrences::DashboardRead,
}

pub async fn read(
    tenant: &TenantTransaction,
    zone: chrono_tz::Tz,
    selected: Option<i64>,
    slug: &str,
) -> Result<Snapshot, OperationError> {
    access::recheck(tenant).await?;
    let db = tenant.transaction();
    let people = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.in_subquery(access::participating_people(tenant.membership())))
        .order_by_asc(person::Column::Name)
        .all(db)
        .await?;
    let ids = selected_people(&people, selected)?;
    let options = person_selector::options(tenant, &people).await?;
    let sources = load_sources(tenant, &ids, dose_occurrences::DashboardRead::Standard).await?;
    read_panel(tenant, zone, selected, slug, &people, options, sources).await
}

fn selected_people(
    people: &[person::Model],
    selected: Option<i64>,
) -> Result<Vec<i64>, OperationError> {
    if selected.is_some_and(|id| !people.iter().any(|person| person.id == id)) {
        return Err(OperationError::NotFound);
    }
    Ok(people
        .iter()
        .filter(|person| selected.is_none_or(|id| person.id == id))
        .map(|person| person.id)
        .collect())
}

async fn load_sources(
    tenant: &TenantTransaction,
    ids: &[i64],
    read: dose_occurrences::DashboardRead,
) -> Result<Sources, OperationError> {
    let db = tenant.transaction();
    let household = tenant.scope().household_id;
    let schedules = schedule::Entity::find()
        .filter(schedule::Column::HouseholdId.eq(household))
        .filter(schedule::Column::PersonId.is_in(ids.iter().copied()))
        .filter(
            Condition::any()
                .add(schedule::Column::RetiredAt.is_null())
                .add(
                    Condition::all()
                        .add(schedule::Column::PersonScheduleId.is_not_null())
                        .add(schedule::Column::ExecutionEndedAt.is_null()),
                ),
        )
        .all(db)
        .await?;
    let schedules =
        super::person_schedules::projection::dashboard_schedules(tenant, schedules).await?;
    let assignments = person_medication::Entity::find()
        .filter(person_medication::Column::HouseholdId.eq(household))
        .filter(person_medication::Column::PersonId.is_in(ids.iter().copied()))
        .filter(person_medication::Column::RetiredAt.is_null())
        .all(db)
        .await?;
    Ok(Sources {
        schedules,
        assignments,
        read,
    })
}

async fn read_panel(
    tenant: &TenantTransaction,
    zone: chrono_tz::Tz,
    selected: Option<i64>,
    slug: &str,
    people: &[person::Model],
    options: Vec<person_selector::PersonOption>,
    Sources {
        schedules,
        assignments,
        read,
    }: Sources,
) -> Result<Snapshot, OperationError> {
    let db = tenant.transaction();
    let household = tenant.scope().household_id;
    let now = Utc::now();
    let today = now.with_timezone(&zone).date_naive();
    let has_sources = !schedules.is_empty() || !assignments.is_empty();
    let recent_takes = if has_sources {
        let (day_start, day_end) = dose_occurrences::dashboard_day(today, zone);
        medication_take::Entity::find()
            .filter(medication_take::Column::HouseholdId.eq(household))
            .filter(
                Condition::any()
                    .add(
                        medication_take::Column::ScheduleId
                            .is_in(schedules.iter().map(|row| row.id).collect::<Vec<_>>()),
                    )
                    .add(
                        medication_take::Column::PersonMedicationId
                            .is_in(assignments.iter().map(|row| row.id).collect::<Vec<_>>()),
                    ),
            )
            .filter(medication_take::Column::TakenAt.gte(day_start))
            .filter(medication_take::Column::TakenAt.lt(day_end))
            .all(db)
            .await?
    } else {
        Vec::new()
    };
    dose_occurrences::dashboard_capacity(recent_takes.len())?;
    let recent_take_ids: HashSet<_> = recent_takes.iter().map(|take| take.id).collect();
    let blocked = doses::dashboard_timing(tenant, &schedules, &assignments, now, zone).await?;
    let projected = dose_occurrences::with_dashboard_timezone(
        zone,
        dose_occurrences::projected_for_dashboard(tenant, &schedules, &assignments, today, read),
    )
    .await?;
    let medicines = if has_sources {
        access::medication_scope(tenant)
            .filter(
                medication::Column::Id.is_in(
                    schedules
                        .iter()
                        .map(|card| card.medication_id)
                        .chain(assignments.iter().map(|card| card.medication_id)),
                ),
            )
            .all(db)
            .await?
    } else {
        Vec::new()
    };
    let medicine_by_id = medicines
        .iter()
        .map(|medicine| (medicine.id, medicine))
        .collect();
    let stock = treatments::projection::dashboard_source_stock(
        tenant,
        &schedules,
        &assignments,
        &medicine_by_id,
    )
    .await?;
    let cards = schedules
        .into_iter()
        .map(|record| {
            let date = now
                .with_timezone(&super::person_schedules::execution_zone(&record, zone))
                .date_naive();
            let as_needed = dose_occurrences::schedule_as_needed(&record);
            let (id, person_id, medication_id, active) = (
                record.id,
                record.person_id,
                record.medication_id,
                record.active,
            );
            let preview = doses::browser_schedule_preview(record, date);
            DashboardSource {
                key: SourceKey::Schedule(id),
                person_id,
                medication_id,
                active: preview.available,
                paused: !active,
                as_needed,
                dose_amount: preview.amount,
                dose_unit: preview.unit,
            }
        })
        .chain(assignments.into_iter().map(|record| {
            DashboardSource {
                key: SourceKey::Assignment(record.id),
                person_id: record.person_id,
                medication_id: record.medication_id,
                active: record.active,
                paused: !record.active,
                as_needed: record.administration_kind != 0,
                dose_amount: record
                    .dose_amount
                    .map(|value| value.normalize().to_string()),
                dose_unit: record.dose_unit,
            }
        }));
    let person_by_id: HashMap<_, _> = people.iter().map(|person| (person.id, person)).collect();
    let mut rows = Vec::new();
    let mut by_source: HashMap<_, Vec<_>> = HashMap::new();
    for row in &projected {
        by_source.entry(row.source).or_default().push(row);
    }
    let mut takes_by_source: HashMap<_, Vec<_>> = HashMap::new();
    for take in &recent_takes {
        if let Some(id) = take.schedule_id {
            takes_by_source
                .entry(SourceKey::Schedule(id))
                .or_default()
                .push(take);
        }
        if let Some(id) = take.person_medication_id {
            takes_by_source
                .entry(SourceKey::Assignment(id))
                .or_default()
                .push(take);
        }
    }
    for card in cards {
        let source = card.key;
        let as_needed = card.as_needed;
        let person_id = card.person_id;
        let Some(person) = person_by_id.get(&person_id) else {
            continue;
        };
        let can_record = crate::models::authorization::participating_person_access(
            tenant.membership(),
            person,
            access::PersonAccess::Record,
        );
        let eligible = stock.get(&source).map(Vec::as_slice).unwrap_or_default();
        let Some(medicine) = medicine_by_id.get(&card.medication_id) else {
            continue;
        };
        let source_id = source.id();
        let kind = source.name();
        let source_rows = by_source.remove(&source).unwrap_or_default();
        let mut slots = Vec::new();
        if as_needed {
            if card.active {
                slots.push((Outcome::Open, None, None, None));
            }
        } else {
            slots.extend(source_rows.iter().map(|row| {
                (
                    row.outcome,
                    row.scheduled_at,
                    row.medication_take.as_ref(),
                    Some(*row),
                )
            }));
        }
        let represented_takes: HashSet<_> = source_rows
            .iter()
            .filter_map(|row| row.medication_take.as_ref().map(|take| take.id))
            .collect();
        slots.extend(
            takes_by_source
                .remove(&source)
                .unwrap_or_default()
                .into_iter()
                .filter(|take| !represented_takes.contains(&take.id))
                .map(|take| (Outcome::Taken, None, Some(take), None)),
        );
        for (outcome, scheduled_at, take, occurrence) in slots {
            dose_occurrences::dashboard_capacity(rows.len().saturating_add(1))?;
            let actual_taken_at = take.and_then(|take| take.taken_at);
            let scheduled = scheduled_at.map(|time| time.and_utc().with_timezone(&zone));
            let display_time = scheduled_at
                .or(actual_taken_at)
                .map(|time| time.and_utc().with_timezone(&zone));
            let status = match outcome {
                Outcome::Taken => Status::Taken,
                Outcome::NotTaken => Status::NotTaken,
                Outcome::Open if occurrence.is_some_and(|row| !row.expected) => Status::Unavailable,
                Outcome::Open if card.paused => Status::Paused,
                Outcome::Open if eligible.is_empty() => Status::OutOfStock,
                Outcome::Open => match blocked.get(&(person_id, medicine.id)).copied() {
                    Some(doses::TimingBlock::MaxReached) => Status::MaxReached,
                    Some(doses::TimingBlock::Cooldown(minutes)) => Status::Cooldown(minutes),
                    _ if scheduled.is_some_and(|time| time.with_timezone(&Utc) > now) => {
                        Status::Upcoming
                    }
                    _ => Status::Available,
                },
            };
            let name = medicine
                .friendly_name
                .as_deref()
                .filter(|name| !name.is_empty())
                .or(medicine.name.as_deref())
                .unwrap_or("");
            let amount = take
                .and_then(|take| take.dose_amount)
                .map(|amount| amount.normalize().to_string())
                .or_else(|| {
                    occurrence
                        .and_then(|row| row.dose.as_ref())
                        .and_then(|dose| dose.amount.clone())
                })
                .unwrap_or_else(|| card.dose_amount.clone().unwrap_or_default());
            let unit = take
                .and_then(|take| take.dose_unit.as_deref())
                .or_else(|| {
                    occurrence
                        .and_then(|row| row.dose.as_ref())
                        .and_then(|dose| dose.unit.as_deref())
                })
                .unwrap_or_else(|| card.dose_unit.as_deref().unwrap_or_default());
            let period = Period::for_hour(display_time.map(|time| time.hour()));
            let occurrence_key = occurrence.map(|row| row.occurrence_key.as_str());
            let occurrence_etag = occurrence.and_then(|row| row.occurrence_etag.as_deref());
            let occurrence_actionable = occurrence.is_none_or(|row| row.actionable);
            let id = occurrence_key.map(str::to_owned).unwrap_or_else(|| {
                take.map(|take| format!("take-{}", take.id))
                    .unwrap_or_else(|| format!("{kind}-{source_id}-as-needed"))
            });
            let mut record_query = url::form_urlencoded::Serializer::new(String::new());
            record_query
                .append_pair("record_medication_id", &medicine.id.to_string())
                .append_pair("record_source_type", kind)
                .append_pair("record_source_id", &source_id.to_string())
                .append_pair("record_person_id", &person_id.to_string());
            if let Some(key) = occurrence_key {
                record_query.append_pair("record_occurrence_key", key);
            }
            if let Some(etag) = occurrence_etag {
                record_query.append_pair("record_occurrence_etag", etag);
            }
            let record_url = format!(
                "/households/{slug}/dashboard/dose-form?{}",
                record_query.finish()
            );
            let mut history_url = format!(
                "/households/{slug}/people/{person_id}/treatments/{}/{source_id}/doses",
                match source {
                    SourceKey::Schedule(_) => "schedules",
                    SourceKey::Assignment(_) => "assignments",
                }
            );
            if let Some(occurrence) = occurrence {
                history_url.push_str(&format!(
                    "?start_date={}&end_date={}#dose-occurrence-{}",
                    occurrence.window_start, occurrence.window_end, occurrence.occurrence_key
                ));
            }
            rows.push(TimelineRow {
                id,
                medication_take_id: take.map(|take| take.id),
                position: occurrence.map(|row| row.position),
                occurrence_key: occurrence_key.map(str::to_owned),
                occurrence_etag: occurrence_etag.map(str::to_owned),
                scheduled_at,
                actual_taken_at,
                display_time,
                person_id: PersonId::from_database(person_id),
                medication: name.to_owned(),
                icon: match medicine
                    .dose_unit
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "tablet" | "capsule" | "gummy" | "pill" => "pill",
                    "ml" | "drop" | "spray" => "droplet",
                    "iu" => "syringe",
                    _ => "medication",
                },
                dose: format!("{} {}", amount, dose_unit(unit, &amount)),
                source,
                medication_id: MedicationId::from_database(medicine.id),
                stock_ids: eligible
                    .iter()
                    .filter(|_| can_record)
                    .copied()
                    .map(MedicationId::from_database)
                    .collect(),
                as_needed,
                can_record_outcome: occurrence_actionable
                    && !as_needed
                    && can_record
                    && outcome == Outcome::Open
                    && scheduled.is_none_or(|time| time.with_timezone(&Utc) <= now),
                outcome,
                status,
                period,
                can_record: occurrence_actionable && can_record && status == Status::Available,
                record_url,
                history_url,
            });
        }
    }
    rows.sort_by(|left, right| left.order().cmp(&right.order()));
    Ok(Snapshot {
        people: options,
        rows,
        medicines,
        selected: selected.map(PersonId::from_database),
        zone,
        now,
        recent_take_ids,
        self_id: PersonId::from_database(tenant.membership().person_id),
        slug: slug.to_owned(),
    })
}

mod view;
pub(crate) use dose_occurrences::{Outcome, SourceKey};
pub use view::Snapshot;
use view::{Period, Status, TimelineRow};

fn dose_unit(unit: &str, amount: &str) -> String {
    if amount != "1" && matches!(unit, "tablet" | "capsule" | "puff" | "drop") {
        format!("{unit}s")
    } else {
        unit.to_owned()
    }
}
