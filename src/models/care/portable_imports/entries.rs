use super::{ImportPlan, TenantTransaction, import_invalid};
use crate::models::{
    entities::{health_event, health_event_entry as entry},
    errors::OperationError,
};
use chrono::{DateTime, FixedOffset, NaiveDate, NaiveTime, Timelike, Utc};
use loco_rs::model::TenantQueryExt;
use sea_orm::{ColumnTrait, Condition, EntityTrait, QueryFilter, Set, sea_query::Expr};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    portable_id: String,
    occurred_on: NaiveDate,
    occurred_time: Option<NaiveTime>,
    time_zone: Option<String>,
    body: String,
    created_at: DateTime<FixedOffset>,
}

impl Entry {
    fn valid(&self, now: DateTime<Utc>) -> bool {
        let valid_time = match (&self.occurred_time, &self.time_zone) {
            (None, None) => self
                .created_at
                .to_utc()
                .checked_add_signed(chrono::Duration::hours(14))
                .is_some_and(|latest_local| self.occurred_on <= latest_local.date_naive()),
            (Some(time), Some(zone)) => {
                time.nanosecond() == 0
                    && zone.parse::<chrono_tz::Tz>().is_ok_and(|zone| {
                        self.occurred_on
                            .and_time(*time)
                            .and_local_timezone(zone)
                            .single()
                            .is_some_and(|instant| instant <= self.created_at)
                    })
            }
            _ => false,
        };
        valid_time
            && self.created_at <= now
            && uuid::Uuid::parse_str(&self.portable_id)
                .is_ok_and(|id| id.to_string() == self.portable_id)
            && !self.body.trim().is_empty()
            && !self.body.contains('\0')
            && self.body.chars().count() <= 10_000
            && self
                .created_at
                .timestamp_subsec_nanos()
                .is_multiple_of(1_000)
    }

    fn matches(&self, current: &entry::Model) -> bool {
        let current_body = if current.body.is_empty() {
            current.title.as_deref()
        } else {
            Some(current.body.as_str())
        };
        self.occurred_on == current.occurred_on
            && self.occurred_time == current.occurred_time
            && self.time_zone == current.time_zone
            && current.entry_kind == 0
            && current_body == Some(self.body.as_str())
            && self.created_at == current.created_at
    }
}

pub(crate) fn parse(value: &Value) -> Result<Vec<Entry>, ()> {
    let entries = Vec::<Entry>::deserialize(value).map_err(|_| ())?;
    let now = Utc::now();
    let mut seen = HashSet::new();
    if entries
        .iter()
        .any(|item| !item.valid(now) || !seen.insert(&item.portable_id))
    {
        return Err(());
    }
    Ok(entries)
}

