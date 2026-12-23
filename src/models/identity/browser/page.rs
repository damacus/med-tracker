use super::{
    Actor, AuthenticationError, BrowserHousehold, BrowserPrincipal, DatabaseConnection,
    DatabaseTransaction, HouseholdScope, Identity, Session, SessionPgPool, TenantTransaction,
    bind_identity, lock_identity_session, transaction,
};
use crate::models::{
    access, authorization,
    entities::{account, account_lockout, household, identity_session, membership, platform_admin},
    errors::OperationError,
    identity::{resource::operation_error, time_zone},
    ids::{HouseholdId, MembershipId, PersonId},
    platform,
    profile::shell_identity::{self, ShellIdentity},
};
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, FromQueryResult, QueryFilter, QueryOrder, QuerySelect,
    QueryTrait, Select,
    sea_query::{Expr, ExprTrait, Func, JoinType, SelectStatement},
};

pub(super) mod episode;

pub(crate) struct BrowserPage {
    pub principal: BrowserPrincipal,
    pub tenant: TenantTransaction,
    pub households: Vec<BrowserHousehold>,
    pub active_household: Option<BrowserHousehold>,
    pub system_administrator: bool,
    binding: Binding,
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
}

#[derive(FromQueryResult)]
struct DisclosureRow<F: FromQueryResult> {
    #[sea_orm(nested)]
    roster: RosterRow,
    #[sea_orm(nested)]
    facts: F,
}

#[derive(FromQueryResult)]
struct GravatarConsent {
    current_gravatars: Option<Vec<i64>>,
}

#[derive(Clone, PartialEq)]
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
}

fn roster_query(identity: &Identity, disclosure: Expr) -> Select<account::Entity> {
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
    query
}

async fn roster(
    db: &DatabaseTransaction,
    identity: &Identity,
    slug: &str,
    disclosure: Expr,
) -> Result<Roster, OperationError> {
    let rows = roster_query(identity, disclosure)
        .into_model::<RosterRow>()
        .all(db)
        .await?;
    let (roster, ()) = select_household(slug, rows.into_iter().map(|row| (row, ())))?;
    Ok(roster)
}

fn select_household<F>(
    slug: &str,
    rows: impl ExactSizeIterator<Item = (RosterRow, F)>,
) -> Result<(Roster, F), OperationError> {
    if rows.len() == 0 {
        return Err(OperationError::Unauthenticated);
    }
    let mut households = Vec::with_capacity(rows.len());
    let mut route = None;
    for (row, facts) in rows {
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
            route = Some((row.account, binding, facts));
        }
        households.push(household);
    }
    let (account, binding, facts) = route.ok_or(OperationError::Forbidden)?;
    Ok((
        Roster {
            account,
            households,
            binding,
        },
        facts,
    ))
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

#[derive(Clone)]
pub(crate) struct HistoryBinding {
    binding: Binding,
    disclosure: Expr,
    destination: Option<(HouseholdScope, i64)>,
}

impl HistoryBinding {
    pub(crate) async fn verify(
        &self,
        principal: &BrowserPrincipal,
        transaction: &DatabaseTransaction,
        households: &[BrowserHousehold],
    ) -> Result<(), OperationError> {
        if let Some((scope, subject)) = &self.destination {
            access::verify_history_destination(transaction, scope, *subject).await?;
        }
        let current = roster(
            transaction,
            &principal.identity,
            &self.binding.slug,
            self.disclosure.clone(),
        )
        .await?;
        if current.binding != self.binding
            || current.households != households
            || !authorization::ready()
        {
            return Err(OperationError::Forbidden);
        }
        Ok(())
    }
}

