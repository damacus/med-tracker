use sea_orm::{
    ColumnTrait, Condition, ConnectionTrait, DatabaseTransaction, FromQueryResult, Iterable,
    sea_query::{Expr, ExprTrait, JoinType, Query},
};

use super::{HouseholdScope, account, account_lockout, household, membership};
use crate::models::errors::OperationError;

#[derive(FromQueryResult)]
struct HouseholdAccess {
    household_status: Option<String>,
    household_lifecycle: Option<String>,
    #[sea_orm(nested)]
    membership: Option<membership::Model>,
}

pub(super) async fn verify(
    transaction: &DatabaseTransaction,
    scope: &HouseholdScope,
) -> Result<membership::Model, OperationError> {
    let lockout = Query::select()
        .column(account_lockout::Column::AccountId.as_column_ref())
        .from(account_lockout::Entity)
        .and_where(account_lockout::Column::AccountId.eq(scope.actor.account_id))
        .and_where(account_lockout::Column::Deadline.gt(chrono::Utc::now().naive_utc()))
        .to_owned();
    let query = Query::select()
        .columns(membership::Column::iter().map(|column| column.as_column_ref()))
        .expr_as(
            Expr::col(household::Column::Status.as_column_ref()),
            "household_status",
        )
        .expr_as(
            Expr::col(household::Column::LifecycleState.as_column_ref()),
            "household_lifecycle",
        )
        .from(account::Entity)
        .join(
            JoinType::LeftJoin,
            household::Entity,
            household::Column::Id.eq(scope.household_id),
        )
        .join(
            JoinType::LeftJoin,
            membership::Entity,
            Condition::all()
                .add(
                    Expr::col(membership::Column::PersonId.as_column_ref())
                        .equals(account::Column::PersonId.as_column_ref()),
                )
                .add(
                    Expr::col(membership::Column::HouseholdId.as_column_ref())
                        .equals(household::Column::Id.as_column_ref()),
                )
                .add(membership::Column::Status.eq("active"))
                .add(membership::Column::RevokedAt.is_null()),
        )
        .and_where(account::Column::Id.eq(scope.actor.account_id))
        .and_where(account::Column::Active.eq(true))
        .and_where(account::Column::Status.eq(2))
        .and_where(Expr::not_exists(lockout))
        .to_owned();
    let row = HouseholdAccess::find_by_statement(transaction.get_database_backend().build(&query))
        .one(transaction)
        .await?
        .ok_or(OperationError::Unauthenticated)?;
    let status = row.household_status.ok_or(OperationError::NotFound)?;
    if status != "active" || row.household_lifecycle.as_deref() != Some("active") {
        return Err(OperationError::Forbidden);
    }
    row.membership.ok_or(OperationError::Forbidden)
}
