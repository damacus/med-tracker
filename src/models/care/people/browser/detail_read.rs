use super::page;
use crate::{
    models::{
        access::{self, PersonAccess},
        authorization,
        care::{
            browser_treatments::{self, TreatmentCard},
            guardian_declarations::{GuardianEligibility, page as guardians},
            people::projection,
        },
        errors::OperationError,
        identity::browser::BrowserPage,
        ids::PersonId,
        profile::{
            avatar_choice::managed::Authority,
            shell_identity::{self, ShellIdentity},
        },
    },
    views::people::Person,
};
use sea_orm::{
    FromQueryResult,
    sea_query::{Expr, ExprTrait, SelectStatement},
};
use serde_json::Value;

pub(crate) struct DetailRead {
    pub person: Person,
    pub medications: Vec<TreatmentCard>,
    pub shell_identity: ShellIdentity,
    pub can_manage: bool,
    pub can_manage_household: bool,
    pub can_read_carers: bool,
    pub avatar_key: Option<&'static str>,
    pub avatar_attached: bool,
    pub gravatar_url: Option<String>,
    pub managed_avatar: Option<Authority>,
    pub care_warning: Value,
}

#[derive(FromQueryResult)]
struct DetailFacts {
    actor_current: bool,
    subject_current: bool,
    assigned: Option<Vec<i64>>,
}

#[derive(FromQueryResult)]
struct GuardedDetail {
    #[sea_orm(nested)]
    facts: DetailFacts,
    #[sea_orm(nested)]
    eligibility: Option<GuardianEligibility>,
    #[sea_orm(nested(prefix = "avatar_"))]
    authority: Option<Authority>,
}

pub(crate) async fn read_detail(
    page: &BrowserPage,
    id: &str,
    labels: &Value,
) -> Result<DetailRead, OperationError> {
    let tenant = &page.tenant;
    let member = tenant.membership();
    let actor = PersonId::from_database(member.person_id);
    let subject = projection::selected_query(tenant, id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    if !authorization::participating_person_access(member, &subject, PersonAccess::View) {
        return Err(OperationError::Forbidden);
    }
    let target = PersonId::from_database(subject.id);
    let locked = if actor == target {
        None
    } else {
        let locked = guardians::lock(tenant, &[target.get()]).await?;
        page.recheck().await?;
        Some(locked)
    };
    let zone = page.principal.time_zone();
    let portraits = shell_identity::episode_portraits(tenant, target.get()).await?;
    let cards = browser_treatments::read_cards(tenant, target.get()).await?;
    let disclosure = page::disclosure(tenant, std::slice::from_ref(&subject), true)?
        .and(cards.disclosure(tenant)?);
    let project = |query: &mut SelectStatement| {
        let subject_current = if actor == target {
            Expr::val(false)
        } else {
            portraits.current(target)
        };
        query
            .expr_as(portraits.current(actor), "actor_current")
            .expr_as(subject_current, "subject_current")
            .expr_as(page::assigned(tenant, &[target.get()]), "assigned");
    };
    let (account, facts, eligibility, authority) = if let Some(locked) = &locked {
        let (account, guarded) = page
            .finish_with::<GuardedDetail>(disclosure, |query| {
                project(query);
                locked.project_eligibility(query, target.get());
                locked.project_avatar_authority(query, target.get());
            })
            .await?;
        (
            account,
            guarded.facts,
            guarded.eligibility,
            guarded.authority,
        )
    } else {
        let (account, facts) = page.finish_with::<DetailFacts>(disclosure, project).await?;
        (account, facts, None, None)
    };
    let can_manage = authorization::own_person_manage(member, &subject)
        || match eligibility {
            Some(eligible) => eligible.allows_management(&account, tenant.settings())?,
            None => false,
        };
    let subject_current = if actor == target {
        facts.actor_current
    } else {
        facts.subject_current
    };
    let (shell_identity, _, avatar) =
        portraits.resolve(account, facts.actor_current, subject_current)?;
    let can_manage_household = access::can_manage_household(tenant);
    let can_record =
        authorization::participating_person_access(member, &subject, PersonAccess::Record);
    Ok(DetailRead {
        person: projection::value(
            &subject,
            chrono::Utc::now().with_timezone(&zone).date_naive(),
            None,
        ),
        medications: cards.render(can_manage, can_record, zone, labels),
        shell_identity,
        can_manage,
        can_manage_household,
        can_read_carers: page::can_read_carers(&subject),
        avatar_key: avatar.key,
        avatar_attached: avatar.attached,
        gravatar_url: avatar.gravatar_url,
        managed_avatar: authority.filter(|_| can_manage),
        care_warning: page::care_warning(
            tenant,
            &subject,
            facts.assigned.is_some(),
            can_manage_household || can_manage,
        ),
    })
}
