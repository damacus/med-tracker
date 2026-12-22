use super::{
    Actor, AuthenticationError, BrowserHousehold, BrowserPrincipal, DatabaseConnection,
    DatabaseTransaction, HouseholdScope, Identity, Session, SessionPgPool, TenantTransaction,
    bind_identity, lock_identity_session, transaction,
};
use crate::models::{
    access::{self, PersonAccess, person_queries},
    authorization,
    care::guardian_declarations,
    entities::{
        account, account_lockout, health_event, household, identity_session, membership,
        platform_admin,
    },
    errors::OperationError,
    identity::{resource::operation_error, time_zone},
    ids::{HouseholdId, MembershipId, PersonId},
    platform,
    profile::shell_identity::{self, ShellIdentity},
};
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, FromQueryResult, QueryFilter, QueryOrder, QuerySelect,
    QueryTrait,
    sea_query::{Expr, ExprTrait, Func, JoinType},
};

pub(crate) struct EpisodePage {
    pub principal: BrowserPrincipal,
    pub tenant: TenantTransaction,
    pub households: Vec<BrowserHousehold>,
    pub active_household: Option<BrowserHousehold>,
    pub system_administrator: bool,
    binding: Binding,
}

pub(crate) struct EpisodePresentation {
    pub shell_identity: ShellIdentity,
    pub avatar_key: Option<&'static str>,
    pub avatar_attached: bool,
    pub gravatar_url: Option<String>,
    pub can_record: bool,
    pub can_manage: bool,
    pub can_manage_household: bool,
    pub ai_allowed: bool,
}

#[derive(FromQueryResult)]
struct RosterRow {
    #[sea_orm(nested)]
    account: account::Model,
    session_id: i64,
    active_household_id: Option<i64>,
    #[sea_orm(nested(prefix = "household_"))]
    household: Option<BrowserHousehold>,
    member_id: Option<i64>,
    role: Option<String>,
    permissions_version: Option<i32>,
    disclosure_allowed: bool,
    ai_allowed: Option<bool>,
    #[sea_orm(nested)]
    avatars: AvatarStatus,
}

#[derive(FromQueryResult)]
struct AvatarStatus {
    actor_current: bool,
    subject_current: bool,
}

struct Release<'a> {
    guardian: &'a EpisodeGuardian<'a>,
    actor_current: Expr,
    subject_current: Expr,
}

#[derive(FromQueryResult)]
struct GuardedRow {
    #[sea_orm(nested)]
    roster: RosterRow,
    #[sea_orm(nested)]
    eligibility: Option<guardian_declarations::GuardianEligibility>,
}

#[derive(PartialEq)]
struct Binding {
    session_id: i64,
    selected_id: Option<HouseholdId>,
    person_id: PersonId,
    household_id: HouseholdId,
    slug: String,
    member_id: MembershipId,
    role: String,
    permissions_version: i32,
}

struct Roster {
    account: account::Model,
    households: Vec<BrowserHousehold>,
    binding: Binding,
    ai_allowed: bool,
    avatars: AvatarStatus,
    eligibility: Option<guardian_declarations::GuardianEligibility>,
}

