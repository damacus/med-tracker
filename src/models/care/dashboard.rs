use crate::models::{
    access::{self, TenantTransaction},
    care::{dose_occurrences, doses, treatment_command::AdministrationKind, treatments},
    entities::{
        account, active_storage_attachment, medication, medication_take, person, person_medication,
        schedule,
    },
    errors::OperationError,
    ids::{MedicationId, PersonId},
    profile,
};
use chrono::{Timelike, Utc};
use sea_orm::{ColumnTrait, Condition, EntityTrait, QueryFilter, QueryOrder};
use std::collections::{HashMap, HashSet};

pub async fn read(
    tenant: &TenantTransaction,
    zone: chrono_tz::Tz,
    selected: Option<i64>,
    slug: &str,
) -> Result<Snapshot, OperationError> {
    access::recheck(tenant).await?;
    super::person_schedules::projection::refresh(tenant).await?;
    let db = tenant.transaction();
    let household = tenant.scope().household_id;
    let people = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.in_subquery(access::participating_people(tenant.membership())))
        .order_by_asc(person::Column::Name)
        .all(db)
        .await?;
    if selected.is_some_and(|id| !people.iter().any(|person| person.id == id)) {
        return Err(OperationError::NotFound);
    }
    let ids: Vec<i64> = people
        .iter()
        .filter(|person| selected.is_none_or(|id| person.id == id))
        .map(|person| person.id)
        .collect();
    let linked_people = account::Entity::find()
        .filter(account::Column::PersonId.is_in(people.iter().map(|person| person.id)))
        .all(db)
        .await?
        .into_iter()
        .map(|account| account.person_id)
        .collect::<HashSet<_>>();
    let mut attachments: HashSet<i64> = active_storage_attachment::Entity::find()
        .filter(active_storage_attachment::Column::HouseholdId.eq(household))
        .filter(active_storage_attachment::Column::RecordType.eq("Person"))
        .filter(active_storage_attachment::Column::Name.eq("avatar"))
        .filter(
            active_storage_attachment::Column::RecordId.is_in(
                people
                    .iter()
                    .filter(|person| !linked_people.contains(&person.id))
                    .map(|person| person.id)
                    .collect::<Vec<_>>(),
            ),
        )
        .all(db)
        .await?
        .into_iter()
        .map(|row| row.record_id)
        .collect();
    attachments.extend(
        profile::avatar::account_avatar_people(
            tenant,
            &people.iter().map(|person| person.id).collect::<Vec<_>>(),
        )
        .await?,
    );
    let gravatars = profile::gravatar::for_visible_people(tenant, &people, &attachments).await?;
    let schedules = schedule::Entity::find()
        .filter(schedule::Column::HouseholdId.eq(household))
        .filter(schedule::Column::PersonId.is_in(ids.clone()))
        .filter(schedule::Column::RetiredAt.is_null())
        .all(db)
        .await?;
    let assignments = person_medication::Entity::find()
        .filter(person_medication::Column::HouseholdId.eq(household))
        .filter(person_medication::Column::PersonId.is_in(ids.clone()))
        .filter(person_medication::Column::RetiredAt.is_null())
        .all(db)
        .await?;
    let as_needed_schedules: HashSet<_> = schedules
        .iter()
        .filter(|source| dose_occurrences::schedule_as_needed(source))
        .map(|source| source.id)
        .collect();
    let now = Utc::now();
    let today = now.with_timezone(&zone).date_naive();
    let recent_takes: Vec<_> = medication_take::Entity::find()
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
        .filter(medication_take::Column::TakenAt.gte((now - chrono::Duration::days(2)).naive_utc()))
        .filter(medication_take::Column::TakenAt.lte((now + chrono::Duration::days(1)).naive_utc()))
        .all(db)
        .await?
        .into_iter()
        .filter(|take| {
            take.taken_at
                .is_some_and(|time| time.and_utc().with_timezone(&zone).date_naive() == today)
        })
        .collect();
    dose_occurrences::dashboard_capacity(recent_takes.len())?;
    let recent_take_ids: HashSet<_> = recent_takes.iter().map(|take| take.id).collect();
    let blocked = doses::dashboard_timing(tenant, &schedules, &assignments, now, zone).await?;
    let previews: HashMap<_, _> = schedules
        .iter()
        .map(|record| {
            (
                record.id,
                doses::browser_schedule_preview(
                    record.clone(),
                    now.with_timezone(&crate::models::care::person_schedules::execution_zone(
                        record, zone,
                    ))
                    .date_naive(),
                ),
            )
        })
        .collect();
    let mut schedules = treatments::projection::serialize_schedules(db, tenant, schedules).await?;
    for schedule in &mut schedules {
        if let Some(preview) = previews.get(&schedule.source.id) {
            schedule.source.active = preview.available;
            schedule.source.dose_amount.clone_from(&preview.amount);
            schedule.source.dose_unit.clone_from(&preview.unit);
        }
    }
    let assignments =
        treatments::projection::serialize_assignments(db, tenant, assignments).await?;
    let medicines = access::medication_scope(tenant)
        .filter(
            medication::Column::Id.is_in(
                schedules
                    .iter()
                    .map(|card| card.source.medication_id)
                    .chain(assignments.iter().map(|card| card.source.medication_id)),
            ),
        )
        .all(db)
        .await?;
    let medicine_by_id = medicines
        .iter()
        .map(|medicine| (medicine.id, medicine))
        .collect();
    let stock =
        treatments::dashboard_stock(tenant, &schedules, &assignments, &medicine_by_id).await?;
    let cards = schedules
        .into_iter()
        .map(|card| {
            let id = card.source.id;
            (
                SourceKey::Schedule(id),
                card.source,
                as_needed_schedules.contains(&id),
                &stock.schedules,
            )
        })
        .chain(assignments.into_iter().map(|card| {
            (
                SourceKey::Assignment(card.source.id),
                card.source,
                card.administration_kind == AdministrationKind::AsNeeded,
                &stock.assignments,
            )
        }));
    let person_by_id: HashMap<_, _> = people.iter().map(|person| (person.id, person)).collect();
    let projected = dose_occurrences::with_dashboard_timezone(
        zone,
        dose_occurrences::projected_for_dashboard(tenant, &ids, today),
    )
    .await?;
    let mut rows = Vec::new();
    for (source, card, as_needed, stock) in cards {
        let person_id = card.person_id;
        if !person_by_id.contains_key(&person_id) {
            continue;
        }
        let Some(medicine) = medicine_by_id.get(&card.medication_id) else {
            continue;
        };
        let source_id = source.id();
        let kind = source.name();
        let source_rows: Vec<_> = projected
            .iter()
            .filter(|row| row.source == source)
            .collect();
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
            recent_takes
                .iter()
                .filter(|take| {
                    !represented_takes.contains(&take.id)
                        && match source {
                            SourceKey::Schedule(id) => take.schedule_id == Some(id),
                            SourceKey::Assignment(id) => take.person_medication_id == Some(id),
                        }
                })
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
                Outcome::Open if !stock.get(&source_id).copied().unwrap_or(false) => {
                    Status::OutOfStock
                }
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
            let record_url = format!("/households/{slug}/dashboard?{}", record_query.finish());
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
                stock_ids: card
                    .eligible_stock_medication_ids
                    .iter()
                    .copied()
                    .map(MedicationId::from_database)
                    .collect(),
                as_needed,
                can_record_outcome: occurrence_actionable
                    && !as_needed
                    && card.can_record
                    && outcome == Outcome::Open
                    && scheduled.is_none_or(|time| time.with_timezone(&Utc) <= now),
                outcome,
                status,
                period,
                can_record: occurrence_actionable && card.can_record && status == Status::Available,
                record_url,
                history_url,
            });
        }
    }
    rows.sort_by(|left, right| left.order().cmp(&right.order()));
    let people = people
        .into_iter()
        .map(|person| PersonOption {
            id: PersonId::from_database(person.id),
            initials: initials(&person.name),
            name: person.name,
            avatar: attachments.contains(&person.id),
            gravatar_url: gravatars.get(&person.id).cloned(),
        })
        .collect();
    Ok(Snapshot {
        people,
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
use view::{Period, PersonOption, Status, TimelineRow};

fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

fn dose_unit(unit: &str, amount: &str) -> String {
    if amount != "1" && matches!(unit, "tablet" | "capsule" | "puff" | "drop") {
        format!("{unit}s")
    } else {
        unit.to_owned()
    }
}
