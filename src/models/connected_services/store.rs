use crate::models::{
    errors::OperationError,
    ids::{AccountId, PersonId},
};
use chrono::{DateTime, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::Set,
    ColumnTrait, Condition, DatabaseTransaction, DbErr, EntityTrait, QueryFilter, QueryOrder,
    QuerySelect, SqlErr,
    sea_query::{Expr, ExprTrait, Func, OnConflict},
};
use uuid::Uuid;

#[derive(serde::Serialize)]
pub(crate) struct Progress {
    category: String,
    last_success: Option<DateTime<Utc>>,
    window_end: Option<DateTime<Utc>>,
    high_water: Option<DateTime<Utc>>,
}

pub(crate) async fn progress(
    db: &DatabaseTransaction,
    id: Uuid,
) -> Result<Vec<Progress>, OperationError> {
    Ok(sync_state::Entity::find()
        .filter(sync_state::Column::ConnectionId.eq(id))
        .order_by_asc(sync_state::Column::Category)
        .all(db)
        .await?
        .into_iter()
        .map(|s| Progress {
            category: s.category,
            last_success: s.last_success,
            window_end: s.window_end,
            high_water: s.high_water,
        })
        .collect())
}

mod entities;
use entities::{connection, oauth_attempt, observation, sync_state};

pub(crate) struct Connection {
    pub id: Uuid,
    pub person_id: PersonId,
    pub provider: String,
    pub external_profile_hash: String,
    pub credentials: Option<Vec<u8>>,
    pub categories: Vec<String>,
    pub start_date: NaiveDate,
    pub generation: i64,
}

pub(crate) struct SyncState {
    pub category: String,
    pub cursor: Option<String>,
    pub modified_since: Option<DateTime<Utc>>,
    pub last_success: Option<DateTime<Utc>>,
    pub window_end: Option<DateTime<Utc>>,
    pub high_water: Option<DateTime<Utc>>,
    pub subscription: Option<String>,
}

pub(crate) struct Observation {
    pub id: Uuid,
    pub category: String,
    pub external_id_hash: String,
    pub modified: DateTime<Utc>,
    pub observed_at: DateTime<Utc>,
    pub payload: Vec<u8>,
}

pub(crate) struct HistoryCursor {
    pub observed_at: DateTime<Utc>,
    pub id: Uuid,
}

pub(crate) async fn get_connection(
    db: &DatabaseTransaction,
    person_id: PersonId,
    provider: &str,
) -> Result<Option<Connection>, OperationError> {
    Ok(connection::Entity::find()
        .filter(connection::Column::PersonId.eq(person_id.get()))
        .filter(connection::Column::Provider.eq(provider))
        .one(db)
        .await?
        .map(Connection::from))
}

pub(crate) async fn lock_connection(
    db: &DatabaseTransaction,
    id: Uuid,
    generation: i64,
) -> Result<Option<Connection>, OperationError> {
    Ok(connection::Entity::find_by_id(id)
        .filter(connection::Column::Generation.eq(generation))
        .lock_exclusive()
        .one(db)
        .await?
        .map(Connection::from))
}

pub(crate) async fn replace_connection(
    db: &DatabaseTransaction,
    incoming: &Connection,
) -> Result<Connection, OperationError> {
    use connection::Column;

    let result = connection::Entity::insert(connection::ActiveModel {
        id: Set(incoming.id),
        person_id: Set(incoming.person_id.get()),
        provider: Set(incoming.provider.clone()),
        external_profile_hash: Set(incoming.external_profile_hash.clone()),
        credentials: Set(incoming.credentials.clone()),
        categories: Set(entities::Categories(incoming.categories.clone())),
        start_date: Set(incoming.start_date),
        generation: Set(1),
    })
    .on_conflict(
        OnConflict::columns([Column::PersonId, Column::Provider])
            .update_columns([Column::Credentials, Column::Categories, Column::StartDate])
            .value(
                Column::Generation,
                Expr::col((connection::Entity, Column::Generation)).add(1),
            )
            .action_and_where(
                Expr::col((connection::Entity, Column::ExternalProfileHash))
                    .equals(("excluded", Column::ExternalProfileHash)),
            )
            .to_owned(),
    )
    .exec_with_returning(db)
    .await;
    match result {
        Ok(row) => Ok(row.into()),
        Err(DbErr::RecordNotFound(_)) => Err(profile_conflict()),
        Err(error) => {
            if matches!(error.sql_err(), Some(SqlErr::UniqueConstraintViolation(name))
                if name.contains("connected_service_provider_profile_key"))
            {
                return Err(profile_conflict());
            }
            Err(error.into())
        }
    }
}