async fn roster(
    db: &DatabaseTransaction,
    identity: &Identity,
    slug: &str,
    release: Option<Release<'_>>,
) -> Result<Roster, OperationError> {
    let (release, actor_current, subject_current) = match release {
        Some(check) => (
            Some(check.guardian),
            check.actor_current,
            check.subject_current,
        ),
        None => (None, Expr::val(false), Expr::val(false)),
    };
    let disclosure = release.map_or_else(|| Expr::val(true), EpisodeGuardian::disclosure);
    let ai_allowed = release.map_or_else(
        || Expr::val(false),
        |guardian| {
            household::Column::Id
                .eq(guardian.page.tenant.scope().household_id)
                .and(household::Column::SubscriptionPlan.eq("family_plus"))
                .and(household::Column::AiSuggestionsEnabled.eq(true))
        },
    );
    let lockout = account_lockout::Entity::find_by_id(identity.account_id)
        .select_only()
        .column(account_lockout::Column::AccountId)
        .filter(account_lockout::Column::Deadline.gt(chrono::Utc::now().naive_utc()))
        .into_query();
    let mut query = account::Entity::find_by_id(identity.account_id)
        .column_as(identity_session::Column::Id, "session_id")
        .column(identity_session::Column::ActiveHouseholdId)
        .column_as(household::Column::Id, "household_id")
        .column_as(household::Column::Name, "household_name")
        .column_as(household::Column::Slug, "household_slug")
        .column_as(membership::Column::Id, "member_id")
        .column(membership::Column::Role)
        .column(membership::Column::PermissionsVersion)
        .expr_as(disclosure, "disclosure_allowed")
        .expr_as(ai_allowed, "ai_allowed")
        .expr_as(actor_current, "actor_current")
        .expr_as(subject_current, "subject_current")
        .filter(account::Column::Active.eq(true))
        .filter(account::Column::Status.eq(2))
        .filter(Expr::not_exists(lockout))
        .filter(identity_session::Column::Token.eq(identity.registry_key.as_str()))
        .filter(identity_session::Column::Active.eq(true))
        .filter(identity_session::Column::ClinicalSessionPurpose.eq("authenticated"))
        .filter(
            Expr::col(identity_session::Column::ExpiresAt.as_column_ref())
                .gt(Func::cust("clock_timestamp")),
        )
        .order_by_asc(household::Column::Name)
        .order_by_asc(household::Column::Id);
    QueryTrait::query(&mut query)
        .join(
            JoinType::InnerJoin,
            identity_session::Entity,
            Expr::col(identity_session::Column::UserId.as_column_ref())
                .equals(account::Column::Id.as_column_ref()),
        )
        .join(
            JoinType::LeftJoin,
            membership::Entity,
            Condition::all()
                .add(
                    Expr::col(membership::Column::PersonId.as_column_ref())
                        .equals(account::Column::PersonId.as_column_ref()),
                )
                .add(membership::Column::Status.eq("active"))
                .add(membership::Column::RevokedAt.is_null()),
        )
        .join(
            JoinType::LeftJoin,
            household::Entity,
            Condition::all()
                .add(
                    Expr::col(household::Column::Id.as_column_ref())
                        .equals(membership::Column::HouseholdId.as_column_ref()),
                )
                .add(household::Column::Status.eq("active"))
                .add(household::Column::LifecycleState.eq("active")),
        );
    let rows = if let Some(guardian) = release
        && let Some(locked) = &guardian.locked
    {
        locked.project_eligibility(QueryTrait::query(&mut query), guardian.subject_id);
        query.into_model::<GuardedRow>().all(db).await?
    } else {
        query
            .into_model::<RosterRow>()
            .all(db)
            .await?
            .into_iter()
            .map(|roster| GuardedRow {
                roster,
                eligibility: None,
            })
            .collect()
    };
    if rows.is_empty() {
        return Err(OperationError::Unauthenticated);
    }
    let mut households = Vec::with_capacity(rows.len());
    let mut route = None;
    for GuardedRow {
        roster: row,
        eligibility,
    } in rows
    {
        if !row.disclosure_allowed {
            return Err(OperationError::Forbidden);
        }
        let Some(household) = row.household else {
            continue;
        };
        if household.slug == slug {
            let binding = Binding {
                session_id: row.session_id,
                selected_id: row.active_household_id.map(HouseholdId::from_database),
                person_id: PersonId::from_database(row.account.person_id),
                household_id: HouseholdId::from_database(household.id),
                slug: household.slug.clone(),
                member_id: MembershipId::from_database(
                    row.member_id.ok_or(OperationError::Forbidden)?,
                ),
                role: row.role.ok_or(OperationError::Forbidden)?,
                permissions_version: row.permissions_version.ok_or(OperationError::Forbidden)?,
            };
            route = Some((
                row.account,
                binding,
                row.ai_allowed == Some(true),
                row.avatars,
                eligibility,
            ));
        }
        households.push(household);
    }
    let (account, binding, ai_allowed, avatars, eligibility) =
        route.ok_or(OperationError::Forbidden)?;
    Ok(Roster {
        account,
        households,
        binding,
        ai_allowed,
        avatars,
        eligibility,
    })
}

