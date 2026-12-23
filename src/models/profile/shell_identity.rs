use sea_orm::{
    ColumnTrait, Condition, EntityTrait, FromQueryResult, QuerySelect, QueryTrait,
    sea_query::{Alias, Expr, ExprTrait, JoinType},
};
use std::collections::HashSet;

use super::{avatar, avatar_choice::Source, builtin_avatar, gravatar};
use crate::models::{
    access::{self, PersonAccess, TenantTransaction, person_queries},
    care::person_selector::PersonOption,
    entities::{account, person},
    errors::OperationError,
};

mod episode;
pub(crate) use episode::{episode_portraits, join_portrait, page_portraits, participant_portraits};

pub(crate) struct ShellIdentity {
    pub account: account::Model,
    pub person_name: Option<String>,
    pub avatar_key: Option<&'static str>,
    pub avatar_attached: bool,
    pub gravatar_url: Option<String>,
}

impl ShellIdentity {
    pub(crate) fn from_options(
        account: account::Model,
        options: &mut [PersonOption],
        approved: Option<Vec<i64>>,
    ) -> Self {
        let approved: HashSet<_> = approved.into_iter().flatten().collect();
        for option in options.iter_mut() {
            if !approved.contains(&option.id.get()) {
                option.gravatar_url = None;
            }
        }
        let actor = options
            .iter()
            .find(|option| option.id.get() == account.person_id);
        Self {
            account,
            person_name: actor.map(|option| option.name.clone()),
            avatar_key: actor.and_then(|option| option.avatar_key),
            avatar_attached: actor.is_some_and(|option| option.avatar),
            gravatar_url: actor.and_then(|option| option.gravatar_url.clone()),
        }
    }
}

#[derive(FromQueryResult)]
struct ShellPerson {
    id: i64,
    name: String,
    avatar_key: i32,
    avatar_source: i32,
}

#[derive(FromQueryResult)]
struct Projection {
    #[sea_orm(nested)]
    account: account::Model,
    #[sea_orm(nested(prefix = "shell_person_"))]
    person: Option<ShellPerson>,
    avatar_service: Option<String>,
}

pub(crate) async fn for_episode(
    tenant: &TenantTransaction,
) -> Result<ShellIdentity, OperationError> {
    let account_id = tenant.scope().actor.account_id;
    let person_id = tenant.membership().person_id;
    let can_view = access::can_access_person(tenant, person_id, PersonAccess::View).await?;
    let participants = person_queries::household_people(tenant.scope())
        .select_only()
        .column(person::Column::Id)
        .into_query();
    let avatars = Alias::new("account_avatars");
    let mut query = account::Entity::find_by_id(account_id)
        .column_as(person::Column::Id, "shell_person_id")
        .column_as(person::Column::Name, "shell_person_name")
        .column_as(person::Column::AvatarKey, "shell_person_avatar_key")
        .column_as(person::Column::AvatarSource, "shell_person_avatar_source")
        .expr_as(
            Expr::col((avatars.clone(), Alias::new("service_name"))),
            "avatar_service",
        );
    QueryTrait::query(&mut query)
        .join(
            JoinType::LeftJoin,
            person::Entity,
            Condition::all()
                .add(Expr::val(can_view))
                .add(person::Column::Id.eq(person_id))
                .add(
                    Expr::col(person::Column::Id.as_column_ref())
                        .equals(account::Column::PersonId.as_column_ref()),
                )
                .add(person::Column::Id.in_subquery(participants)),
        )
        .join(
            JoinType::LeftJoin,
            avatars.clone(),
            Condition::all().add(person::Column::Id.is_not_null()).add(
                Expr::col((avatars, Alias::new("account_id")))
                    .equals(account::Column::Id.as_column_ref()),
            ),
        );
    let projection = query
        .into_model::<Projection>()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::Unauthenticated)?;
    let Some(person) = projection.person else {
        access::recheck(tenant).await?;
        return Ok(ShellIdentity {
            account: projection.account,
            person_name: None,
            avatar_key: None,
            avatar_attached: false,
            gravatar_url: None,
        });
    };
    let avatar_attached = if Source::from_code(person.avatar_source).shows_photo()
        && let Some(service) = projection.avatar_service.as_deref()
    {
        avatar::require_supported_service(service)?;
        true
    } else {
        false
    };
    let gravatar_url = gravatar::for_shell_actor(tenant, person.id, avatar_attached).await?;
    Ok(ShellIdentity {
        account: projection.account,
        person_name: Some(person.name),
        avatar_key: builtin_avatar::key(person.avatar_key),
        avatar_attached,
        gravatar_url,
    })
}
