use super::{ShellIdentity, Source, avatar, builtin_avatar, gravatar};
use crate::models::{
    access::{PersonAccess, TenantTransaction, person_queries},
    authorization,
    entities::{
        account, active_storage_attachment as attachment, active_storage_blob as blob, person,
    },
    errors::OperationError,
    ids::PersonId,
};
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, FromQueryResult, QueryFilter, QuerySelect, QueryTrait,
    sea_query::{Alias, Expr, ExprTrait, JoinType, Query, extension::postgres::PgExpr},
};

#[derive(FromQueryResult)]
struct Portrait {
    #[sea_orm(nested)]
    person: person::Model,
    owner_id: Option<i64>,
    owner_email: Option<String>,
    owner_preferences: Option<serde_json::Value>,
    account_service: Option<String>,
    attachment_id: Option<i64>,
    blob_service: Option<String>,
}

#[derive(Default)]
pub(crate) struct Avatar {
    pub key: Option<&'static str>,
    pub attached: bool,
    pub gravatar_url: Option<String>,
}

impl Portrait {
    fn current(&self) -> Expr {
        let mut query = person::Entity::find_by_id(self.person.id)
            .select_only()
            .column(person::Column::Id)
            .filter(person::Column::AvatarSource.eq(self.person.avatar_source))
            .filter(person::Column::AvatarKey.eq(self.person.avatar_key))
            .filter(person::Column::Email.eq(self.person.email.as_deref()))
            .filter(account::Column::Id.eq(self.owner_id))
            .filter(account::Column::Email.eq(self.owner_email.as_deref()));
        QueryTrait::query(&mut query).join(
            JoinType::LeftJoin,
            account::Entity,
            Expr::col(account::Column::PersonId.as_column_ref())
                .equals(person::Column::Id.as_column_ref()),
        );
        let source = Source::from_code(self.person.avatar_source);
        if let Some(owner_id) = self.owner_id
            && source.shows_photo()
        {
            let photo = Query::select()
                .column("account_id")
                .from("account_avatars")
                .and_where(Expr::col("account_id").eq(owner_id))
                .to_owned();
            query = query.filter(Expr::exists(photo).eq(self.account_service.is_some()));
        }
        if source.can_show_gravatar(self.account_service.is_some())
            && let Some(preferences) = self.owner_preferences.as_ref()
            && gravatar::enabled(preferences)
        {
            query = query.filter(
                Expr::col(account::Column::Preferences.as_column_ref())
                    .get_json_field("gravatar_enabled")
                    .eq(Expr::val(preferences["gravatar_enabled"].clone())),
            );
        }
        Expr::exists(query.into_query())
    }

    fn avatar(&self, current: bool) -> Result<Avatar, OperationError> {
        if !current {
            return Ok(Avatar::default());
        }
        let source = Source::from_code(self.person.avatar_source);
        let service = if !source.shows_photo() {
            None
        } else if self.owner_id.is_some() {
            self.account_service.as_deref()
        } else if self.attachment_id.is_some() {
            Some(
                self.blob_service
                    .as_deref()
                    .ok_or_else(|| OperationError::unavailable("invariant"))?,
            )
        } else {
            None
        };
        if let Some(service) = service {
            avatar::require_supported_service(service)?;
        }
        let attached = service.is_some();
        let gravatar_url = if source.can_show_gravatar(attached) {
            self.gravatar_url()
        } else {
            None
        };
        Ok(Avatar {
            key: builtin_avatar::key(self.person.avatar_key),
            attached,
            gravatar_url,
        })
    }

    fn gravatar_url(&self) -> Option<String> {
        if !gravatar::enabled(self.owner_preferences.as_ref()?) {
            return None;
        }
        gravatar::image_url(
            self.person
                .email
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or(self.owner_email.as_deref()?),
        )
    }
}

pub(crate) struct EpisodePortraits {
    rows: Vec<Portrait>,
    subject_id: i64,
}

impl EpisodePortraits {
    pub(crate) fn current(&self, person_id: PersonId) -> Expr {
        self.rows
            .iter()
            .find(|row| row.person.id == person_id.get())
            .map_or_else(|| Expr::val(false), Portrait::current)
    }

    pub(crate) fn resolve(
        self,
        account: account::Model,
        actor_current: bool,
        subject_current: bool,
    ) -> Result<(ShellIdentity, person::Model, Avatar), OperationError> {
        let actor = self
            .rows
            .iter()
            .find(|row| row.person.id == account.person_id && row.owner_id == Some(account.id));
        let actor_avatar = actor
            .map(|row| row.avatar(actor_current))
            .transpose()?
            .unwrap_or_default();
        let person_name = actor.map(|row| row.person.name.clone());
        let subject = self
            .rows
            .into_iter()
            .find(|row| row.person.id == self.subject_id)
            .ok_or(OperationError::Forbidden)?;
        let subject_avatar = subject.avatar(subject_current)?;
        let shell = ShellIdentity {
            account,
            person_name,
            avatar_key: actor_avatar.key,
            avatar_attached: actor_avatar.attached,
            gravatar_url: actor_avatar.gravatar_url,
        };
        Ok((shell, subject.person, subject_avatar))
    }
}

pub(crate) async fn episode_portraits(
    tenant: &TenantTransaction,
    subject_id: i64,
) -> Result<EpisodePortraits, OperationError> {
    let member = tenant.membership();
    let avatars = Alias::new("account_avatars");
    let mut query = person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.is_in([member.person_id, subject_id]))
        .column_as(account::Column::Id, "owner_id")
        .column_as(account::Column::Email, "owner_email")
        .column_as(account::Column::Preferences, "owner_preferences")
        .expr_as(
            Expr::col((avatars.clone(), Alias::new("service_name"))),
            "account_service",
        )
        .column_as(attachment::Column::Id, "attachment_id")
        .column_as(blob::Column::ServiceName, "blob_service");
    QueryTrait::query(&mut query)
        .join(
            JoinType::LeftJoin,
            account::Entity,
            Expr::col(account::Column::PersonId.as_column_ref())
                .equals(person::Column::Id.as_column_ref()),
        )
        .join(
            JoinType::LeftJoin,
            avatars.clone(),
            Expr::col((avatars, Alias::new("account_id")))
                .equals(account::Column::Id.as_column_ref()),
        )
        .join(
            JoinType::LeftJoin,
            attachment::Entity,
            Condition::all()
                .add(account::Column::Id.is_null())
                .add(attachment::Column::HouseholdId.eq(tenant.scope().household_id))
                .add(attachment::Column::RecordType.eq("Person"))
                .add(attachment::Column::Name.eq("avatar"))
                .add(
                    Expr::col(attachment::Column::RecordId.as_column_ref())
                        .equals(person::Column::Id.as_column_ref()),
                ),
        )
        .join(
            JoinType::LeftJoin,
            blob::Entity,
            Expr::col(blob::Column::Id.as_column_ref())
                .equals(attachment::Column::BlobId.as_column_ref()),
        );
    let mut rows = query
        .into_model::<Portrait>()
        .all(tenant.transaction())
        .await?;
    rows.retain(|row| {
        authorization::participating_person_access(member, &row.person, PersonAccess::View)
    });
    Ok(EpisodePortraits { rows, subject_id })
}