fn profile_conflict() -> OperationError {
    OperationError::Conflict {
        code: "connected_service_profile_conflict".into(),
        details: serde_json::json!({}),
    }
}

pub(crate) async fn update_credentials(
    db: &DatabaseTransaction,
    id: Uuid,
    credentials: Vec<u8>,
) -> Result<bool, OperationError> {
    let effects = connection::Entity::update_many()
        .filter(connection::Column::Id.eq(id))
        .filter(connection::Column::Credentials.is_not_null())
        .col_expr(connection::Column::Credentials, Expr::val(credentials))
        .exec(db)
        .await?;
    Ok(effects.rows_affected == 1)
}

pub(crate) async fn clear_credentials(
    db: &DatabaseTransaction,
    id: Uuid,
) -> Result<bool, OperationError> {
    use connection::Column;

    let effects = connection::Entity::update_many()
        .filter(Column::Id.eq(id))
        .filter(Column::Credentials.is_not_null())
        .col_expr(Column::Credentials, Expr::val(Option::<Vec<u8>>::None))
        .col_expr(Column::Generation, Expr::col(Column::Generation).add(1))
        .exec(db)
        .await?;
    Ok(effects.rows_affected == 1)
}

pub(crate) async fn get_sync_state(
    db: &DatabaseTransaction,
    connection_id: Uuid,
    category: &str,
) -> Result<Option<SyncState>, OperationError> {
    Ok(
        sync_state::Entity::find_by_id((connection_id, category.to_owned()))
            .one(db)
            .await?
            .map(SyncState::from),
    )
}

pub(crate) async fn write_sync_state(
    db: &DatabaseTransaction,
    connection_id: Uuid,
    value: SyncState,
) -> Result<(), OperationError> {
    use sync_state::Column;

    sync_state::Entity::insert(sync_state::ActiveModel {
        connection_id: Set(connection_id),
        category: Set(value.category),
        cursor: Set(value.cursor),
        modified_since: Set(value.modified_since),
        last_success: Set(value.last_success),
        window_end: Set(value.window_end),
        high_water: Set(value.high_water),
        subscription: Set(value.subscription),
    })
    .on_conflict(
        OnConflict::columns([Column::ConnectionId, Column::Category])
            .update_columns([
                Column::Cursor,
                Column::ModifiedSince,
                Column::LastSuccess,
                Column::WindowEnd,
                Column::HighWater,
                Column::Subscription,
            ])
            .to_owned(),
    )
    .exec_without_returning(db)
    .await?;
    Ok(())
}

pub(crate) async fn upsert_observation(
    db: &DatabaseTransaction,
    connection_id: Uuid,
    value: Observation,
) -> Result<bool, OperationError> {
    use observation::Column;

    let result = observation::Entity::insert(observation::ActiveModel {
        id: Set(value.id),
        connection_id: Set(connection_id),
        category: Set(value.category),
        external_id_hash: Set(value.external_id_hash),
        modified: Set(value.modified),
        observed_at: Set(value.observed_at),
        payload: Set(value.payload),
    })
    .on_conflict(
        OnConflict::columns([
            Column::ConnectionId,
            Column::Category,
            Column::ExternalIdHash,
        ])
        .update_columns([Column::Modified, Column::ObservedAt, Column::Payload])
        .action_and_where(
            Expr::col((observation::Entity, Column::Modified))
                .lt(Expr::col(("excluded", Column::Modified))),
        )
        .to_owned(),
    )
    .exec_without_returning(db)
    .await?;
    Ok(result == 1)
}

