use super::source_stock::{select_stock, source_stock};
use super::*;
use crate::models::{
    authorization,
    care::treatment_command::{AdministrationKind, DoseCycle, ScheduleType},
    entities::{membership, pause_period, person_medication},
};
use crate::views::treatments::{
    Assignment, PauseSourceKind, PauseSummary, Schedule, TreatmentSource,
};
use chrono::NaiveDate;
use loco_rs::model::TenantQueryExt;
use std::collections::{HashMap, HashSet};
fn timestamp(value: chrono::NaiveDateTime) -> String {
    value.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}
fn decimal_string(value: String) -> String {
    medications::decimal_string(value)
}
pub(super) struct SourceRef {
    pub(super) id: i64,
    pub(super) person_id: i64,
    pub(super) medication_id: i64,
    pub(super) person_schedule_id: Option<String>,
    pub(super) dosage_id: Option<i64>,
    pub(super) dose_amount: Option<Decimal>,
    pub(super) dose_unit: Option<String>,
    portable_id: String,
}

struct SourceContext {
    people: HashMap<i64, String>,
    medications: HashMap<i64, medication::Model>,
    manageable_people: HashSet<i64>,
    recordable_people: HashSet<i64>,
    eligible_stock: HashMap<i64, Vec<i64>>,
    candidates: Vec<medication::Model>,
    pauses: HashMap<i64, PauseSummary>,
}

pub(crate) async fn dose_form_stock(
    tenant: &AuthContext,
    key: crate::models::care::dose_occurrences::SourceKey,
    original: &medication::Model,
    person_id: i64,
) -> Result<(bool, Vec<medication::Model>), OperationError> {
    use crate::models::care::dose_occurrences::{SourceKey, schedule_as_needed};

    let db = tenant.transaction();
    let (as_needed, source) = match key {
        SourceKey::Schedule(id) => {
            let row = access::schedule_scope(tenant)
                .filter(schedule::Column::Id.eq(id))
                .filter(schedule::Column::MedicationId.eq(original.id))
                .filter(schedule::Column::PersonId.eq(person_id))
                .one(db)
                .await?
                .ok_or(OperationError::NotFound)?;
            (
                schedule_as_needed(&row),
                SourceRef {
                    id: row.id,
                    person_id,
                    medication_id: original.id,
                    person_schedule_id: row.person_schedule_id,
                    dosage_id: row.source_dosage_option_id,
                    dose_amount: row.dose_amount,
                    dose_unit: row.dose_unit,
                    portable_id: row.portable_id,
                },
            )
        }
        SourceKey::Assignment(id) => {
            let row = person_medication::Entity::find_by_id(id)
                .in_tenant(tenant.scope().household_id)
                .filter(person_medication::Column::MedicationId.eq(original.id))
                .filter(person_medication::Column::PersonId.eq(person_id))
                .filter(person_medication::Column::RetiredAt.is_null())
                .one(db)
                .await?
                .ok_or(OperationError::NotFound)?;
            (
                row.administration_kind == AdministrationKind::AsNeeded.database(),
                SourceRef {
                    id: row.id,
                    person_id,
                    medication_id: original.id,
                    person_schedule_id: None,
                    dosage_id: row.source_dosage_option_id,
                    dose_amount: row.dose_amount,
                    dose_unit: row.dose_unit,
                    portable_id: row.portable_id,
                },
            )
        }
    };
    let mut selection = select_stock(
        db,
        tenant,
        &[source],
        &HashMap::from([(original.id, original)]),
        &HashSet::from([person_id]),
    )
    .await?;
    let eligible: HashSet<_> = selection
        .ids
        .remove(&key.id())
        .unwrap_or_default()
        .into_iter()
        .collect();
    selection
        .candidates
        .retain(|row| eligible.contains(&row.id));
    Ok((as_needed, selection.candidates))
}

