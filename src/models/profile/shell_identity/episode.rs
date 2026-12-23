use super::{ShellIdentity, Source, avatar, builtin_avatar, gravatar};
use crate::models::{
    access::{PersonAccess, TenantTransaction, person_queries},
    authorization,
    care::person_selector::{PersonOption, initials},
    entities::{
        account, active_storage_attachment as attachment, active_storage_blob as blob, person,
    },
    errors::OperationError,
    ids::PersonId,
};
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, FromQueryResult, QueryFilter, QueryOrder, QuerySelect,
    QueryTrait, Select,
    sea_query::{
        Alias, Asterisk, Expr, ExprTrait, Func, JoinType, Query,
        extension::postgres::{PgExpr, PgFunc},
    },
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
    let mut rows = portrait_query(tenant)
        .filter(person::Column::Id.is_in([member.person_id, subject_id]))
        .into_model::<Portrait>()
        .all(tenant.transaction())
        .await?;
    rows.retain(|row| {
        authorization::participating_person_access(member, &row.person, PersonAccess::View)
    });
    Ok(EpisodePortraits { rows, subject_id })
}

fn portrait_query(tenant: &TenantTransaction) -> Select<person::Entity> {
    let avatars = Alias::new("account_avatars");
    let query = person_queries::household_people(tenant.scope())
        .column_as(account::Column::Id, "owner_id")
        .column_as(account::Column::Email, "owner_email")
        .column_as(account::Column::Preferences, "owner_preferences")
        .expr_as(
            Expr::col((avatars.clone(), Alias::new("service_name"))),
            "account_service",
        )
        .column_as(attachment::Column::Id, "attachment_id")
        .column_as(blob::Column::ServiceName, "blob_service");
    join_portrait(tenant, query)
}

pub(crate) fn join_portrait(
    tenant: &TenantTransaction,
    mut query: Select<person::Entity>,
) -> Select<person::Entity> {
    let avatars = Alias::new("account_avatars");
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
    query
}

pub(crate) struct ParticipantPortraits {
    pub people: Vec<person::Model>,
    pub options: Vec<PersonOption>,
    pub current_gravatars: Expr,
}

pub(crate) async fn participant_portraits(
    tenant: &TenantTransaction,
) -> Result<ParticipantPortraits, OperationError> {
    let query = portrait_query(tenant).order_by_asc(person::Column::Name);
    load_portraits(tenant, query).await
}

pub(crate) async fn page_portraits(
    tenant: &TenantTransaction,
    ids: &[i64],
) -> Result<ParticipantPortraits, OperationError> {
    let actor = tenant.membership().person_id;
    let query = portrait_query(tenant)
        .filter(person::Column::Id.is_in(ids.iter().copied().chain([actor])))
        .order_by_asc(person::Column::Id);
    load_portraits(tenant, query).await
}

async fn load_portraits(
    tenant: &TenantTransaction,
    query: Select<person::Entity>,
) -> Result<ParticipantPortraits, OperationError> {
    let member = tenant.membership();
    let rows = query
        .into_model::<Portrait>()
        .all(tenant.transaction())
        .await?;
    let mut seen = std::collections::HashSet::with_capacity(rows.len());
    let mut people = Vec::with_capacity(rows.len());
    let mut options = Vec::with_capacity(rows.len());
    let mut candidates = Vec::new();
    for row in rows {
        let person = &row.person;
        if !seen.insert(person.id) {
            continue;
        }
        if !authorization::participating_person_access(member, person, PersonAccess::View) {
            return Err(OperationError::Forbidden);
        }
        if person.id == member.person_id && row.owner_id != Some(tenant.scope().actor.account_id) {
            return Err(OperationError::Forbidden);
        }
        let source = Source::from_code(person.avatar_source);
        let attached =
            source.shows_photo() && (row.account_service.is_some() || row.attachment_id.is_some());
        if person.id == member.person_id
            && attached
            && let Some(service) = &row.account_service
        {
            avatar::require_supported_service(service)?;
        }
        let gravatar_url = source
            .can_show_gravatar(attached)
            .then(|| row.gravatar_url())
            .flatten();
        if gravatar_url.is_some()
            && let (Some(owner), Some(email), Some(preferences)) =
                (row.owner_id, row.owner_email, row.owner_preferences)
        {
            candidates.push((
                person.id,
                person.avatar_source,
                person.email.as_deref().unwrap_or_default().to_owned(),
                owner,
                email,
                preferences["gravatar_enabled"].clone(),
            ));
        }
        options.push(PersonOption {
            id: PersonId::from_database(person.id),
            name: person.name.clone(),
            initials: initials(&person.name),
            avatar_key: builtin_avatar::key(person.avatar_key),
            avatar: attached,
            gravatar_url,
        });
        people.push(row.person);
    }
    let current_gravatars = if candidates.is_empty() {
        Expr::val(Option::<Vec<i64>>::None)
    } else {
        let photo = Query::select()
            .column("account_id")
            .from("account_avatars")
            .and_where(
                Expr::col(("account_avatars", "account_id"))
                    .equals(account::Column::Id.as_column_ref()),
            )
            .to_owned();
        let current = person_queries::household_people(tenant.scope())
            .inner_join(account::Entity)
            .select_only()
            .expr(PgFunc::array_agg(Expr::col(
                person::Column::Id.as_column_ref(),
            )))
            .filter(
                Expr::tuple([
                    Expr::col(person::Column::Id.as_column_ref()),
                    Expr::col(person::Column::AvatarSource.as_column_ref()),
                    Expr::expr(Func::if_null(
                        Expr::col(person::Column::Email.as_column_ref()),
                        Expr::val(""),
                    )),
                    Expr::col(account::Column::Id.as_column_ref()),
                    Expr::col(account::Column::Email.as_column_ref()),
                    Expr::col(account::Column::Preferences.as_column_ref())
                        .get_json_field("gravatar_enabled"),
                ])
                .in_subquery(
                    Query::select()
                        .column(Asterisk)
                        .from_values(candidates, "depicted")
                        .to_owned(),
                ),
            )
            .filter(
                person::Column::AvatarSource
                    .eq(Source::Gravatar as i32)
                    .or(Expr::not_exists(photo)),
            )
            .into_query();
        Expr::SubQuery(None, Box::new(current.into()))
    };
    Ok(ParticipantPortraits {
        people,
        options,
        current_gravatars,
    })
}
