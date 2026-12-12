use super::links::{SourceKind, source_link};
use super::*;
use crate::models::care::{dose_slots::portable::v1_schedule_projection, sync::PortableFormat};
use crate::models::entities::{pause_period, schedule};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

pub(super) enum RestoreConflict {
    Clinical { source: String, field: &'static str },
    Pause { source: String },
}

impl std::fmt::Display for RestoreConflict {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Clinical { source, field } => write!(
                formatter,
                "schedules[{source}] {field} conflicts with a person-owned plan; use its treatment edit instead of historical restore"
            ),
            Self::Pause { source } => write!(
                formatter,
                "schedules[{source}] pause state conflicts with the retained person-owned execution; restore cannot change its current pause"
            ),
        }
    }
}

fn same_field<T: serde::de::DeserializeOwned + PartialEq>(
    fields: &Map<String, Value>,
    name: &'static str,
    current: &T,
) -> bool {
    fields.get(name).is_none_or(|value| {
        serde_json::from_value::<T>(value.clone()).is_ok_and(|incoming| incoming == *current)
    })
}

pub(super) fn preserve_v1_slot_binding(
    format: PortableFormat,
    fields: &mut Map<String, Value>,
    config: &Value,
    maximum: &Value,
) {
    if matches!(format, PortableFormat::V1)
        && let Some((fixed, effective_maximum)) = v1_schedule_projection(config, maximum)
        && fields.get("schedule_config") == Some(&fixed)
        && fields.get("max_daily_doses") == Some(&effective_maximum)
    {
        fields.insert("schedule_config".into(), config.clone());
        fields.insert("max_daily_doses".into(), maximum.clone());
    }
}

fn clinical_mismatch(fields: &Map<String, Value>, row: &schedule::Model) -> Option<&'static str> {
    macro_rules! matches {
        ($name:literal,$current:expr) => {
            if !same_field(fields, $name, &$current) {
                return Some($name);
            }
        };
    }
    matches!("person_id", row.person_id);
    matches!("medication_id", row.medication_id);
    matches!("source_dosage_option_id", row.source_dosage_option_id);
    matches!("active", row.active);
    matches!("dose_amount", row.dose_amount);
    matches!("dose_unit", row.dose_unit);
    matches!("dose_cycle", row.dose_cycle);
    matches!("frequency", row.frequency);
    matches!("start_date", row.start_date);
    matches!("end_date", row.end_date);
    matches!("notes", row.notes);
    matches!("max_daily_doses", row.max_daily_doses);
    matches!(
        "min_hours_between_doses",
        row.min_hours_between_doses.map(Decimal::from)
    );
    matches!("schedule_type", row.schedule_type);
    matches!("schedule_config", row.schedule_config);
    matches!("origin_time_zone", row.origin_time_zone);
    matches!("retired_at", row.retired_at.map(|time| time.and_utc()));
    None
}

pub(super) async fn conflicts(
    db: &DatabaseTransaction,
    tenant: &TenantTransaction,
    plan: &ImportPlan,
    index: &ExistingIndex,
) -> Result<Vec<RestoreConflict>, OperationError> {
    let mut ids: HashSet<String> = plan
        .rows("schedules")
        .iter()
        .filter_map(|row| row["portable_id"].as_str().map(str::to_owned))
        .collect();
    ids.extend(
        plan.rows("medication_pause_periods")
            .iter()
            .filter_map(|row| {
                let (source, portable_id) = source_link(row)?;
                (source == SourceKind::Schedule).then(|| portable_id.to_owned())
            }),
    );
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let sources = schedule::Entity::find()
        .filter(schedule::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(schedule::Column::PortableId.is_in(ids))
        .filter(schedule::Column::PersonScheduleId.is_not_null())
        .all(db)
        .await?;
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    let periods = pause_period::Entity::find()
        .filter(pause_period::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(pause_period::Column::ScheduleId.is_in(sources.iter().map(|row| row.id)))
        .filter(pause_period::Column::EndedAt.is_null())
        .all(db)
        .await?;
    let mut current_by_source: HashMap<i64, HashSet<String>> = HashMap::new();
    for period in periods {
        if let Some(source_id) = period.schedule_id {
            current_by_source
                .entry(source_id)
                .or_default()
                .insert(period.portable_id);
        }
    }
    let mut incoming_by_source: HashMap<&str, Vec<&Value>> = HashMap::new();
    for row in plan.rows("medication_pause_periods") {
        if let Some((SourceKind::Schedule, source_id)) = source_link(row) {
            incoming_by_source.entry(source_id).or_default().push(row);
        }
    }
    let mut conflicts = Vec::new();
    for source in sources {
        if let Some(incoming) = plan.row("schedules", &source.portable_id)
            && let Ok(mut fields) = mapped_row("schedules", incoming, index, tenant)
        {
            preserve_v1_slot_binding(
                plan.format,
                &mut fields,
                &source.schedule_config,
                &json!(source.max_daily_doses),
            );
            if let Some(field) = clinical_mismatch(&fields, &source) {
                conflicts.push(RestoreConflict::Clinical {
                    source: source.portable_id.clone(),
                    field,
                });
            }
        }
        let current = current_by_source.remove(&source.id).unwrap_or_default();
        let mut projected = current.clone();
        if let Some(incoming_periods) = incoming_by_source.get(source.portable_id.as_str()) {
            for incoming in incoming_periods {
                let Some(id) = incoming["portable_id"].as_str() else {
                    continue;
                };
                if incoming["ended_at"].is_null() {
                    projected.insert(id.into());
                } else {
                    projected.remove(id);
                }
            }
        }
        if current != projected {
            conflicts.push(RestoreConflict::Pause {
                source: source.portable_id,
            });
        }
    }
    Ok(conflicts)
}