async fn source_context(
    db: &DatabaseTransaction,
    context: &AuthContext,
    sources: &[SourceRef],
    kind: PauseSourceKind,
    page_subject: Option<&person::Model>,
) -> Result<SourceContext, ApiError> {
    if sources.is_empty() {
        return Ok(SourceContext {
            people: HashMap::new(),
            medications: HashMap::new(),
            manageable_people: HashSet::new(),
            recordable_people: HashSet::new(),
            eligible_stock: HashMap::new(),
            candidates: Vec::new(),
            pauses: HashMap::new(),
        });
    }
    let person_ids: Vec<i64> = sources.iter().map(|source| source.person_id).collect();
    let medication_ids: Vec<i64> = sources.iter().map(|source| source.medication_id).collect();
    let subjects = if let Some(subject) = page_subject {
        if !person_ids.iter().all(|&id| id == subject.id) {
            return Err(OperationError::NotFound);
        }
        vec![subject.clone()]
    } else {
        crate::models::access::person_queries::household_participants(context.scope().household_id)
            .filter(person::Column::Id.is_in(person_ids))
            .all(db)
            .await
            .map_err(database_error)?
    };
    let people = subjects
        .iter()
        .map(|person| (person.id, person.portable_id.clone()))
        .collect();
    let source_medications: HashMap<i64, medication::Model> = medication::Entity::find()
        .in_tenant(context.scope().household_id)
        .filter(medication::Column::Id.is_in(medication_ids))
        .all(db)
        .await
        .map_err(database_error)?
        .into_iter()
        .map(|medication| (medication.id, medication))
        .collect();
    let recordable_people = subjects
        .iter()
        .filter(|subject| {
            authorization::participating_person_access(
                context.membership(),
                subject,
                PersonAccess::Record,
            )
        })
        .map(|subject| subject.id)
        .collect();
    let manageable_people = if let Some(subject) = page_subject {
        access::can_access_loaded_person(context, subject, PersonAccess::Manage)
            .await?
            .then_some(subject.id)
            .into_iter()
            .collect()
    } else {
        access::people_with_access(context, PersonAccess::Manage)
            .await?
            .into_iter()
            .map(|subject| subject.id)
            .collect()
    };
    let selection = select_stock(
        db,
        context,
        sources,
        &source_medications
            .iter()
            .map(|(&id, medication)| (id, medication))
            .collect(),
        &recordable_people,
    )
    .await?;
    let medications = source_medications;
    let source_ids: Vec<i64> = sources.iter().map(|source| source.id).collect();
    let source_column = match kind {
        PauseSourceKind::Schedule => pause_period::Column::ScheduleId,
        PauseSourceKind::PersonMedication => pause_period::Column::PersonMedicationId,
    };
    let pauses = pause_period::Entity::find()
        .in_tenant(context.scope().household_id)
        .filter(source_column.is_in(source_ids))
        .filter(pause_period::Column::EndedAt.is_null())
        .all(db)
        .await
        .map_err(database_error)?;
    let actor_ids: Vec<i64> = pauses
        .iter()
        .flat_map(|pause| {
            [
                pause.recorded_by_membership_id,
                pause.resumed_by_membership_id,
            ]
        })
        .flatten()
        .collect();
    let actor_memberships = if actor_ids.is_empty() {
        Vec::new()
    } else {
        membership::Entity::find()
            .in_tenant(context.scope().household_id)
            .filter(membership::Column::Id.is_in(actor_ids))
            .all(db)
            .await
            .map_err(database_error)?
    };
    let actor_person_ids: Vec<i64> = actor_memberships
        .iter()
        .map(|membership| membership.person_id)
        .collect();
    let actor_people: HashMap<i64, String> = if actor_person_ids.is_empty() {
        HashMap::new()
    } else {
        crate::models::access::person_queries::household_participants(context.scope().household_id)
            .filter(person::Column::Id.is_in(actor_person_ids))
            .all(db)
            .await
            .map_err(database_error)?
            .into_iter()
            .map(|person| (person.id, person.name))
            .collect()
    };
    let actor_names: HashMap<i64, String> = actor_memberships
        .into_iter()
        .filter_map(|membership| {
            actor_people
                .get(&membership.person_id)
                .cloned()
                .map(|name| (membership.id, name))
        })
        .collect();
    let source_portable_ids: HashMap<i64, &str> = sources
        .iter()
        .map(|source| (source.id, source.portable_id.as_str()))
        .collect();
    let pauses = pauses
        .into_iter()
        .filter_map(|pause| {
            let source_id = match kind {
                PauseSourceKind::Schedule => pause.schedule_id?,
                PauseSourceKind::PersonMedication => pause.person_medication_id?,
            };
            let source_portable_id = source_portable_ids.get(&source_id)?;
            Some((
                source_id,
                PauseSummary {
                    id: pause.portable_id.clone(),
                    portable_id: pause.portable_id,
                    source_type: kind,
                    source_id: (*source_portable_id).to_owned(),
                    reason: pause.reason,
                    note: pause.note,
                    legacy_context: pause.legacy_context,
                    recorded_by_membership_id: pause
                        .recorded_by_membership_id
                        .map(|id| id.to_string()),
                    resumed_by_membership_id: pause
                        .resumed_by_membership_id
                        .map(|id| id.to_string()),
                    recorded_by_name: pause
                        .recorded_by_membership_id
                        .and_then(|id| actor_names.get(&id))
                        .cloned(),
                    resumed_by_name: pause
                        .resumed_by_membership_id
                        .and_then(|id| actor_names.get(&id))
                        .cloned(),
                    started_at: pause.started_at.map(timestamp),
                    ended_at: pause.ended_at.map(timestamp),
                    created_at: timestamp(pause.created_at),
                    updated_at: timestamp(pause.updated_at),
                },
            ))
        })
        .collect();
    Ok(SourceContext {
        people,
        medications,
        manageable_people,
        recordable_people,
        eligible_stock: selection.ids,
        candidates: selection.candidates,
        pauses,
    })
}

