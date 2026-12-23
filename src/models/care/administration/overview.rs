use super::*;
use loco_rs::model::TenantQueryExt;

use sea_orm::{
    FromQueryResult, QueryTrait, Select,
    sea_query::{Expr, SelectStatement},
};

#[derive(FromQueryResult, serde::Serialize)]
pub(crate) struct Card {
    pub slug: String,
    pub name: String,
    pub active_members: i64,
    pub pending_invitations: i64,
    pub ai_suggestions_enabled: bool,
}

#[derive(FromQueryResult)]
pub struct Overview {
    pub ai_suggestions_enabled: bool,
    pub household_name: String,
    pub active_members: i64,
    pub pending_invitations: i64,
    pub expired_invitations: i64,
}

pub async fn household_name(tenant: &TenantTransaction) -> Result<String, OperationError> {
    authorize(tenant).await?;
    let household = household::Entity::find_by_id(tenant.scope().household_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    Ok(household.name)
}

fn scalar(query: SelectStatement) -> Expr {
    Expr::SubQuery(None, Box::new(query.into()))
}

fn active(tenant: &TenantTransaction) -> Select<membership::Entity> {
    membership::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(membership::Column::Status.eq("active"))
        .filter(membership::Column::RevokedAt.is_null())
}

fn invitations(tenant: &TenantTransaction) -> Select<household_invitation::Entity> {
    household_invitation::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(household_invitation::Column::AcceptedAt.is_null())
        .filter(household_invitation::Column::RevokedAt.is_null())
}

fn card_query(tenant: &TenantTransaction, now: chrono::NaiveDateTime) -> Select<household::Entity> {
    household::Entity::find_by_id(tenant.scope().household_id)
        .select_only()
        .column(household::Column::Slug)
        .column(household::Column::Name)
        .column(household::Column::AiSuggestionsEnabled)
        .expr_as(
            scalar(
                active(tenant)
                    .select_only()
                    .expr(membership::Column::Id.count())
                    .into_query(),
            ),
            "active_members",
        )
        .expr_as(
            scalar(
                invitations(tenant)
                    .filter(household_invitation::Column::ExpiresAt.gt(now))
                    .select_only()
                    .expr(household_invitation::Column::Id.count())
                    .into_query(),
            ),
            "pending_invitations",
        )
}

pub(crate) async fn card(tenant: &TenantTransaction) -> Result<Card, OperationError> {
    authorize(tenant).await?;
    card_query(tenant, Utc::now().naive_utc())
        .into_model::<Card>()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)
}

pub async fn read(tenant: &TenantTransaction) -> Result<Overview, OperationError> {
    authorize(tenant).await?;
    let cutoff = Utc::now();
    let now = cutoff.naive_utc();
    let expired = invitations(tenant)
        .filter(household_invitation::Column::ExpiresAt.lte(now))
        .select_only()
        .expr(household_invitation::Column::Id.count())
        .into_query();
    card_query(tenant, now)
        .column_as(household::Column::Name, "household_name")
        .expr_as(scalar(expired), "expired_invitations")
        .into_model::<Overview>()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)
}

pub(crate) async fn extra_card(
    db: &sea_orm::DatabaseConnection,
    scope: &access::HouseholdScope,
    settings: Option<&Value>,
    principal: &crate::models::identity::browser::BrowserPrincipal,
    person_id: i64,
) -> Result<Option<(Card, Expr)>, OperationError> {
    if scope.actor.account_id != principal.account_id() {
        return Err(OperationError::Forbidden);
    }
    let tenant = access::begin_browser_read(db, scope, settings).await?;
    principal
        .revalidate_account_person(
            tenant.transaction(),
            crate::models::ids::PersonId::from_database(person_id),
        )
        .await?;
    if !can_manage(&tenant).await? {
        tenant.commit().await?;
        return Ok(None);
    }
    let value = card(&tenant).await?;
    let member = tenant.membership();
    if member.person_id != person_id {
        return Err(OperationError::Forbidden);
    }
    let check = membership::Entity::find_by_id(member.id)
        .filter(membership::Column::PersonId.eq(person_id))
        .filter(membership::Column::HouseholdId.eq(scope.household_id))
        .filter(membership::Column::Role.eq(member.role.as_str()))
        .filter(membership::Column::PermissionsVersion.eq(member.permissions_version))
        .filter(membership::Column::Status.eq("active"))
        .filter(membership::Column::RevokedAt.is_null())
        .select_only()
        .column(membership::Column::Id)
        .into_query();
    tenant.commit().await?;
    Ok(Some((value, Expr::exists(check))))
}