impl BrowserPage {
    pub(crate) async fn history_layout(
        &self,
        health_subject: Option<i64>,
    ) -> Result<(ShellIdentity, HistoryBinding), OperationError> {
        let mut portraits = shell_identity::page_portraits(&self.tenant, &[]).await?;
        let actor = self.tenant.membership().person_id;
        if !portraits.people.iter().any(|person| person.id == actor) {
            return Err(OperationError::Forbidden);
        }
        let (account, approved) = self
            .finish_read(Expr::val(true), portraits.current_gravatars.clone())
            .await?;
        let identity = ShellIdentity::from_options(account, &mut portraits.options, approved);
        let active_admin = platform_admin::Entity::find()
            .select_only()
            .column(platform_admin::Column::Id)
            .filter(platform_admin::Column::AccountId.eq(self.tenant.scope().actor.account_id))
            .filter(platform_admin::Column::Status.eq("active"))
            .into_query();
        let mut disclosure = Expr::exists(active_admin).eq(self.system_administrator);
        if identity.gravatar_url.is_some() {
            disclosure = disclosure.and(portraits.current_gravatars.is_not_null());
        }
        Ok((
            identity,
            HistoryBinding {
                binding: self.binding.clone(),
                disclosure,
                destination: health_subject
                    .filter(|id| *id != actor)
                    .map(|id| (self.tenant.scope().clone(), id)),
            },
        ))
    }

    pub(crate) async fn recheck(&self) -> Result<account::Model, OperationError> {
        let current = roster(
            self.tenant.transaction(),
            &self.principal.identity,
            &self.binding.slug,
            Expr::val(true),
        )
        .await?;
        self.verify(current)
    }

    fn verify(&self, current: Roster) -> Result<account::Model, OperationError> {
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
        Ok(current.account)
    }

    pub(crate) async fn finish_with<F: FromQueryResult>(
        &self,
        disclosure: Expr,
        project: impl FnOnce(&mut SelectStatement),
    ) -> Result<(account::Model, F), OperationError> {
        let active_admin = platform_admin::Entity::find()
            .select_only()
            .column(platform_admin::Column::Id)
            .filter(platform_admin::Column::AccountId.eq(self.tenant.scope().actor.account_id))
            .filter(platform_admin::Column::Status.eq("active"))
            .into_query();
        let allowed = disclosure.and(Expr::exists(active_admin).eq(self.system_administrator));
        let mut query = roster_query(&self.principal.identity, allowed);
        project(QueryTrait::query(&mut query));
        let rows = query
            .into_model::<DisclosureRow<F>>()
            .all(self.tenant.transaction())
            .await?;
        let (current, facts) = select_household(
            &self.binding.slug,
            rows.into_iter().map(|row| (row.roster, row.facts)),
        )?;
        Ok((self.verify(current)?, facts))
    }

    pub(crate) async fn finish_query(&self, disclosure: Expr) -> Result<(), OperationError> {
        let current = roster(
            self.tenant.transaction(),
            &self.principal.identity,
            &self.binding.slug,
            disclosure,
        )
        .await?;
        self.verify(current)?;
        Ok(())
    }

    pub(crate) async fn finish_layout(&self) -> Result<ShellIdentity, OperationError> {
        self.finish_actor(Expr::val(true)).await
    }

    pub(crate) async fn finish_actor(
        &self,
        disclosure: Expr,
    ) -> Result<ShellIdentity, OperationError> {
        let mut portraits = shell_identity::page_portraits(&self.tenant, &[]).await?;
        portraits
            .people
            .pop()
            .filter(|row| row.id == self.tenant.membership().person_id)
            .ok_or(OperationError::Forbidden)?;
        let (account, approved) = self
            .finish_read(disclosure, portraits.current_gravatars)
            .await?;
        Ok(ShellIdentity::from_options(
            account,
            &mut portraits.options,
            approved,
        ))
    }

    pub(crate) async fn finish_read(
        &self,
        disclosure: Expr,
        current_gravatars: Expr,
    ) -> Result<(account::Model, Option<Vec<i64>>), OperationError> {
        let (account, consent) = self
            .finish_with::<GravatarConsent>(disclosure, |query| {
                query.expr_as(current_gravatars, "current_gravatars");
            })
            .await?;
        Ok((account, consent.current_gravatars))
    }
}

