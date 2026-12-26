use super::personal_history::{AccessOutcome, ReadScope, record_scoped_access};
use crate::models::{
    entities::person, errors::OperationError, identity::resource::HistoryActor, ids::PersonId,
};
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
    #[sea_orm(table_name = "personal_care_records_v2")]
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
        pub contact_kind: Option<String>,
        pub entry_source: Option<String>,
        pub condition_titles: Option<String>,
        pub time_zone: Option<String>,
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

pub(crate) mod entry {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "personal_episode_entries")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: i64,
        pub person_id: i64,
        pub health_event_id: i64,
        pub occurred_on: Date,
        pub occurred_time: Option<Time>,
        pub time_zone: Option<String>,
        pub body: String,
        pub recorded_by_membership_id: Option<i64>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

#[derive(serde::Serialize)]
pub(crate) struct CareRecord {
    #[serde(flatten)]
    record: record::Model,
    entries: Vec<entry::Model>,
}

async fn with_episode_entries(
    transaction: &DatabaseTransaction,
    subject: PersonId,
    records: Vec<record::Model>,
) -> Result<Vec<CareRecord>, OperationError> {
    let episode_ids: Vec<_> = records
        .iter()
        .filter(|row| row.kind == record::Kind::HealthEvent)
        .map(|row| row.id)
        .collect();
    let mut entries = std::collections::HashMap::<i64, Vec<entry::Model>>::new();
    if !episode_ids.is_empty() {
        let rows = entry::Entity::find()
            .filter(entry::Column::PersonId.eq(subject.get()))
            .filter(entry::Column::HealthEventId.is_in(episode_ids))
            .order_by_asc(entry::Column::OccurredOn)
            .order_by_asc(entry::Column::OccurredTime)
            .order_by_asc(entry::Column::Id)
            .all(transaction)
            .await?;
        for row in rows {
            entries.entry(row.health_event_id).or_default().push(row);
        }
    }
    Ok(records
        .into_iter()
        .map(|record| {
            let entries = if record.kind == record::Kind::HealthEvent {
                entries.remove(&record.id).unwrap_or_default()
            } else {
                Vec::new()
            };
            CareRecord { record, entries }
        })
        .collect())
}

pub(crate) struct Page {
    pub person_name: String,
    pub records: Vec<CareRecord>,
    pub next: Option<Cursor>,
}

pub(crate) async fn authorize_subject(
    transaction: &DatabaseTransaction,
    actor: &HistoryActor,
    subject: PersonId,
) -> Result<(), OperationError> {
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
    Ok(())
}

pub(crate) async fn subject_name(
    db: &DatabaseTransaction,
    actor: &HistoryActor,
    subject: PersonId,
) -> Result<String, OperationError> {
    authorize_subject(db, actor, subject).await?;
    let scope = Query::select()
        .expr(Func::cust("pg_catalog.set_config").args([
            Expr::val("med_tracker.sharing_subject_id"),
            Expr::val(subject.get().to_string()),
            Expr::val(true),
        ]))
        .to_owned();
    db.execute_raw(db.get_database_backend().build(&scope))
        .await?;
    person::Entity::find_by_id(subject.get())
        .select_only()
        .column(person::Column::Name)
        .into_tuple::<String>()
        .one(db)
        .await?
        .ok_or(OperationError::Forbidden)
}

pub(crate) async fn tile(
    db: &DatabaseTransaction,
    subject: PersonId,
) -> Result<Vec<(record::Kind, Option<String>)>, OperationError> {
    use record::Column;
    Ok(record::Entity::find()
        .filter(Column::PersonId.eq(subject.get()))
        .select_only()
        .columns([Column::Kind, Column::Title])
        .order_by_desc(Column::OccurredAt)
        .order_by_desc(Column::Kind)
        .order_by_desc(Column::Id)
        .limit(3)
        .into_tuple::<(record::Kind, Option<String>)>()
        .all(db)
        .await?)
}

pub(crate) async fn page(
    transaction: &DatabaseTransaction,
    actor: &HistoryActor,
    subject: PersonId,
    before: Option<Cursor>,
    request_id: &str,
) -> Result<Page, OperationError> {
    let person_name = subject_name(transaction, actor, subject).await?;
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
    let records = with_episode_entries(transaction, subject, records).await?;
    record_scoped_access(
        transaction,
        actor,
        request_id,
        AccessOutcome::Read,
        ReadScope::CareHistory(Some(subject)),
    )
    .await?;
    Ok(Page {
        person_name,
        records,
        next,
    })
}