pub(in crate::models::care) struct PageRecord {
    pub(in crate::models::care) treatment: crate::views::treatments::Treatment,
    pub(in crate::models::care) original: medication::Model,
    pub(in crate::models::care) alternatives: Vec<medication::Model>,
}

pub(in crate::models::care) async fn page_record(
    tenant: &TenantTransaction,
    subject: &person::Model,
    source: &crate::models::care::dose_occurrences::Source,
) -> Result<PageRecord, OperationError> {
    use crate::models::care::dose_occurrences::Source;
    use crate::models::entities::shared_schedule;
    use crate::views::{DataResponse, treatments::Treatment};

    let (kind, reference) = match source {
        Source::Schedule(row) => (PauseSourceKind::Schedule, SourceRef::from(row)),
        Source::Assignment(row) => (PauseSourceKind::PersonMedication, SourceRef::from(row)),
    };
    let medication_id = reference.medication_id;
    let db = tenant.transaction();
    let mut associations = source_context(db, tenant, &[reference], kind, Some(subject)).await?;
    let treatment = match source {
        Source::Schedule(row) => {
            let fallback = crate::models::care::doses::app_zone(tenant.settings());
            let pause_start = if let Some(plan) = row.person_schedule_id.as_ref() {
                shared_schedule::Entity::find_by_id(plan)
                    .one(db)
                    .await?
                    .ok_or(OperationError::Forbidden)?
                    .pause_started_at
            } else {
                None
            };
            let data = schedule_row(row.clone(), &associations, fallback, pause_start);
            Treatment::Schedule(Box::new(DataResponse { data }))
        }
        Source::Assignment(row) => {
            let data = assignment_row(row.clone(), &associations);
            Treatment::Assignment(Box::new(DataResponse { data }))
        }
    };
    let original = associations
        .medications
        .remove(&medication_id)
        .ok_or(OperationError::Forbidden)?;
    let eligible: HashSet<_> = treatment
        .source()
        .eligible_stock_medication_ids
        .iter()
        .copied()
        .collect();
    let alternatives = associations
        .candidates
        .into_iter()
        .filter(|candidate| candidate.id != original.id && eligible.contains(&candidate.id))
        .collect();
    Ok(PageRecord {
        treatment,
        original,
        alternatives,
    })
}