pub(crate) async fn history(
    db: &DatabaseTransaction,
    connection_id: Uuid,
    before: Option<HistoryCursor>,
    limit: u64,
) -> Result<Vec<Observation>, OperationError> {
    use observation::Column;

    let mut query = observation::Entity::find()
        .filter(Column::ConnectionId.eq(connection_id))
        .order_by_desc(Column::ObservedAt)
        .order_by_desc(Column::Id)
        .limit(limit);
    if let Some(before) = before {
        query = query.filter(
            Condition::any()
                .add(Column::ObservedAt.lt(before.observed_at))
                .add(
                    Condition::all()
                        .add(Column::ObservedAt.eq(before.observed_at))
                        .add(Column::Id.lt(before.id)),
                ),
        );
    }
    Ok(query
        .all(db)
        .await?
        .into_iter()
        .map(Observation::from)
        .collect())
}

pub(crate) async fn delete_observations(
    db: &DatabaseTransaction,
    connection_id: Uuid,
) -> Result<u64, OperationError> {
    let effects = observation::Entity::delete_many()
        .filter(observation::Column::ConnectionId.eq(connection_id))
        .exec(db)
        .await?;
    Ok(effects.rows_affected)
}

pub(crate) async fn reset_sync_state(
    db: &DatabaseTransaction,
    connection_id: Uuid,
) -> Result<(), OperationError> {
    sync_state::Entity::delete_many()
        .filter(sync_state::Column::ConnectionId.eq(connection_id))
        .exec(db)
        .await?;
    Ok(())
}

pub(crate) async fn remove_connection(
    db: &DatabaseTransaction,
    connection_id: Uuid,
) -> Result<bool, OperationError> {
    Ok(connection::Entity::delete_by_id(connection_id)
        .exec(db)
        .await?
        .rows_affected
        == 1)
}

impl From<connection::Model> for Connection {
    fn from(value: connection::Model) -> Self {
        Self {
            id: value.id,
            person_id: PersonId::from_database(value.person_id),
            provider: value.provider,
            external_profile_hash: value.external_profile_hash,
            credentials: value.credentials,
            categories: value.categories.0,
            start_date: value.start_date,
            generation: value.generation,
        }
    }
}

impl From<sync_state::Model> for SyncState {
    fn from(value: sync_state::Model) -> Self {
        Self {
            category: value.category,
            cursor: value.cursor,
            modified_since: value.modified_since,
            last_success: value.last_success,
            window_end: value.window_end,
            high_water: value.high_water,
            subscription: value.subscription,
        }
    }
}

impl From<observation::Model> for Observation {
    fn from(value: observation::Model) -> Self {
        Self {
            id: value.id,
            category: value.category,
            external_id_hash: value.external_id_hash,
            modified: value.modified,
            observed_at: value.observed_at,
            payload: value.payload,
        }
    }
}

pub(crate) async fn begin_attempt(
    db: &DatabaseTransaction,
    person: PersonId,
    provider: &str,
    account: AccountId,
    state: Uuid,
    expires: DateTime<Utc>,
) -> Result<(), OperationError> {
    use oauth_attempt::Column;

    oauth_attempt::Entity::insert(oauth_attempt::ActiveModel {
        person_id: Set(person.get()),
        provider: Set(provider.to_owned()),
        account_id: Set(account.get()),
        state: Set(state),
        expires_at: Set(expires),
    })
    .on_conflict(
        OnConflict::columns([Column::PersonId, Column::Provider])
            .update_columns([Column::AccountId, Column::State, Column::ExpiresAt])
            .to_owned(),
    )
    .exec_without_returning(db)
    .await?;
    Ok(())
}

pub(crate) async fn consume_attempt(
    db: &DatabaseTransaction,
    person: PersonId,
    provider: &str,
    account: AccountId,
    state: Uuid,
) -> Result<bool, OperationError> {
    use oauth_attempt::Column;

    let result = oauth_attempt::Entity::delete_by_id((person.get(), provider.to_owned()))
        .filter(Column::AccountId.eq(account.get()))
        .filter(Column::State.eq(state))
        .filter(Expr::col(Column::ExpiresAt).gt(Func::cust("pg_catalog.clock_timestamp")))
        .exec(db)
        .await?;
    Ok(result.rows_affected == 1)
}

pub(crate) async fn cancel_attempt(
    db: &DatabaseTransaction,
    person: PersonId,
    provider: &str,
) -> Result<(), OperationError> {
    oauth_attempt::Entity::delete_by_id((person.get(), provider.to_owned()))
        .exec(db)
        .await?;
    Ok(())
}
