use super::{Source, builtin_avatar, update_display};
use crate::models::{
    access::{self, TenantTransaction},
    care::{administration::persistence, guardian_declarations, people, sync},
    entities::{account, carer_relationship, membership},
    errors::OperationError,
    identity::browser::BrowserPrincipal,
    ids::PersonId,
};
use sea_orm::{
    ColumnTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect, Select,
    sea_query::{Alias, Expr, ExprTrait, Query},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize, sea_orm::FromQueryResult)]
pub(crate) struct Authority {
    participation_id: i64,
    permissions_version: i32,
    relationship_id: i64,
    declaration_id: i64,
}

fn guardian_relationship(
    tenant: &TenantTransaction,
    target: PersonId,
) -> Select<carer_relationship::Entity> {
    let declarations = Query::select()
        .column("id")
        .from((Alias::new("public"), Alias::new("guardian_declarations")))
        .and_where(Expr::col("guardian_person_id").eq(tenant.membership().person_id))
        .and_where(Expr::col("subject_person_id").eq(target.get()))
        .and_where(Expr::col("withdrawn_at").is_null())
        .and_where(Expr::col("superseded_at").is_null())
        .to_owned();
    carer_relationship::Entity::find()
        .filter(carer_relationship::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(carer_relationship::Column::CarerId.eq(tenant.membership().person_id))
        .filter(carer_relationship::Column::PatientId.eq(target.get()))
        .filter(carer_relationship::Column::Active.eq(true))
        .filter(carer_relationship::Column::GuardianDeclarationId.in_subquery(declarations))
}

pub(crate) async fn visible_authority(
    tenant: &TenantTransaction,
    target: PersonId,
) -> Result<Option<Authority>, OperationError> {
    if target.get() == tenant.membership().person_id {
        return Ok(None);
    }
    let db = tenant.transaction();
    if account::Entity::find()
        .select_only()
        .column(account::Column::Id)
        .filter(account::Column::PersonId.eq(target.get()))
        .into_tuple::<i64>()
        .one(db)
        .await?
        .is_some()
    {
        return Ok(None);
    }
    let Some(link) = guardian_relationship(tenant, target).one(db).await? else {
        return Ok(None);
    };
    let Some(declaration_id) = link.guardian_declaration_id else {
        return Ok(None);
    };
    Ok(membership::Entity::find()
        .filter(membership::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(membership::Column::PersonId.eq(target.get()))
        .filter(membership::Column::Status.eq("active"))
        .filter(membership::Column::RevokedAt.is_null())
        .one(db)
        .await?
        .map(|participation| Authority {
            participation_id: participation.id,
            permissions_version: participation.permissions_version,
            relationship_id: link.id,
            declaration_id,
        }))
}

async fn recheck(
    tenant: &TenantTransaction,
    principal: &BrowserPrincipal,
    target: PersonId,
    authority: Authority,
) -> Result<(), OperationError> {
    if !people::can_manage(tenant, target.get()).await?
        || visible_authority(tenant, target).await? != Some(authority)
    {
        return Err(OperationError::Forbidden);
    }
    principal
        .revalidate_account_person(
            tenant.transaction(),
            PersonId::from_database(tenant.membership().person_id),
        )
        .await
}

pub(crate) async fn write(
    tenant: &TenantTransaction,
    principal: &BrowserPrincipal,
    target: PersonId,
    avatar: builtin_avatar::BuiltInAvatar,
    authority: Authority,
) -> Result<(), OperationError> {
    guardian_declarations::lock_creator_account(tenant).await?;
    sync::lock(tenant).await?;
    if !people::can_manage(tenant, target.get()).await? {
        return Err(OperationError::Forbidden);
    }
    let db = tenant.transaction();
    // The accounts foreign key is deferred and takes KEY SHARE when a link commits.
    // Take FOR UPDATE here and check for any account in a fresh query after the wait.
    let person = access::person_queries::household_people(tenant.scope())
        .filter(crate::models::entities::person::Column::Id.eq(target.get()))
        .lock_exclusive()
        .one(db)
        .await?
        .ok_or(OperationError::Forbidden)?;
    let participations = membership::Entity::find()
        .filter(membership::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(membership::Column::Id.is_in([tenant.membership().id, authority.participation_id]))
        .order_by_asc(membership::Column::Id)
        .lock_shared()
        .all(db)
        .await?;
    if participations.len() != 2 {
        return Err(OperationError::Forbidden);
    }
    guardian_relationship(tenant, target)
        .filter(carer_relationship::Column::Id.eq(authority.relationship_id))
        .filter(carer_relationship::Column::GuardianDeclarationId.eq(authority.declaration_id))
        .lock_shared()
        .one(db)
        .await?
        .ok_or(OperationError::Forbidden)?;
    recheck(tenant, principal, target, authority).await?;

    let source = Source::from_code(person.avatar_source);
    if person.avatar_key != avatar.code() || source != Source::BuiltIn {
        let before = json!({"avatar_key":builtin_avatar::key(person.avatar_key), "avatar_source":source.name()});
        let after = json!({"avatar_key":builtin_avatar::key(avatar.code()), "avatar_source":Source::BuiltIn.name()});
        update_display(db, person, avatar.code(), Source::BuiltIn).await?;
        persistence::record_version_as(
            tenant,
            "Person",
            target.get(),
            "update",
            Some(before),
            after,
            Some(principal.provenance()),
        )
        .await?;
    }
    recheck(tenant, principal, target, authority).await
}
