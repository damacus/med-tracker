use super::{NAMES, Times, history, profile, validation};
use crate::models::{entities::schedule, errors::OperationError};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use sea_orm::{ActiveModelTrait, ColumnTrait, DatabaseTransaction, EntityTrait, QueryFilter, Set};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

pub(super) mod restored {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "restored_schedule_slot_changes")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub schedule_id: i64,
        pub household_id: i64,
        pub changes: Json,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

pub(in crate::models::care) fn v1_schedule_projection(
    config: &Value,
    maximum: &Value,
) -> Option<(Value, Value)> {
    let mut fixed = config.as_object()?.clone();
    fixed.remove("dose_slots")?;
    let maximum = if maximum.is_null() {
        json!(super::count(config))
    } else {
        maximum.clone()
    };
    Some((Value::Object(fixed), maximum))
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Snapshot {
    effective_on: NaiveDate,
    changed_at: DateTime<Utc>,
    previous_times: Vec<String>,
    next_times: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    previous_slots: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next_slots: Option<Vec<String>>,
}

fn clock(raw: &str) -> Option<NaiveTime> {
    let time = NaiveTime::parse_from_str(raw, "%H:%M").ok()?;
    (time.format("%H:%M").to_string() == raw).then_some(time)
}

fn valid_slot_names(names: Option<&[String]>, time_count: usize) -> bool {
    names.is_none_or(|names| {
        (1..=NAMES.len()).contains(&names.len())
            && names.len() == time_count
            && names.iter().enumerate().all(|(index, name)| {
                NAMES.contains(&name.as_str()) && !names[..index].contains(name)
            })
    })
}

pub(crate) fn check_snapshots(
    raw: &Value,
    config: &Value,
) -> Result<Vec<Snapshot>, OperationError> {
    let invalid = || validation("slot_timing_history", "Invalid dose slot timing history");
    let rows: Vec<Snapshot> = serde_json::from_value(raw.clone()).map_err(|_| invalid())?;
    if rows.is_empty() || rows.len() > 10_000 {
        return Err(invalid());
    }
    let now = Utc::now();
    if rows.iter().any(|row| {
        row.changed_at > now
            || !valid_slot_names(row.previous_slots.as_deref(), row.previous_times.len())
            || !valid_slot_names(row.next_slots.as_deref(), row.next_times.len())
            || (row.effective_on - row.changed_at.date_naive())
                .num_days()
                .abs()
                > 1
            || row
                .previous_times
                .iter()
                .chain(&row.next_times)
                .any(|s| clock(s).is_none())
    }) || rows.windows(2).any(|pair| {
        pair[0].changed_at >= pair[1].changed_at
            || pair[0].next_times != pair[1].previous_times
            || matches!((&pair[0].next_slots, &pair[1].previous_slots),
                (Some(previous), Some(next)) if previous != next)
    }) || rows.last().is_some_and(|last| {
        json!(last.next_times) != config.get("times").cloned().unwrap_or_else(|| json!([]))
            || last
                .next_slots
                .as_ref()
                .is_some_and(|names| config.get("dose_slots") != Some(&json!(names)))
    }) {
        return Err(invalid());
    }
    Ok(rows)
}

impl Snapshot {
    pub(super) fn from_change(row: &history::Model) -> Result<Self, OperationError> {
        let names = |value: &Option<Value>| {
            value
                .clone()
                .map(serde_json::from_value)
                .transpose()
                .map_err(|_| OperationError::Unavailable)
        };
        Ok(Self {
            effective_on: row.effective_on,
            changed_at: row.changed_at.and_utc(),
            previous_times: serde_json::from_value(row.previous_times.clone())
                .map_err(|_| OperationError::Unavailable)?,
            next_times: serde_json::from_value(row.next_times.clone())
                .map_err(|_| OperationError::Unavailable)?,
            previous_slots: names(&row.previous_slots)?,
            next_slots: names(&row.next_slots)?,
        })
    }
    pub(super) fn local_change(self) -> history::Model {
        history::Model {
            plan_id: String::new(),
            clinical_revision: 0,
            effective_on: self.effective_on,
            changed_at: self.changed_at.naive_utc(),
            previous_times: json!(self.previous_times),
            next_times: json!(self.next_times),
            previous_slots: self.previous_slots.map(|slots| json!(slots)),
            next_slots: self.next_slots.map(|slots| json!(slots)),
        }
    }
}

pub(crate) async fn has_local_history(
    db: &DatabaseTransaction,
    source: i64,
) -> Result<bool, OperationError> {
    Ok(restored::Entity::find_by_id(source)
        .one(db)
        .await?
        .is_some())
}

pub(crate) async fn restore_history(
    db: &DatabaseTransaction,
    household: i64,
    id: i64,
    existing: bool,
    raw: &Value,
) -> Result<(), OperationError> {
    let row = schedule::Entity::find_by_id(id)
        .filter(schedule::Column::HouseholdId.eq(household))
        .one(db)
        .await?
        .ok_or(OperationError::NotFound)?;
    let incoming = check_snapshots(raw, &row.schedule_config)?;
    let current = history::History::load(db, &[&row]).await?.snapshots(&row)?;
    if incoming == current {
        return Ok(());
    }
    if existing {
        return Err(validation(
            "slot_timing_history",
            "Imported dose slot history conflicts with the existing schedule",
        ));
    }
    restored::Entity::insert(restored::ActiveModel {
        household_id: Set(household),
        schedule_id: Set(id),
        changes: Set(json!(incoming)),
    })
    .exec_without_returning(db)
    .await?;
    Ok(())
}

pub(crate) async fn profiles(
    db: &DatabaseTransaction,
    ids: &[i64],
) -> Result<HashMap<i64, Value>, OperationError> {
    let rows = profile::Entity::find()
        .filter(profile::Column::PersonId.is_in(ids.iter().copied()))
        .all(db)
        .await?;
    Ok(rows
        .into_iter()
        .filter(|row| {
            row.revision > 0
                || [row.breakfast, row.lunch, row.tea_time, row.bedtime]
                    .into_iter()
                    .any(|time| time.is_some())
        })
        .map(|row| {
            let id = row.person_id;
            let (times, _) = super::from_profile(row);
            let fields: serde_json::Map<_, _> = times
                .choices()
                .into_iter()
                .map(|c| (c.name.to_owned(), json!(c.time)))
                .collect();
            (id, Value::Object(fields))
        })
        .collect())
}

pub(crate) fn profile_times(raw: &Value) -> Result<Times, OperationError> {
    let invalid = || {
        validation(
            "dose_slot_times",
            "Expected four dose slot times as HH:MM or null",
        )
    };
    let fields = raw
        .as_object()
        .filter(|m| m.len() == NAMES.len())
        .ok_or_else(invalid)?;
    let mut times = Times::default();
    for (i, name) in NAMES.iter().enumerate() {
        let time = fields.get(*name).ok_or_else(invalid)?;
        if !time.is_null() {
            times.0[i] = Some(time.as_str().and_then(clock).ok_or_else(invalid)?);
        }
    }
    Ok(times)
}

pub(crate) async fn restore_profile(
    db: &DatabaseTransaction,
    person: i64,
    raw: &Value,
) -> Result<(), OperationError> {
    let incoming = profile_times(raw)?;
    if !crate::models::care::person_schedules::sharing::clinical_authority(
        db,
        crate::models::ids::PersonId::from_database(person),
    )
    .await?
    {
        return Err(OperationError::Forbidden);
    }
    let (before, revision) = super::locked(db, person).await?;
    if before == incoming {
        return Ok(());
    }
    if revision > 0
        || before
            .0
            .iter()
            .zip(incoming.0)
            .any(|(old, new)| old.is_some() && *old != new)
    {
        return Err(validation(
            "dose_slot_times",
            "Imported dose slot times conflict with the person's current settings",
        ));
    }
    let [breakfast, lunch, tea_time, bedtime] = incoming.0;
    profile::ActiveModel {
        person_id: Set(person),
        revision: Set(revision + 1),
        breakfast: Set(breakfast),
        lunch: Set(lunch),
        tea_time: Set(tea_time),
        bedtime: Set(bedtime),
    }
    .update(db)
    .await?;
    Ok(())
}