fn dose_cycle(value: Option<i32>) -> Option<DoseCycle> {
    value.and_then(DoseCycle::from_database)
}

pub(in crate::models::care) fn schedule_type(value: i32) -> ScheduleType {
    ScheduleType::from_database(value).unwrap_or(ScheduleType::Daily)
}

pub(crate) async fn serialize_schedules(
    db: &DatabaseTransaction,
    context: &AuthContext,
    records: Vec<schedule::Model>,
) -> Result<Vec<Schedule>, ApiError> {
    let fallback = crate::models::care::doses::app_zone(context.settings());
    let canonical_ids: Vec<_> = records
        .iter()
        .filter(|row| row.execution_ended_at.is_none())
        .filter_map(|row| row.person_schedule_id.clone())
        .collect();
    let pause_starts: HashMap<_, _> = crate::models::entities::shared_schedule::Entity::find()
        .filter(crate::models::entities::shared_schedule::Column::Id.is_in(canonical_ids))
        .all(db)
        .await?
        .into_iter()
        .map(|state| (state.id, state.pause_started_at))
        .collect();
    let sources: Vec<SourceRef> = records.iter().map(SourceRef::from).collect();
    let associations =
        source_context(db, context, &sources, PauseSourceKind::Schedule, None).await?;
    Ok(records
        .into_iter()
        .map(|record| {
            let pause_start = record
                .person_schedule_id
                .as_ref()
                .filter(|_| record.execution_ended_at.is_none())
                .and_then(|id| pause_starts.get(id))
                .copied()
                .flatten();
            schedule_row(record, &associations, fallback, pause_start)
        })
        .collect())
}

pub(in crate::models::care) fn schedule_active(
    record: &schedule::Model,
    reference_date: NaiveDate,
) -> bool {
    let reference_date = record
        .origin_time_zone
        .as_deref()
        .and_then(|zone| zone.parse::<chrono_tz::Tz>().ok())
        .map_or(reference_date, |zone| {
            Utc::now().with_timezone(&zone).date_naive()
        });
    record.active
        && record
            .start_date
            .is_some_and(|start| start <= reference_date)
        && effective_end(record.schedule_type, record.end_date)
            .is_some_and(|end| end >= reference_date)
}

fn schedule_row(
    record: schedule::Model,
    associations: &SourceContext,
    fallback: chrono_tz::Tz,
    pause_start: Option<chrono::NaiveDateTime>,
) -> Schedule {
    let zone = crate::models::care::person_schedules::execution_zone(&record, fallback);
    let active = schedule_active(&record, Utc::now().with_timezone(&zone).date_naive());
    Schedule {
        execution_time_zone: zone.name().to_owned(),
        has_source_dosage_option: record.source_dosage_option_id.is_some(),
        source: TreatmentSource {
            id: record.id,
            source_dosage_option_id: record.source_dosage_option_id,
            portable_id: record.portable_id,
            person_id: record.person_id,
            person_portable_id: associations.people.get(&record.person_id).cloned(),
            medication_id: record.medication_id,
            medication_portable_id: associations
                .medications
                .get(&record.medication_id)
                .map(|medicine| medicine.portable_id.clone()),
            dose_amount: record
                .dose_amount
                .map(|value| decimal_string(value.to_string())),
            dose_unit: record.dose_unit,
            dose_cycle: dose_cycle(record.dose_cycle),
            active,
            paused: !record.active,
            can_manage: associations.manageable_people.contains(&record.person_id),
            can_record: associations.recordable_people.contains(&record.person_id),
            original_product_matches: record.person_schedule_id.is_none()
                || associations.eligible_stock.contains_key(&record.id),
            eligible_stock_medication_ids: associations
                .eligible_stock
                .get(&record.id)
                .cloned()
                .unwrap_or_default(),
            notes: record.notes,
            updated_at: timestamp(record.updated_at),
            max_daily_doses: record.max_daily_doses,
            min_hours_between_doses: record
                .min_hours_between_doses
                .map(|value| decimal_string(value.to_string())),
            current_pause_period: associations.pauses.get(&record.id).cloned(),
        },
        person_schedule_id: record.person_schedule_id,
        clinical_revision: record.clinical_revision,
        origin_time_zone: record.origin_time_zone,
        frequency: record.frequency,
        start_date: record.start_date.map(|date| date.to_string()),
        end_date: record.end_date.map(|date| date.to_string()),
        pause_started_at: pause_start.map(timestamp),
        schedule_type: schedule_type(record.schedule_type),
        schedule_config: record.schedule_config,
    }
}