pub(crate) struct PlatformWorkspace {
    pub principal: BrowserPrincipal,
    pub households: Vec<BrowserHousehold>,
    pub active_id: Option<i64>,
}

impl BrowserPrincipal {
    pub(super) fn household_disclosure(&self, tenant: &TenantTransaction, slug: &str) -> Expr {
        let member = tenant.membership();
        let current = membership::Entity::find_by_id(member.id)
            .select_only()
            .column(membership::Column::Id)
            .filter(membership::Column::PersonId.eq(member.person_id))
            .filter(membership::Column::HouseholdId.eq(tenant.scope().household_id))
            .filter(membership::Column::Role.eq(member.role.as_str()))
            .filter(membership::Column::PermissionsVersion.eq(member.permissions_version))
            .filter(membership::Column::Status.eq("active"))
            .filter(membership::Column::RevokedAt.is_null())
            .into_query();
        let open = household::Entity::find_by_id(tenant.scope().household_id)
            .select_only()
            .column(household::Column::Id)
            .filter(household::Column::Slug.eq(slug))
            .filter(household::Column::Status.eq("active"))
            .filter(household::Column::LifecycleState.eq("active"))
            .into_query();
        account::Column::Id
            .eq(self.account_id())
            .and(account::Column::PersonId.eq(member.person_id))
            .and(Expr::exists(current))
            .and(Expr::exists(open))
    }
}

impl PlatformWorkspace {
    pub(crate) fn card_disclosure(&self, tenant: &TenantTransaction, slug: &str) -> Expr {
        self.principal.household_disclosure(tenant, slug)
    }

    pub(crate) async fn finish_overview(
        &self,
        db: &DatabaseConnection,
        disclosure: Expr,
    ) -> Result<(), OperationError> {
        let lookup = platform::begin(db).await?;
        let account_id = self.principal.account_id();
        platform::account_scope(&lookup, account_id).await?;
        lock_identity_session(&lookup, &self.principal.identity)
            .await
            .map_err(|error| match error {
                AuthenticationError::Unavailable => OperationError::Unavailable,
                _ => OperationError::Unauthenticated,
            })?;
        let live = identity_session::Entity::find()
            .select_only()
            .column(identity_session::Column::Id)
            .filter(identity_session::Column::UserId.eq(account_id))
            .filter(identity_session::Column::Token.eq(self.principal.session_token()))
            .filter(identity_session::Column::Active.eq(true))
            .filter(identity_session::Column::ClinicalSessionPurpose.eq("authenticated"))
            .filter(
                Expr::col(identity_session::Column::ExpiresAt.as_column_ref())
                    .gt(Func::cust("clock_timestamp")),
            )
            .into_query();
        platform::check_overview(&lookup, account_id, disclosure.and(Expr::exists(live))).await?;
        lookup.commit().await?;
        Ok(())
    }

    pub(crate) async fn card_tenant(
        &self,
        db: &DatabaseConnection,
        household_id: i64,
        request_id: String,
        settings: Option<&serde_json::Value>,
    ) -> Result<TenantTransaction, OperationError> {
        let scope = HouseholdScope {
            actor: Actor {
                account_id: self.principal.account_id(),
            },
            household_id,
            request_id,
        };
        let tenant = access::begin_browser_read(db, &scope, settings).await?;
        if lock_identity_session(tenant.transaction(), &self.principal.identity)
            .await
            .is_err()
        {
            tenant.rollback().await?;
            return Err(OperationError::Unavailable);
        }
        Ok(tenant)
    }
}

