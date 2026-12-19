use super::*;
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, QuerySelect, Statement, TransactionTrait,
};

pub async fn list(tenant: &TenantTransaction) -> Result<Vec<InvitationSummary>, OperationError> {
    collection(tenant, None).await
}

pub async fn list_api(
    tenant: &TenantTransaction,
) -> Result<Vec<InvitationSummary>, OperationError> {
    collection(tenant, Some(100)).await
}

async fn collection(
    tenant: &TenantTransaction,
    limit: Option<u64>,
) -> Result<Vec<InvitationSummary>, OperationError> {
    administration::authorize(tenant).await?;
    let rows = household_invitation::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .order_by_desc(household_invitation::Column::CreatedAt)
        .order_by_desc(household_invitation::Column::Id)
        .limit(limit)
        .all(tenant.transaction())
        .await?;
    let now = Utc::now().naive_utc();
    Ok(rows.iter().map(|row| summary(row, now)).collect())
}

pub async fn preview(db: &DatabaseConnection, token: &str) -> Result<Value, OperationError> {
    use crate::models::entities::household;
    if token.trim().is_empty() {
        return Err(super::acceptance::unavailable());
    }
    let transaction = db.begin().await?;
    transaction
        .execute_unprepared("SET LOCAL ROLE med_tracker_app")
        .await?;
    if crate::models::platform::owner_invitation::matches(token) {
        let (email, name) =
            crate::models::platform::owner_invitation::preview_in(&transaction, token).await?;
        transaction.commit().await?;
        return Ok(
            json!({"email":email,"membership_role":"owner","household_name":name,"dependent_sharing":false,"first_owner":true}),
        );
    }
    transaction.query_one_raw(Statement::from_sql_and_values(DbBackend::Postgres,"SELECT set_config('med_tracker.current_account_id','',true),set_config('med_tracker.current_household_id','',true),set_config('med_tracker.current_membership_id','',true),set_config('med_tracker.current_invitation_token_digest',$1,true)",[tokens::digest(token).into()])).await?;
    let row = household_invitation::Entity::find()
        .filter(household_invitation::Column::TokenDigest.eq(tokens::digest(token)))
        .filter(InvitationStatus::Pending.condition(Utc::now().naive_utc()))
        .one(&transaction)
        .await?
        .ok_or_else(super::acceptance::unavailable)?;
    transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT set_config('med_tracker.current_household_id',$1,true)",
            [row.household_id.to_string().into()],
        ))
        .await?;
    let home = household::Entity::find_by_id(row.household_id)
        .one(&transaction)
        .await?
        .ok_or_else(super::acceptance::unavailable)?;
    if home.status != "active" || home.lifecycle_state != "active" {
        return Err(super::acceptance::unavailable());
    }
    transaction.commit().await?;
    Ok(
        json!({"email":row.email,"membership_role":row.membership_role,"household_name":home.name,"dependent_sharing":row.dependent_sharing}),
    )
}