pub(crate) async fn serialize_assignments(
    db: &DatabaseTransaction,
    context: &AuthContext,
    records: Vec<person_medication::Model>,
) -> Result<Vec<Assignment>, ApiError> {
    let sources: Vec<SourceRef> = records.iter().map(SourceRef::from).collect();
    let associations = source_context(
        db,
        context,
        &sources,
        PauseSourceKind::PersonMedication,
        None,
    )
    .await?;
    Ok(records
        .into_iter()
        .map(|record| assignment_row(record, &associations))
        .collect())
}

fn assignment_row(record: person_medication::Model, associations: &SourceContext) -> Assignment {
    Assignment {
        source: TreatmentSource {
            id: record.id,
            source_dosage_option_id: record.source_dosage_option_id,
            portable_id: record.portable_id,
            person_id: record.person_id,
            person_portable_id: associations.people.get(&record.person_id).cloned(),
            medication_id: record.medication_id,
            medication_portable_id: associations
                .medications
                .get(&record.medication_id)
                .map(|medicine| medicine.portable_id.clone()),
            dose_amount: record
                .dose_amount
                .map(|value| decimal_string(value.to_string())),
            dose_unit: record.dose_unit,
            active: record.active,
            paused: !record.active,
            can_manage: associations.manageable_people.contains(&record.person_id),
            can_record: associations.recordable_people.contains(&record.person_id),
            original_product_matches: true,
            eligible_stock_medication_ids: associations
                .eligible_stock
                .get(&record.id)
                .cloned()
                .unwrap_or_default(),
            dose_cycle: dose_cycle(record.dose_cycle),
            notes: record.notes,
            updated_at: timestamp(record.updated_at),
            max_daily_doses: record.max_daily_doses,
            min_hours_between_doses: record
                .min_hours_between_doses
                .map(|value| decimal_string(value.to_string())),
            current_pause_period: associations.pauses.get(&record.id).cloned(),
        },
        administration_kind: if record.administration_kind == 0 {
            AdministrationKind::Routine
        } else {
            AdministrationKind::AsNeeded
        },
        position: record.position,
    }
}

impl From<&schedule::Model> for SourceRef {
    fn from(record: &schedule::Model) -> Self {
        SourceRef {
            id: record.id,
            person_schedule_id: record.person_schedule_id.clone(),
            person_id: record.person_id,
            medication_id: record.medication_id,
            dosage_id: record.source_dosage_option_id,
            dose_amount: record.dose_amount,
            dose_unit: record.dose_unit.clone(),
            portable_id: record.portable_id.clone(),
        }
    }
}
impl From<&person_medication::Model> for SourceRef {
    fn from(record: &person_medication::Model) -> Self {
        SourceRef {
            id: record.id,
            person_schedule_id: None,
            person_id: record.person_id,
            medication_id: record.medication_id,
            dosage_id: record.source_dosage_option_id,
            dose_amount: record.dose_amount,
            dose_unit: record.dose_unit.clone(),
            portable_id: record.portable_id.clone(),
        }
    }
}

pub struct DashboardStock {
    pub schedules: HashMap<i64, bool>,
    pub assignments: HashMap<i64, bool>,
}

