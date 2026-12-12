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
use std::collections::HashMap;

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
        let index = usize::try_from(position.checked_sub(1)?).ok()?;
        self.changes(source)
            .rev()
            .find(|row| {
                row.effective_on == day
                    && row.previous_times.get(index) != row.next_times.get(index)
            })
            .map(|row| row.changed_at)
    }
}