pub(super) async fn conflicts(
    tenant: &TenantTransaction,
    plan: &ImportPlan,
    index: &super::ExistingIndex,
) -> Result<Vec<String>, OperationError> {
    let events = plan.rows("health_events");
    if events.is_empty() {
        return Ok(Vec::new());
    }
    let household_id = tenant.scope().household_id;
    let parents = health_event::Entity::find()
        .in_tenant(household_id)
        .filter(
            health_event::Column::PortableId
                .is_in(events.iter().filter_map(|r| r["portable_id"].as_str())),
        )
        .all(tenant.transaction())
        .await?
        .into_iter()
        .map(|event| (event.portable_id.clone(), event))
        .collect::<HashMap<_, _>>();
    let entries = entry::Entity::find()
        .filter(entry::Column::HouseholdId.eq(household_id))
        .filter(
            Condition::any()
                .add(entry::Column::HealthEventId.is_in(parents.values().map(|p| p.id)))
                .add(
                    entry::Column::PortableId.is_in(
                        plan.entries
                            .values()
                            .flatten()
                            .map(|item| item.portable_id.as_str()),
                    ),
                ),
        )
        .all(tenant.transaction())
        .await?;
    let mut by_parent = HashMap::<i64, Vec<NaiveDate>>::new();
    let mut by_id = HashMap::new();
    for existing in &entries {
        by_parent
            .entry(existing.health_event_id)
            .or_default()
            .push(existing.occurred_on);
        by_id.insert(existing.portable_id.as_str(), existing);
    }
    let mut errors = Vec::new();
    let mut seen = HashSet::new();
    for (i, row) in events.iter().enumerate() {
        let Some(id) = row["portable_id"].as_str() else {
            continue;
        };
        let parent = parents.get(id);
        let Some(start) = row["started_on"]
            .as_str()
            .and_then(|s| s.parse::<NaiveDate>().ok())
        else {
            continue;
        };
        let end = match row.get("ended_on") {
            None => parent.and_then(|p| p.ended_on),
            Some(value) => value.as_str().and_then(|s| s.parse::<NaiveDate>().ok()),
        };
        let outside = |day: NaiveDate| day < start || end.is_some_and(|date| day > date);
        if let Some(parent) = parent
            && let Some(days) = by_parent.get(&parent.id)
            && (days.iter().copied().any(outside)
                || row["person_portable_id"].as_str() != index.owner("health_events", id))
        {
            errors.push(format!(
                "health_events[{i}] conflicts with retained journal entries"
            ));
        }
        for item in plan.entries.get(id).into_iter().flatten() {
            if outside(item.occurred_on)
                || !seen.insert(&item.portable_id)
                || by_id
                    .get(item.portable_id.as_str())
                    .is_some_and(|existing| {
                        parent.is_none_or(|p| p.id != existing.health_event_id)
                            || !item.matches(existing)
                    })
            {
                errors.push(format!(
                    "health_events[{i}].entries conflicts with episode history"
                ));
                break;
            }
        }
    }
    Ok(errors)
}

pub(super) async fn restore(
    tenant: &TenantTransaction,
    event_id: i64,
    person_id: i64,
    entries: &[Entry],
    provenance: &super::CredentialProvenance,
) -> Result<bool, OperationError> {
    if entries.is_empty() {
        return Ok(false);
    }
    let household_id = tenant.scope().household_id;
    let db = tenant.transaction();
    let existing = entry::Entity::find()
        .filter(entry::Column::HouseholdId.eq(household_id))
        .filter(entry::Column::HealthEventId.eq(event_id))
        .all(db)
        .await?
        .into_iter()
        .map(|row| (row.portable_id.clone(), row))
        .collect::<HashMap<_, _>>();
    let mut additions = Vec::new();
    for item in entries {
        if let Some(previous) = existing.get(&item.portable_id) {
            if !item.matches(previous) {
                return Err(import_invalid(
                    "Episode update conflicts with current history",
                ));
            }
            continue;
        }
        additions.push(entry::ActiveModel {
            portable_id: Set(item.portable_id.clone()),
            household_id: Set(household_id),
            person_id: Set(person_id),
            health_event_id: Set(event_id),
            occurred_on: Set(item.occurred_on),
            occurred_time: Set(item.occurred_time),
            time_zone: Set(item.time_zone.clone()),
            entry_kind: Set(0),
            body: Set(item.body.clone()),
            created_at: Set(item.created_at),
            updated_at: Set(item.created_at.naive_utc()),
            recorded_by_membership_id: Set(None),
            ..Default::default()
        });
    }
    if !additions.is_empty() {
        for chunk in additions.chunks(1_000) {
            let inserted = entry::Entity::insert_many(chunk.iter().cloned())
                .exec_with_returning(db)
                .await?;
            for item in inserted {
                super::administration::persistence::record_version_as(
                    tenant,
                    "HealthEventEntry",
                    item.id,
                    "create",
                    None,
                    serde_json::json!({"health_event_id": event_id, "portable_id": item.portable_id}),
                    Some(provenance),
                ).await?;
            }
        }
        health_event::Entity::update_many()
            .col_expr(
                health_event::Column::UpdatedAt,
                Expr::value(Utc::now().naive_utc()),
            )
            .filter(health_event::Column::HouseholdId.eq(household_id))
            .filter(health_event::Column::PersonId.eq(person_id))
            .filter(health_event::Column::Id.eq(event_id))
            .exec(db)
            .await?;
    }
    Ok(!additions.is_empty())
}