pub async fn dashboard_stock(
    context: &TenantTransaction,
    schedules: &[Schedule],
    assignments: &[Assignment],
    medications: &HashMap<i64, &medication::Model>,
) -> Result<DashboardStock, OperationError> {
    access::recheck(context).await?;
    Ok(DashboardStock {
        schedules: stock_for_sources(
            context,
            schedules
                .iter()
                .map(|card| (&card.source, card.person_schedule_id.as_deref())),
            medications,
        )
        .await?,
        assignments: stock_for_sources(
            context,
            assignments.iter().map(|card| (&card.source, None)),
            medications,
        )
        .await?,
    })
}

async fn stock_for_sources<'a>(
    context: &AuthContext,
    sources: impl IntoIterator<Item = (&'a TreatmentSource, Option<&'a str>)>,
    medications: &HashMap<i64, &medication::Model>,
) -> Result<HashMap<i64, bool>, ApiError> {
    let mut result = HashMap::new();
    let mut visible_sources = Vec::new();
    for (source, plan) in sources {
        if source.can_record {
            result.insert(source.id, !source.eligible_stock_medication_ids.is_empty());
        } else {
            visible_sources.push(visible_dashboard_source(source, plan));
        }
    }
    let visible_people = visible_sources
        .iter()
        .map(|source| source.person_id)
        .collect();
    let stock = source_stock(
        context.transaction(),
        context,
        &visible_sources,
        medications,
        &visible_people,
    )
    .await?;
    for source in visible_sources {
        result.insert(
            source.id,
            stock.get(&source.id).is_some_and(|ids| !ids.is_empty()),
        );
    }
    Ok(result)
}

fn visible_dashboard_source(source: &TreatmentSource, plan: Option<&str>) -> SourceRef {
    SourceRef {
        id: source.id,
        person_schedule_id: plan.map(str::to_owned),
        person_id: source.person_id,
        medication_id: source.medication_id,
        dosage_id: source.source_dosage_option_id,
        dose_amount: source
            .dose_amount
            .as_deref()
            .and_then(|amount| amount.parse().ok()),
        dose_unit: source.dose_unit.clone(),
        portable_id: String::new(),
    }
}

pub(crate) async fn dashboard_source_stock(
    tenant: &TenantTransaction,
    schedules: &[schedule::Model],
    assignments: &[person_medication::Model],
    medicines: &HashMap<i64, &medication::Model>,
) -> Result<HashMap<crate::models::care::dose_occurrences::SourceKey, Vec<i64>>, OperationError> {
    use crate::models::care::dose_occurrences::SourceKey;
    access::recheck(tenant).await?;
    let mut stock = HashMap::new();
    for (sources, kind) in [
        (
            schedules.iter().map(SourceRef::from).collect::<Vec<_>>(),
            SourceKey::Schedule as fn(i64) -> SourceKey,
        ),
        (
            assignments.iter().map(SourceRef::from).collect::<Vec<_>>(),
            SourceKey::Assignment,
        ),
    ] {
        let visible = sources.iter().map(|source| source.person_id).collect();
        let eligible =
            source_stock(tenant.transaction(), tenant, &sources, medicines, &visible).await?;
        stock.extend(eligible.into_iter().map(|(id, ids)| (kind(id), ids)));
    }
    Ok(stock)
}

#[cfg(test)]
mod projection_tests {
    use super::*;

    #[test]
    fn treatment_projection_keeps_the_documented_type_and_cycle_values()
    -> Result<(), serde_json::Error> {
        let as_needed: ScheduleType = schedule_type(4);
        let invalid_type: ScheduleType = schedule_type(-1);
        let weekly: Option<DoseCycle> = dose_cycle(Some(1));
        let invalid_cycle: Option<DoseCycle> = dose_cycle(Some(-1));
        assert_eq!(serde_json::to_value(as_needed)?, "prn");
        assert_eq!(serde_json::to_value(invalid_type)?, "daily");
        assert_eq!(serde_json::to_value(weekly)?, "weekly");
        assert_eq!(serde_json::to_value(invalid_cycle)?, Value::Null);
        Ok(())
    }
}
