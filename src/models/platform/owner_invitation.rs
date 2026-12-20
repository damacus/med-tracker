use super::*;
use crate::models::{
    care::invitations::{tokens, validate_email},
    entities::household,
};
use chrono::Utc;
use sea_orm::{ActiveModelTrait, QuerySelect, Set, sea_query::Expr};
use serde_json::Value;

mod invitation {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "first_owner_invitations")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub household_id: i64,
        pub issuer_id: i64,
        pub household_name: String,
        pub email: String,
        pub token_digest: String,
        pub expires_at: DateTime,
        pub accepted_at: Option<DateTime>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub(crate) struct OwnerInvitation {
    pub email: String,
    pub token: String,
}

pub(crate) fn validate<'a>(
    name: &'a str,
    email: &str,
) -> Result<(&'a str, String), OperationError> {
    let name = name.trim();
    let invalid = || OperationError::Validation {
        details: json!({"error":"Enter a household name and a valid owner email address."}),
    };
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(invalid());
    }
    let email = validate_email(email).map_err(|_| invalid())?;
    if email.len() > 254 {
        return Err(invalid());
    }
    Ok((name, email))
}

pub(crate) async fn issue(
    transaction: &DatabaseTransaction,
    account_id: i64,
    name: &str,
    email: &str,
    meta: &RequestMeta,
    settings: Option<&Value>,
) -> Result<Option<OwnerInvitation>, OperationError> {
    let (name, email) = validate(name, email)?;
    serialize(transaction).await?;
    let actor = authorize(transaction, account_id, "write_platform_users").await?;
    let existing = invitation::Entity::find()
        .filter(invitation::Column::HouseholdName.eq(name))
        .filter(invitation::Column::Email.eq(&email))
        .one(transaction)
        .await?;
    let now = Utc::now().naive_utc();
    if existing
        .as_ref()
        .is_some_and(|row| row.accepted_at.is_some() || row.expires_at > now)
    {
        return Ok(None);
    }
    if account::Entity::find()
        .filter(account::Column::Email.eq(&email))
        .one(transaction)
        .await?
        .is_some()
    {
        return Err(OperationError::Validation {
            details: json!({"error":"The first owner must use an email without an existing account."}),
        });
    }

    let (token, _) = tokens::issue()?;
    let token = format!("owner_{token}");
    let expires_at = now + chrono::Duration::days(7);
    let digest = tokens::digest(&token);
    let (household_id, event) = if let Some(row) = existing {
        active_home(transaction, row.household_id).await?;
        let result = invitation::Entity::update_many()
            .filter(invitation::Column::HouseholdId.eq(row.household_id))
            .filter(invitation::Column::AcceptedAt.is_null())
            .filter(invitation::Column::ExpiresAt.lte(now))
            .col_expr(invitation::Column::IssuerId, Expr::value(account_id))
            .col_expr(invitation::Column::TokenDigest, Expr::value(digest))
            .col_expr(invitation::Column::ExpiresAt, Expr::value(expires_at))
            .exec(transaction)
            .await?;
        if result.rows_affected != 1 {
            return Err(OperationError::NotFound);
        }
        (row.household_id, "platform/owner_invitation/renewed")
    } else {
        let timezone = crate::models::identity::time_zone::preferred(&json!({}), settings)
            .map_err(|_| OperationError::Unavailable)?;
        let home = household::ActiveModel {
            name: Set(name.into()),
            slug: Set(format!(
                "{}-{}",
                slug::slugify(name),
                ulid::Ulid::generate().to_string().to_lowercase()
            )),
            created_by_account_id: Set(Some(account_id)),
            timezone: Set(timezone.to_string()),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(transaction)
        .await?;
        invitation::ActiveModel {
            household_id: Set(home.id),
            issuer_id: Set(account_id),
            household_name: Set(name.into()),
            email: Set(email.clone()),
            token_digest: Set(digest),
            expires_at: Set(expires_at),
            accepted_at: Set(None),
        }
        .insert(transaction)
        .await?;
        (home.id, "platform/owner_invitation/issued")
    };
    record(
        transaction,
        "Household",
        household_id,
        event,
        json!({"outcome":"queued","fresh_mfa":true}),
        &meta.administrator(account_id, actor.person_id),
    )
    .await?;
    Ok(Some(OwnerInvitation { email, token }))
}

pub(crate) fn matches(token: &str) -> bool {
    token.starts_with("owner_")
}

async fn scope(db: &impl ConnectionTrait, token: &str) -> Result<String, OperationError> {
    let digest = tokens::digest(token);
    // SeaQuery cannot express a transaction-local PostgreSQL RLS setting.
    db.execute_raw(Statement::from_sql_and_values(
        db.get_database_backend(),
        "SELECT set_config('med_tracker.current_invitation_token_digest',$1,true)",
        [digest.clone().into()],
    ))
    .await?;
    Ok(digest)
}

fn pending(digest: String) -> sea_orm::Select<invitation::Entity> {
    invitation::Entity::find()
        .filter(invitation::Column::TokenDigest.eq(digest))
        .filter(invitation::Column::AcceptedAt.is_null())
        .filter(invitation::Column::ExpiresAt.gt(Utc::now().naive_utc()))
}

async fn active_home(
    db: &impl ConnectionTrait,
    id: i64,
) -> Result<household::Model, OperationError> {
    household::Entity::find_by_id(id)
        .filter(household::Column::Status.eq("active"))
        .filter(household::Column::LifecycleState.eq("active"))
        .one(db)
        .await?
        .ok_or(OperationError::NotFound)
}

pub(crate) async fn preview_in(
    db: &impl ConnectionTrait,
    token: &str,
) -> Result<(String, String), OperationError> {
    let row = pending(scope(db, token).await?)
        .one(db)
        .await?
        .ok_or(OperationError::NotFound)?;
    let home = active_home(db, row.household_id).await?;
    Ok((row.email, home.name))
}

pub(crate) async fn accept(
    db: &impl ConnectionTrait,
    token: &str,
    email: &str,
) -> Result<i64, OperationError> {
    let digest = scope(db, token).await?;
    let row = pending(digest.clone())
        .filter(invitation::Column::Email.eq(email))
        .one(db)
        .await?
        .ok_or(OperationError::NotFound)?;
    household::Entity::find_by_id(row.household_id)
        .filter(household::Column::Status.eq("active"))
        .filter(household::Column::LifecycleState.eq("active"))
        .lock_exclusive()
        .one(db)
        .await?
        .ok_or(OperationError::NotFound)?;
    let result = invitation::Entity::update_many()
        .col_expr(
            invitation::Column::AcceptedAt,
            Expr::value(Utc::now().naive_utc()),
        )
        .filter(invitation::Column::HouseholdId.eq(row.household_id))
        .filter(invitation::Column::TokenDigest.eq(digest))
        .filter(invitation::Column::AcceptedAt.is_null())
        .filter(invitation::Column::ExpiresAt.gt(Utc::now().naive_utc()))
        .exec(db)
        .await?;
    if result.rows_affected != 1 {
        return Err(OperationError::NotFound);
    }
    // PostgreSQL RLS determines the scope for owner membership and audit writes.
    db.execute_raw(Statement::from_sql_and_values(
        db.get_database_backend(),
        "SELECT set_config('med_tracker.current_household_id',$1,true)",
        [row.household_id.to_string().into()],
    ))
    .await?;
    Ok(row.household_id)
}
