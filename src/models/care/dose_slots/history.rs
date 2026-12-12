use crate::models::{
    care::dose_occurrences::{PROJECTION_FETCH_LIMIT, dashboard_capacity},
    entities::schedule,
    errors::OperationError,
};
use sea_orm::{
    DatabaseTransaction, QueryOrder, QuerySelect, QueryTrait, Set,
    entity::prelude::*,
    sea_query::{Expr, Func},
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "schedule_slot_changes")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub plan_id: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub clinical_revision: i64,
    pub effective_on: Date,
    pub changed_at: DateTime,
    pub previous_times: Json,
    pub next_times: Json,
    pub previous_slots: Option<Json>,
    pub next_slots: Option<Json>,
}
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}
impl ActiveModelBehavior for ActiveModel {}

pub(crate) async fn record(
    db: &DatabaseTransaction,
    id: &str,
    revision: i64,
    zone: &str,
    changed_at: DateTime,
    before: &Value,
    after: &Value,
) -> Result<(), OperationError> {
    if before["times"] == after["times"] && before["dose_slots"] == after["dose_slots"] {
        return Ok(());
    }
    if before["dose_slots"].is_null()
        && after["dose_slots"].is_null()
        && Entity::find()
            .filter(Column::PlanId.eq(id))
            .one(db)
            .await?
            .is_none()
    {
        return Ok(());
    }
    insert(db, id, revision, zone, changed_at, before, after).await
}

pub(crate) async fn insert(
    db: &DatabaseTransaction,
    id: &str,
    revision: i64,
    zone: &str,
    changed_at: DateTime,
    before: &Value,
    after: &Value,
) -> Result<(), OperationError> {
    let zone: chrono_tz::Tz = zone.parse().map_err(|_| OperationError::Unavailable)?;
    let times = |config: &Value| config.get("times").cloned().unwrap_or_else(|| json!([]));
    Entity::insert(ActiveModel {
        plan_id: Set(id.to_owned()),
        clinical_revision: Set(revision),
        effective_on: Set(changed_at.and_utc().with_timezone(&zone).date_naive()),
        changed_at: Set(changed_at),
        previous_times: Set(times(before)),
        next_times: Set(times(after)),
        previous_slots: Set(before.get("dose_slots").cloned()),
        next_slots: Set(after.get("dose_slots").cloned()),
    })
    .exec_without_returning(db)
    .await?;
    Ok(())
}

#[derive(Default)]
pub(crate) struct History {
    plans: HashMap<String, Vec<Model>>,
    executions: HashMap<i64, Vec<Model>>,
}

impl History {
    pub(crate) async fn load(
        db: &DatabaseTransaction,
        sources: &[&schedule::Model],
    ) -> Result<Self, OperationError> {
        use sea_orm::sea_query::ExprTrait;

        if sources.is_empty() {
            return Ok(Self::default());
        }
        let plans = sources.iter().filter_map(|s| s.person_schedule_id.clone());
        let rows = Entity::find()
            .filter(Column::PlanId.is_in(plans))
            .order_by_asc(Column::ClinicalRevision)
            .limit(PROJECTION_FETCH_LIMIT)
            .all(db)
            .await?;
        dashboard_capacity(rows.len())?;
        let overflow =
            usize::try_from(PROJECTION_FETCH_LIMIT).map_err(|_| OperationError::Unavailable)?;
        let remaining =
            i64::try_from(overflow - 1 - rows.len()).map_err(|_| OperationError::Unavailable)?;
        let mut history = Self::from_rows(rows);
        use super::portable::restored;
        let scoped = restored::Entity::find()
            .filter(restored::Column::ScheduleId.is_in(sources.iter().map(|s| s.id)));
        let over_budget = scoped
            .clone()
            .select_only()
            .expr(Expr::val(1))
            .having(
                Expr::expr(Func::sum(
                    Func::cust("jsonb_array_length").arg(Expr::col(restored::Column::Changes)),
                ))
                .gt(remaining),
            )
            .into_query();
        let saved = scoped
            .select_only()
            .column(restored::Column::ScheduleId)
            .expr(
                Expr::case(Expr::exists(over_budget), Expr::val(Option::<Value>::None))
                    .finally(Expr::col(restored::Column::Changes)),
            )
            .into_tuple::<(i64, Option<Value>)>()
            .all(db)
            .await?;
        if saved.iter().any(|(_, changes)| changes.is_none()) {
            dashboard_capacity(overflow)?;
        }
        for (id, changes) in saved {
            let changes: Vec<super::portable::Snapshot> =
                serde_json::from_value(changes.ok_or(OperationError::Unavailable)?)
                    .map_err(|_| OperationError::Unavailable)?;
            history.executions.insert(
                id,
                changes
                    .into_iter()
                    .map(super::portable::Snapshot::local_change)
                    .collect(),
            );
        }
        Ok(history)
    }

    pub(crate) fn from_rows(rows: Vec<Model>) -> Self {
        let mut history = Self::default();
        for row in rows {
            history
                .plans
                .entry(row.plan_id.clone())
                .or_default()
                .push(row);
        }
        history
    }