pub(crate) async fn platform_workspace(
    db: &DatabaseConnection,
    session: &Session<SessionPgPool>,
    settings: Option<&serde_json::Value>,
) -> Result<PlatformWorkspace, AuthenticationError> {
    let identity = session
        .get::<Identity>("identity")
        .ok_or(AuthenticationError::Unauthenticated)?;
    let lookup = transaction(db).await?;
    bind_identity(&lookup, &identity).await?;
    lock_identity_session(&lookup, &identity).await?;
    let rows = roster_query(&identity, Expr::val(true))
        .into_model::<RosterRow>()
        .all(&lookup)
        .await
        .map_err(super::unavailable)?;
    let actor = rows.first().ok_or(AuthenticationError::Unauthenticated)?;
    let principal =
        BrowserPrincipal::from_preferences(identity, &actor.account.preferences, settings)?;
    let active_id = actor.active_household_id;
    lookup.commit().await.map_err(super::unavailable)?;
    Ok(PlatformWorkspace {
        principal,
        households: rows.into_iter().filter_map(|row| row.household).collect(),
        active_id,
    })
}

pub(crate) async fn begin_browser_page(
    db: &DatabaseConnection,
    session: &Session<SessionPgPool>,
    slug: &str,
    request_id: String,
    settings: Option<&serde_json::Value>,
) -> Result<BrowserPage, AuthenticationError> {
    let identity = session
        .get::<Identity>("identity")
        .ok_or(AuthenticationError::Unauthenticated)?;
    let lookup = transaction(db).await?;
    bind_identity(&lookup, &identity).await?;
    lock_identity_session(&lookup, &identity).await?;
    let actor = roster(&lookup, &identity, slug, Expr::val(true))
        .await
        .map_err(operation_error)?;
    lookup
        .commit()
        .await
        .map_err(|error| operation_error(error.into()))?;
    admit_page(db, identity, actor, request_id, settings).await
}

pub(crate) async fn begin_history_page(
    db: &DatabaseConnection,
    session: &Session<SessionPgPool>,
    request_id: String,
    settings: Option<&serde_json::Value>,
    requested: Option<&str>,
) -> Result<Option<BrowserPage>, AuthenticationError> {
    let identity = session
        .get::<Identity>("identity")
        .ok_or(AuthenticationError::Unauthenticated)?;
    let lookup = transaction(db).await?;
    bind_identity(&lookup, &identity).await?;
    lock_identity_session(&lookup, &identity).await?;
    let rows = roster_query(&identity, Expr::val(true))
        .into_model::<RosterRow>()
        .all(&lookup)
        .await
        .map_err(|error| operation_error(error.into()))?;
    let mut visible = rows.iter().filter_map(|row| row.household.as_ref());
    let active = rows.iter().find_map(|row| {
        row.household
            .as_ref()
            .filter(|household| Some(household.id) == row.active_household_id)
    });
    let selected = match requested {
        Some(slug) => visible.find(|row| row.slug == slug),
        None => active.or_else(|| {
            let first = visible.next()?;
            visible.next().is_none().then_some(first)
        }),
    };
    let Some(slug) = selected.map(|h| h.slug.clone()) else {
        lookup
            .commit()
            .await
            .map_err(|error| operation_error(error.into()))?;
        return Ok(None);
    };
    let (actor, ()) =
        select_household(&slug, rows.into_iter().map(|row| (row, ()))).map_err(operation_error)?;
    lookup
        .commit()
        .await
        .map_err(|error| operation_error(error.into()))?;
    admit_page(db, identity, actor, request_id, settings)
        .await
        .map(Some)
}

async fn admit_page(
    db: &DatabaseConnection,
    identity: Identity,
    actor: Roster,
    request_id: String,
    settings: Option<&serde_json::Value>,
) -> Result<BrowserPage, AuthenticationError> {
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
    let mut page = BrowserPage {
        principal,
        tenant,
        households: actor.households,
        active_household,
        system_administrator,
        binding: actor.binding,
    };
    let checked = async {
        lock_identity_session(page.tenant.transaction(), &page.principal.identity).await?;
        let current = page.recheck().await.map_err(operation_error)?;
        time_zone::preferred(&current.preferences, settings)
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

impl HistoryBinding {
    pub(crate) fn require(&mut self, disclosure: Expr) {
        self.disclosure = self.disclosure.clone().and(disclosure);
    }
}
