use super::BrowserPage;
use crate::models::{
    access::{self, PersonAccess, person_queries},
    authorization,
    care::guardian_declarations,
    entities::{health_event, household},
    errors::OperationError,
    ids::PersonId,
    profile::shell_identity::{self, ShellIdentity},
};
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ColumnTrait, EntityTrait, FromQueryResult, QueryFilter, QuerySelect, QueryTrait,
    sea_query::{Expr, ExprTrait, SelectStatement},
};

pub(crate) struct EpisodePresentation {
    pub shell_identity: ShellIdentity,
    pub avatar_key: Option<&'static str>,
    pub avatar_attached: bool,
    pub gravatar_url: Option<String>,
    pub can_record: bool,
    pub can_manage: bool,
    pub can_manage_household: bool,
    pub ai_allowed: bool,
    pub can_manage_referrals: bool,
}

#[derive(FromQueryResult)]
struct EpisodeFacts {
    actor_current: bool,
    subject_current: bool,
    ai_allowed: Option<bool>,
    can_manage_referrals: bool,
}

#[derive(FromQueryResult)]
struct GuardedEpisode {
    #[sea_orm(nested)]
    facts: EpisodeFacts,
    #[sea_orm(nested)]
    eligibility: Option<guardian_declarations::GuardianEligibility>,
}

pub(crate) struct EpisodeGuardian<'a> {
    page: &'a BrowserPage,
    subject_id: i64,
    records: Expr,
    locked: Option<guardian_declarations::LockedDeclarations<'a>>,
}

pub(crate) async fn episode_guardian(
    page: &BrowserPage,
    subject_id: i64,
    event_id: i64,
) -> Result<EpisodeGuardian<'_>, OperationError> {
    let event = health_event::Entity::find_by_id(event_id)
        .in_tenant(page.tenant.scope().household_id)
        .select_only()
        .column(health_event::Column::Id)
        .filter(health_event::Column::PersonId.eq(subject_id))
        .into_query();
    subject_guardian(page, subject_id, Expr::exists(event)).await
}

pub(crate) async fn finish_subject_page(
    page: &BrowserPage,
    subject_id: i64,
    records: Expr,
) -> Result<EpisodePresentation, OperationError> {
    finish_episode_page(subject_guardian(page, subject_id, records).await?).await
}

async fn subject_guardian(
    page: &BrowserPage,
    subject_id: i64,
    records: Expr,
) -> Result<EpisodeGuardian<'_>, OperationError> {
    let tenant = &page.tenant;
    let locked = if tenant.membership().person_id == subject_id {
        None
    } else {
        let locked = guardian_declarations::lock_declarations(tenant).await?;
        page.recheck().await?;
        Some(locked)
    };
    Ok(EpisodeGuardian {
        page,
        subject_id,
        records,
        locked,
    })
}

impl EpisodeGuardian<'_> {
    fn disclosure(&self) -> Expr {
        let scope = self.page.tenant.scope();
        let subject = person_queries::household_people(scope)
            .select_only()
            .column(crate::models::entities::person::Column::Id)
            .filter(crate::models::entities::person::Column::Id.eq(self.subject_id))
            .into_query();
        Expr::exists(subject).and(self.records.clone())
    }
}

pub(crate) async fn finish_episode_page(
    guardian: EpisodeGuardian<'_>,
) -> Result<EpisodePresentation, OperationError> {
    finish(guardian, Expr::val(false)).await
}

pub(crate) async fn finish_overview_page(
    page: &BrowserPage,
    subject_id: i64,
    records: Expr,
    referrals: Expr,
) -> Result<EpisodePresentation, OperationError> {
    finish(
        EpisodeGuardian {
            page,
            subject_id,
            records,
            locked: None,
        },
        referrals,
    )
    .await
}

async fn finish(
    guardian: EpisodeGuardian<'_>,
    referrals: Expr,
) -> Result<EpisodePresentation, OperationError> {
    let page = guardian.page;
    let tenant = &page.tenant;
    let portraits = shell_identity::episode_portraits(tenant, guardian.subject_id).await?;
    let subject_id = PersonId::from_database(guardian.subject_id);
    let same_person = page.binding.person_id == subject_id;
    let project = |query: &mut SelectStatement| {
        let ai_allowed = household::Column::Id
            .eq(tenant.scope().household_id)
            .and(household::Column::SubscriptionPlan.eq("family_plus"))
            .and(household::Column::AiSuggestionsEnabled.eq(true));
        let subject_current = if same_person {
            Expr::val(false)
        } else {
            portraits.current(subject_id)
        };
        query
            .expr_as(ai_allowed, "ai_allowed")
            .expr_as(referrals, "can_manage_referrals")
            .expr_as(portraits.current(page.binding.person_id), "actor_current")
            .expr_as(subject_current, "subject_current");
    };
    let (account, facts, eligibility) = if let Some(locked) = &guardian.locked {
        let (account, guarded) = page
            .finish_with::<GuardedEpisode>(guardian.disclosure(), |query| {
                project(query);
                locked.project_eligibility(query, guardian.subject_id);
            })
            .await?;
        (account, guarded.facts, guarded.eligibility)
    } else {
        let (account, facts) = page
            .finish_with::<EpisodeFacts>(guardian.disclosure(), project)
            .await?;
        (account, facts, None)
    };
    let member = tenant.membership();
    let eligible = match eligibility {
        Some(eligible) => eligible.allows_management(&account, tenant.settings())?,
        None => false,
    };
    let subject_current = if same_person {
        facts.actor_current
    } else {
        facts.subject_current
    };
    let (shell_identity, subject, avatar) =
        portraits.resolve(account, facts.actor_current, subject_current)?;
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
        ai_allowed: facts.ai_allowed == Some(true),
        can_manage_referrals: facts.can_manage_referrals,
    })
}