    fn changes<'a>(
        &'a self,
        source: &'a schedule::Model,
    ) -> impl DoubleEndedIterator<Item = &'a Model> + Clone {
        self.executions.get(&source.id).into_iter().flatten().chain(
            source
                .person_schedule_id
                .as_ref()
                .and_then(|id| self.plans.get(id))
                .into_iter()
                .flatten()
                .filter(|row| {
                    source
                        .execution_ended_at
                        .is_none_or(|end| row.changed_at <= end)
                        && (source.canonical_origin || row.changed_at >= source.created_at)
                }),
        )
    }

    pub(crate) fn snapshots(
        &self,
        source: &schedule::Model,
    ) -> Result<Vec<super::portable::Snapshot>, OperationError> {
        self.changes(source)
            .map(super::portable::Snapshot::from_change)
            .collect()
    }

    pub(crate) fn times<'a>(
        &'a self,
        source: &'a schedule::Model,
        day: Date,
        recorded: Option<DateTime>,
    ) -> Option<&'a Value> {
        let mut changes = self.changes(source);
        if let Some(next) = changes.clone().find(|row| {
            row.effective_on > day
                || (row.effective_on == day && recorded.is_some_and(|at| row.changed_at > at))
        }) {
            return Some(&next.previous_times);
        }
        changes
            .next_back()
            .filter(|row| {
                source
                    .clinical_revision
                    .is_some_and(|v| v < row.clinical_revision)
            })
            .map(|row| &row.next_times)
    }

    pub(crate) fn changed_at(
        &self,
        source: &schedule::Model,
        day: Date,
        position: i32,
    ) -> Option<DateTime> {
        let position = usize::try_from(position).ok()?;
        let index_of = |positions: &[usize]| {
            positions
                .iter()
                .position(|&candidate| candidate == position)
        };
        self.day_changes(source, day)
            .filter(|(row, before, after)| {
                index_of(before).and_then(|index| row.previous_times.get(index))
                    != index_of(after).and_then(|index| row.next_times.get(index))
            })
            .map(|(row, _, _)| row.changed_at)
            .last()
    }

    pub(crate) fn positions(
        &self,
        source: &schedule::Model,
        day: Date,
        recorded: Option<DateTime>,
    ) -> Option<Vec<usize>> {
        let mut positions = None;
        for (row, before, after) in self.day_changes(source, day) {
            if recorded.is_some_and(|at| row.changed_at > at) {
                return Some(before);
            }
            positions = Some(after);
        }
        positions
    }

    fn day_changes<'a>(
        &'a self,
        source: &'a schedule::Model,
        day: Date,
    ) -> impl Iterator<Item = (&'a Model, Vec<usize>, Vec<usize>)> + 'a {
        self.changes(source)
            .filter(move |row| row.effective_on == day)
            .scan(
                (Vec::new(), HashMap::new(), 1),
                |(positions, named_positions, next_position), row| {
                    let previous_times = row.previous_times.as_array()?;
                    let current_times = row.next_times.as_array()?;
                    if positions.len() != previous_times.len() {
                        *positions = (0..previous_times.len())
                            .map(|_| {
                                let id = *next_position;
                                *next_position += 1;
                                id
                            })
                            .collect();
                    }
                    let before = positions.clone();
                    let previous_names = row.previous_slots.as_ref().and_then(Value::as_array);
                    let current_names = row.next_slots.as_ref().and_then(Value::as_array);
                    if let Some(names) = previous_names {
                        for (name, &id) in names.iter().zip(&before) {
                            if let Some(name) = name.as_str() {
                                named_positions.insert(name, id);
                            }
                        }
                    }
                    let mut used = HashSet::new();
                    *positions = current_times
                        .iter()
                        .enumerate()
                        .map(|(index, time)| {
                            let name = current_names
                                .and_then(|names| names.get(index))
                                .and_then(Value::as_str);
                            let prior_index = match (previous_names, current_names) {
                                (Some(_), Some(_)) => None,
                                (None, None) if previous_times.len() == current_times.len() => {
                                    Some(index)
                                }
                                _ => previous_times
                                    .iter()
                                    .enumerate()
                                    .position(|(index, previous)| {
                                        let position = before[index];
                                        previous == time
                                            && !used.contains(&position)
                                            && (name.is_none()
                                                || !named_positions
                                                    .values()
                                                    .any(|&id| id == position))
                                    })
                                    .or_else(|| {
                                        let previous = previous_times.get(index)?;
                                        (previous_names.is_none()
                                            && current_names.is_none()
                                            && !current_times.contains(previous)
                                            && !used.contains(&before[index]))
                                        .then_some(index)
                                    }),
                            };
                            let id = name
                                .and_then(|name| named_positions.get(name).copied())
                                .or_else(|| {
                                    prior_index.and_then(|index| before.get(index).copied())
                                })
                                .filter(|id| used.insert(*id))
                                .unwrap_or_else(|| {
                                    let id = *next_position;
                                    *next_position += 1;
                                    used.insert(id);
                                    id
                                });
                            if let Some(name) = name {
                                named_positions.insert(name, id);
                            }
                            id
                        })
                        .collect();
                    Some((row, before, positions.clone()))
                },
            )
    }
}
