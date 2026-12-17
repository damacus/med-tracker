use super::personal_history::{AccessOutcome, ReadScope, record_scoped_access};
use crate::models::{errors::OperationError, identity::resource::HistoryActor, ids::PersonId};
use chrono::NaiveDateTime;
use sea_orm::{
    ActiveEnum, ColumnTrait, Condition, ConnectionTrait, DatabaseTransaction, EntityTrait,
    QueryFilter, QueryOrder, QuerySelect,
    sea_query::{Expr, Func, Query},
};

pub(crate) mod record {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "personal_care_records")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: i64,
        pub person_id: i64,
        #[sea_orm(primary_key, auto_increment = false)]
        pub kind: Kind,
        pub occurred_at: DateTime,
        pub scheduled_at: Option<DateTime>,
        pub window_starts_on: Option<Date>,
        pub window_ends_on: Option<Date>,
        pub title: Option<String>,
        pub dose_amount: Option<Decimal>,
        pub dose_unit: Option<String>,
        pub notes: Option<String>,
        pub detail: Option<String>,
        pub reason: Option<String>,
        pub recorded_by: Option<String>,
        pub ended_on: Option<Date>,
        pub recorder_membership_id: Option<i64>,
        pub started_time: Option<Time>,
        pub ended_time: Option<Time>,
        pub entry_kind: Option<String>,
        pub clinician_name: Option<String>,
        pub practice_name: Option<String>,
        pub measurement_summary: Option<String>,
        pub health_event_id: Option<i64>,
        pub condition_titles: Option<String>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize)]
    #[sea_orm(rs_type = "i32", db_type = "Integer")]
    #[serde(rename_all = "snake_case")]
    pub enum Kind {
        #[sea_orm(num_value = 0)]
        Administration,
        #[sea_orm(num_value = 1)]
        DoseOutcome,
        #[sea_orm(num_value = 2)]
        HealthEvent,
        #[sea_orm(num_value = 3)]
        HealthEventEntry,
        #[sea_orm(num_value = 4)]
        HealthEventDoseLink,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

#[derive(Clone, Copy)]
pub(crate) struct Cursor {
    pub occurred_at: NaiveDateTime,
    pub id: i64,
    pub kind: record::Kind,
}

pub(crate) struct Page {
    pub records: Vec<record::Model>,
    pub next: Option<Cursor>,
}

pub(crate) async fn page(
    transaction: &DatabaseTransaction,
    actor: &HistoryActor,
    subject: PersonId,
    before: Option<Cursor>,
    request_id: &str,
) -> Result<Page, OperationError> {
    if !actor.permits_history() {
        return Err(OperationError::Forbidden);
    }
    let backend = transaction.get_database_backend();
    let set_subject = Query::select()
        .expr(Func::cust("pg_catalog.set_config").args([
            Expr::val("med_tracker.care_history_subject_id"),
            Expr::val(subject.get().to_string()),
            Expr::val(true),
        ]))
        .to_owned();
    transaction.execute_raw(backend.build(&set_subject)).await?;
    let check = Query::select()
        .expr_as(Func::cust("public.current_care_history_subject"), "subject")
        .to_owned();
    let allowed: Option<i64> = transaction
        .query_one_raw(backend.build(&check))
        .await?
        .ok_or(OperationError::Unavailable)?
        .try_get("", "subject")?;
    if allowed != Some(subject.get()) {
        return Err(OperationError::Forbidden);
    }

    let mut query = record::Entity::find().filter(record::Column::PersonId.eq(subject.get()));
    if let Some(before) = before {
        query = query.filter(
            Condition::any()
                .add(record::Column::OccurredAt.lt(before.occurred_at))
                .add(
                    Condition::all()
                        .add(record::Column::OccurredAt.eq(before.occurred_at))
                        .add(
                            Condition::any()
                                .add(record::Column::Kind.lt(before.kind.to_value()))
                                .add(
                                    Condition::all()
                                        .add(record::Column::Kind.eq(before.kind.to_value()))
                                        .add(record::Column::Id.lt(before.id)),
                                ),
                        ),
                ),
        );
    }
    let mut records = query
        .order_by_desc(record::Column::OccurredAt)
        .order_by_desc(record::Column::Kind)
        .order_by_desc(record::Column::Id)
        .limit(26)
        .all(transaction)
        .await?;
    let next = if records.len() > 25 {
        records.truncate(25);
        records.last().map(|record| Cursor {
            occurred_at: record.occurred_at,
            id: record.id,
            kind: record.kind,
        })
    } else {
        None
    };
    record_scoped_access(
        transaction,
        actor,
        request_id,
        AccessOutcome::Read,
        ReadScope::CareHistory(Some(subject)),
    )
    .await?;
    Ok(Page { records, next })
}