async fn platform_navigation(
    db: &DatabaseConnection,
    account_id: i64,
) -> Result<bool, OperationError> {
    let tx = platform::begin(db).await?;
    match platform::episode_layout_administrator(&tx, account_id).await {
        Ok(_) => {
            tx.commit().await?;
            Ok(true)
        }
        Err(OperationError::Forbidden | OperationError::Unauthenticated) => {
            tx.rollback().await?;
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

impl EpisodePage {
    async fn recheck(&self, release: Option<Release<'_>>) -> Result<Roster, OperationError> {
        let current = roster(
            self.tenant.transaction(),
            &self.principal.identity,
            &self.binding.slug,
            release,
        )
        .await?;
        let member = self.tenant.membership();
        if !authorization::ready()
            || self.tenant.scope().actor.account_id != current.account.id
            || self.tenant.scope().household_id != current.binding.household_id.get()
            || member.id != current.binding.member_id.get()
            || member.person_id != current.binding.person_id.get()
            || member.role != current.binding.role
            || member.permissions_version != current.binding.permissions_version
            || self.binding != current.binding
            || self.households != current.households
        {
            return Err(OperationError::Forbidden);
        }
        Ok(current)
    }
}

pub(crate) async fn begin_episode_page(
    db: &DatabaseConnection,
    session: &Session<SessionPgPool>,
    slug: &str,
    request_id: String,
    settings: Option<&serde_json::Value>,
) -> Result<EpisodePage, AuthenticationError> {
    let identity = session
        .get::<Identity>("identity")
        .ok_or(AuthenticationError::Unauthenticated)?;
    let lookup = transaction(db).await?;
    bind_identity(&lookup, &identity).await?;
    lock_identity_session(&lookup, &identity).await?;
    let actor = roster(&lookup, &identity, slug, None)
        .await
        .map_err(operation_error)?;
    lookup
        .commit()
        .await
        .map_err(|error| operation_error(error.into()))?;
    let principal =
        BrowserPrincipal::from_preferences(identity, &actor.account.preferences, settings)?;
    let account_id = principal.account_id();
    let system_administrator = platform_navigation(db, account_id)
        .await
        .map_err(operation_error)?;
    let scope = HouseholdScope {
        actor: Actor { account_id },
        household_id: actor.binding.household_id.get(),
        request_id,
    };
    let tenant = access::begin_browser_read(db, &scope, settings)
        .await
        .map_err(operation_error)?;
    let active_household = actor
        .households
        .iter()
        .find(|household| Some(household.id) == actor.binding.selected_id.map(HouseholdId::get))
        .cloned();
    let mut page = EpisodePage {
        principal,
        tenant,
        households: actor.households,
        active_household,
        system_administrator,
        binding: actor.binding,
    };
    let checked = async {
        lock_identity_session(page.tenant.transaction(), &page.principal.identity).await?;
        let current = page.recheck(None).await.map_err(operation_error)?;
        time_zone::preferred(&current.account.preferences, settings)
    }
    .await;
    match checked {
        Ok(zone) => {
            page.principal.time_zone = zone;
            Ok(page)
        }
        Err(error) => {
            page.tenant.rollback().await.map_err(operation_error)?;
            Err(error)
        }
    }
}

pub(crate) struct EpisodeGuardian<'a> {
    page: &'a EpisodePage,
    subject_id: i64,
    event_id: i64,
    locked: Option<guardian_declarations::LockedDeclarations<'a>>,
}

pub(crate) async fn episode_guardian(
    page: &EpisodePage,
    subject_id: i64,
    event_id: i64,
) -> Result<EpisodeGuardian<'_>, OperationError> {
    let tenant = &page.tenant;
    let locked = if tenant.membership().person_id == subject_id {
        None
    } else {
        let locked = guardian_declarations::lock_declarations(tenant).await?;
        page.recheck(None).await?;
        Some(locked)
    };
    Ok(EpisodeGuardian {
        page,
        subject_id,
        event_id,
        locked,
    })
}

impl EpisodeGuardian<'_> {
    fn disclosure(&self) -> Expr {
        let scope = self.page.tenant.scope();
        let participants = person_queries::household_people(scope)
            .select_only()
            .column(crate::models::entities::person::Column::Id)
            .into_query();
        let event = health_event::Entity::find_by_id(self.event_id)
            .in_tenant(scope.household_id)
            .select_only()
            .column(health_event::Column::Id)
            .filter(health_event::Column::PersonId.eq(self.subject_id))
            .filter(health_event::Column::PersonId.in_subquery(participants))
            .into_query();
        let active_admin = platform_admin::Entity::find()
            .select_only()
            .column(platform_admin::Column::Id)
            .filter(platform_admin::Column::AccountId.eq(scope.actor.account_id))
            .filter(platform_admin::Column::Status.eq("active"))
            .into_query();
        Expr::exists(event).and(Expr::exists(active_admin).eq(self.page.system_administrator))
    }
}

pub(crate) async fn finish_episode_page(
    guardian: EpisodeGuardian<'_>,
) -> Result<EpisodePresentation, OperationError> {
    let page = guardian.page;
    let tenant = &page.tenant;
    let portraits = shell_identity::episode_portraits(tenant, guardian.subject_id).await?;
    let subject_id = PersonId::from_database(guardian.subject_id);
    let same_person = page.binding.person_id == subject_id;
    let current = page
        .recheck(Some(Release {
            guardian: &guardian,
            actor_current: portraits.current(page.binding.person_id),
            subject_current: if same_person {
                Expr::val(false)
            } else {
                portraits.current(subject_id)
            },
        }))
        .await?;
    let member = tenant.membership();
    let eligible = match current.eligibility {
        Some(facts) => facts.allows_management(&current.account, tenant.settings())?,
        None => false,
    };
    let subject_current = if same_person {
        current.avatars.actor_current
    } else {
        current.avatars.subject_current
    };
    let (shell_identity, subject, avatar) = portraits.resolve(
        current.account,
        current.avatars.actor_current,
        subject_current,
    )?;
    let can_record =
        authorization::participating_person_access(member, &subject, PersonAccess::Record);
    let can_manage = authorization::own_person_manage(member, &subject) || eligible;
    Ok(EpisodePresentation {
        shell_identity,
        avatar_key: avatar.key,
        avatar_attached: avatar.attached,
        gravatar_url: avatar.gravatar_url,
        can_record,
        can_manage,
        can_manage_household: access::can_manage_household(tenant),
        ai_allowed: current.ai_allowed,
    })
}
