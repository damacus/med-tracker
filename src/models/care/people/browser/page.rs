use super::{active_medication_label, active_source_counts, birth_date};
use crate::{
    models::{
        access::{self, TenantTransaction},
        authorization,
        care::{
            guardian_declarations::{LockedDeclarations, page as guardians},
            people::{Pagination, age, projection},
        },
        entities::{account, carer_relationship as link, person},
        errors::OperationError,
        identity::browser::BrowserPage,
        profile::shell_identity::{self, ShellIdentity},
    },
    views::PaginationMeta,
};
use chrono::{DateTime, NaiveDate, Utc};
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ColumnTrait, EntityTrait, FromQueryResult, QueryFilter, QueryOrder, QuerySelect, QueryTrait,
    sea_query::{Asterisk, Expr, ExprTrait, Func, Query, extension::postgres::PgFunc},
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub(in crate::models::care) async fn finish_actions(
    page: &BrowserPage,
    people: &[person::Model],
    displayed: &[i64],
    records: Expr,
) -> Result<(ShellIdentity, HashSet<i64>), OperationError> {
    let tenant = &page.tenant;
    let actor = tenant.membership().person_id;
    let current = disclosure(tenant, people, true)?.and(records);
    if displayed.iter().all(|id| *id == actor) {
        let subject = people
            .iter()
            .find(|row| row.id == actor)
            .ok_or(OperationError::Forbidden)?;
        let managed = if authorization::own_person_manage(tenant.membership(), subject) {
            HashSet::from([actor])
        } else {
            HashSet::new()
        };
        return Ok((page.finish_actor(current).await?, managed));
    }
    let locked = guardians::lock(tenant, displayed).await?;
    page.recheck().await?;
    let mut portraits = shell_identity::page_portraits(tenant, &[]).await?;
    let (account, facts) = page
        .finish_with::<PeopleFacts>(current, |query| {
            query
                .expr_as(portraits.current_gravatars, "current_gravatars")
                .expr_as(Func::cust("clock_timestamp"), "checked_at")
                .expr_as(locked.current_subjects(), "declared")
                .expr_as(Expr::val(Option::<Vec<i64>>::None), "assigned");
        })
        .await?;
    let managed = facts.manageable(tenant, people, &account)?;
    let identity =
        ShellIdentity::from_options(account, &mut portraits.options, facts.current_gravatars);
    Ok((identity, managed))
}

pub(crate) struct PageRead {
    pub records: Vec<Value>,
    pub meta: PaginationMeta,
    pub can_create: bool,
    pub shell_identity: ShellIdentity,
}

#[derive(FromQueryResult)]
struct PeopleFacts {
    current_gravatars: Option<Vec<i64>>,
    checked_at: DateTime<Utc>,
    declared: Option<Vec<i64>>,
    assigned: Option<Vec<i64>>,
}

struct Cards {
    today: NaiveDate,
    counts: HashMap<i64, i64>,
    assigned: HashSet<i64>,
    manageable: HashSet<i64>,
}

pub(crate) async fn read_page<const HEALTH: bool>(
    page: &BrowserPage,
    pagination: Pagination,
    labels: &Value,
) -> Result<PageRead, OperationError> {
    let tenant = &page.tenant;
    let member = tenant.membership();
    let (query, meta) = projection::page_query(tenant, pagination).await?;
    let ids = query
        .select_only()
        .column(person::Column::Id)
        .into_tuple::<i64>()
        .all(tenant.transaction())
        .await?;
    let locked = if HEALTH || ids.is_empty() {
        None
    } else {
        let locked = guardians::lock(tenant, &ids).await?;
        page.recheck().await?;
        Some(locked)
    };
    let mut portraits = shell_identity::page_portraits(tenant, &ids).await?;
    let people = &portraits.people;
    if people.len() != ids.len() + usize::from(!ids.contains(&member.person_id)) {
        return Err(OperationError::Forbidden);
    }
    let disclosure = disclosure(tenant, people, locked.is_some())?;
    let (account, approved, cards) = if let Some(locked) = locked {
        let counts = active_source_counts(tenant, &ids).await?;
        let (account, facts) = page
            .finish_with::<PeopleFacts>(disclosure, |query| {
                query
                    .expr_as(portraits.current_gravatars, "current_gravatars")
                    .expr_as(Func::cust("clock_timestamp"), "checked_at")
                    .expr_as(locked.current_subjects(), "declared")
                    .expr_as(assigned(tenant, &ids), "assigned");
            })
            .await?;
        let manageable = facts.manageable(tenant, people, &account)?;
        let cards = Cards {
            today: facts
                .checked_at
                .with_timezone(&page.principal.time_zone())
                .date_naive(),
            counts,
            assigned: facts.assigned.into_iter().flatten().collect(),
            manageable,
        };
        (account, facts.current_gravatars, Some(cards))
    } else {
        let (account, approved) = page
            .finish_read(disclosure, portraits.current_gravatars)
            .await?;
        (account, approved, None)
    };
    let shell_identity = ShellIdentity::from_options(account, &mut portraits.options, approved);
    let can_create = access::can_manage_household(tenant);
    let records = people
        .iter()
        .zip(portraits.options)
        .filter(|(person, _)| ids.binary_search(&person.id).is_ok())
        .map(|(person, portrait)| {
            let mut record = json!({
                "id":person.id, "name":person.name, "avatar_key":portrait.avatar_key,
                "avatar_attached":portrait.avatar, "avatar_initials":portrait.initials,
                "gravatar_url":portrait.gravatar_url,
            });
            if let Some(cards) = &cards {
                cards.populate(&mut record, tenant, person, can_create, labels);
            }
            record
        })
        .collect();
    Ok(PageRead {
        records,
        meta,
        can_create,
        shell_identity,
    })
}

pub(crate) async fn medication_chooser(
    page: &BrowserPage,
) -> Result<(Vec<person::Model>, ShellIdentity), OperationError> {
    chooser_with_disclosure(page, Expr::val(true)).await
}

pub(crate) async fn chooser_with_disclosure(
    page: &BrowserPage,
    additional: Expr,
) -> Result<(Vec<person::Model>, ShellIdentity), OperationError> {
    let tenant = &page.tenant;
    let mut people = access::person_queries::household_people(tenant.scope())
        .order_by_asc(person::Column::Name)
        .all(tenant.transaction())
        .await?;
    let ids = people.iter().map(|row| row.id).collect::<Vec<_>>();
    let locked = guardians::lock(tenant, &ids).await?;
    page.recheck().await?;
    let mut portraits = shell_identity::page_portraits(tenant, &[]).await?;
    let approved = chooser_authority(
        page,
        &people,
        &locked,
        additional,
        portraits.current_gravatars,
    )
    .await?;
    people.retain(|row| approved.manageable.contains(&row.id));
    let identity = ShellIdentity::from_options(
        approved.account,
        &mut portraits.options,
        approved.current_gravatars,
    );
    Ok((people, identity))
}

pub(in crate::models::care) struct ChooserAuthority {
    pub account: account::Model,
    pub manageable: HashSet<i64>,
    pub current_gravatars: Option<Vec<i64>>,
}

pub(in crate::models::care) async fn chooser_authority(
    page: &BrowserPage,
    people: &[person::Model],
    locked: &LockedDeclarations<'_>,
    additional: Expr,
    current_gravatars: Expr,
) -> Result<ChooserAuthority, OperationError> {
    let tenant = &page.tenant;
    let (account, facts) = page
        .finish_with::<PeopleFacts>(disclosure(tenant, people, true)?.and(additional), |query| {
            query
                .expr_as(current_gravatars, "current_gravatars")
                .expr_as(Func::cust("clock_timestamp"), "checked_at")
                .expr_as(locked.current_subjects(), "declared")
                .expr_as(Expr::val(Vec::<i64>::new()), "assigned");
        })
        .await?;
    let manageable = facts.manageable(tenant, people, &account)?;
    Ok(ChooserAuthority {
        account,
        manageable,
        current_gravatars: facts.current_gravatars,
    })
}

pub(super) fn disclosure(
    tenant: &TenantTransaction,
    people: &[person::Model],
    check_eligibility: bool,
) -> Result<Expr, OperationError> {
    let count = i64::try_from(people.len()).map_err(|_| OperationError::Unavailable)?;
    let mut participants = access::person_queries::household_people(tenant.scope());
    if check_eligibility {
        let expected = Query::select()
            .column(Asterisk)
            .from_values(
                people.iter().map(|row| {
                    (
                        row.id,
                        row.person_type,
                        row.has_capacity,
                        row.date_of_birth.is_none(),
                        row.date_of_birth.unwrap_or_default(),
                    )
                }),
                "displayed_people",
            )
            .to_owned();
        participants = participants.filter(
            Expr::tuple([
                Expr::col(person::Column::Id.as_column_ref()),
                Expr::col(person::Column::PersonType.as_column_ref()),
                Expr::col(person::Column::HasCapacity.as_column_ref()),
                person::Column::DateOfBirth.is_null(),
                Expr::col(person::Column::DateOfBirth.as_column_ref())
                    .if_null(NaiveDate::default()),
            ])
            .in_subquery(expected),
        );
    } else {
        participants =
            participants.filter(person::Column::Id.is_in(people.iter().map(|row| row.id)));
    }
    Ok(Expr::exists(
        participants
            .select_only()
            .expr(Expr::val(1))
            .having(Expr::col(Asterisk).count().eq(count))
            .into_query(),
    ))
}

pub(super) fn assigned(tenant: &TenantTransaction, ids: &[i64]) -> Expr {
    let current = link::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(link::Column::Active.eq(true))
        .filter(link::Column::PatientId.is_in(ids.iter().copied()))
        .select_only()
        .expr(PgFunc::array_agg(Expr::col(
            link::Column::PatientId.as_column_ref(),
        )))
        .into_query();
    Expr::SubQuery(None, Box::new(current.into()))
}

impl PeopleFacts {
    fn manageable(
        &self,
        tenant: &TenantTransaction,
        people: &[person::Model],
        owner: &crate::models::entities::account::Model,
    ) -> Result<HashSet<i64>, OperationError> {
        let member = tenant.membership();
        let actor = people
            .iter()
            .find(|row| row.id == member.person_id)
            .ok_or(OperationError::Forbidden)?;
        let declared: HashSet<_> = self.declared.iter().flatten().copied().collect();
        let mut manageable = HashSet::new();
        for person in people {
            if authorization::own_person_manage(member, person)
                || (declared.contains(&person.id)
                    && guardians::eligible(
                        actor,
                        person,
                        self.checked_at,
                        owner,
                        tenant.settings(),
                    )?)
            {
                manageable.insert(person.id);
            }
        }
        Ok(manageable)
    }
}

impl Cards {
    fn populate(
        &self,
        record: &mut Value,
        tenant: &TenantTransaction,
        person: &person::Model,
        can_create: bool,
        labels: &Value,
    ) {
        let id = person.id;
        let can_manage = self.manageable.contains(&id);
        let count = self.counts.get(&id).copied().unwrap_or_default();
        let date = person.date_of_birth.map(|date| date.to_string());
        record["date_of_birth_display"] = json!(birth_date(date.as_deref(), labels));
        record["date_of_birth"] = json!(date);
        record["age_present"] = json!(person.date_of_birth.is_some());
        record["age"] = json!(person.date_of_birth.map(|date| age(date, self.today)));
        record["active_medication_label"] = active_medication_label(count, labels);
        record["can_manage"] = json!(can_manage);
        record["care_warning"] = care_warning(
            tenant,
            person,
            self.assigned.contains(&id),
            can_create || can_manage,
        );
    }
}

pub(super) fn can_read_carers(person: &person::Model) -> bool {
    matches!(person.person_type, 1 | 2) && !person.has_capacity
}

pub(crate) async fn read_form(
    page: &BrowserPage,
    id: Option<&str>,
) -> Result<(Option<crate::views::people::Person>, ShellIdentity), OperationError> {
    let tenant = &page.tenant;
    let Some(id) = id else {
        if !access::can_manage_household(tenant) {
            return Err(OperationError::Forbidden);
        }
        return Ok((None, page.finish_layout().await?));
    };
    let target = projection::selected_query(tenant, id)
        .select_only()
        .column(person::Column::Id)
        .into_tuple::<i64>()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    let locked = guardians::lock(tenant, &[target]).await?;
    page.recheck().await?;
    let mut portraits = shell_identity::page_portraits(tenant, &[target]).await?;
    let approved = chooser_authority(
        page,
        &portraits.people,
        &locked,
        Expr::val(true),
        portraits.current_gravatars,
    )
    .await?;
    if !approved.manageable.contains(&target) {
        return Err(OperationError::Forbidden);
    }
    let subject = portraits
        .people
        .iter()
        .find(|row| row.id == target)
        .ok_or(OperationError::Forbidden)?;
    let today = Utc::now()
        .with_timezone(&page.principal.time_zone())
        .date_naive();
    let identity = ShellIdentity::from_options(
        approved.account,
        &mut portraits.options,
        approved.current_gravatars,
    );
    Ok((Some(projection::value(subject, today, None)), identity))
}

pub(super) fn care_warning(
    tenant: &TenantTransaction,
    person: &person::Model,
    assigned: bool,
    can_manage: bool,
) -> Value {
    if can_read_carers(person) && !assigned {
        let can_assign = authorization::may_delegate(tenant.membership(), person) && can_manage;
        json!({"person_id": person.id, "person_name": person.name, "can_assign": can_assign})
    } else {
        Value::Null
    }
}

pub(crate) async fn report_identity(
    page: &BrowserPage,
    people: &[person::Model],
    today: NaiveDate,
) -> Result<ShellIdentity, OperationError> {
    let current = report_access(page, people, today)?;
    page.finish_actor(current).await
}

fn report_access(
    page: &BrowserPage,
    people: &[person::Model],
    today: NaiveDate,
) -> Result<Expr, OperationError> {
    let tenant = &page.tenant;
    let actor = people
        .iter()
        .find(|person| person.id == tenant.membership().person_id)
        .ok_or(OperationError::Forbidden)?;
    if !access::can_manage_household(tenant)
        && !crate::models::care::reports::is_adult(actor, today)
    {
        return Err(OperationError::Forbidden);
    }
    disclosure(tenant, people, true)
}

pub(crate) async fn lock_report_actions<'a>(
    page: &'a BrowserPage,
    people: &[person::Model],
    today: NaiveDate,
) -> Result<crate::models::care::guardian_declarations::LockedDeclarations<'a>, OperationError> {
    let current = report_access(page, people, today)?;
    let ids = people.iter().map(|person| person.id).collect::<Vec<_>>();
    let locked = guardians::lock(&page.tenant, &ids).await?;
    page.finish_query(current).await?;
    Ok(locked)
}

pub(crate) async fn report_actions(
    page: &BrowserPage,
    locked: crate::models::care::guardian_declarations::LockedDeclarations<'_>,
    people: &[person::Model],
    today: NaiveDate,
    options: &mut [crate::models::care::person_selector::PersonOption],
    current_gravatars: Expr,
) -> Result<(ShellIdentity, HashSet<i64>), OperationError> {
    let tenant = &page.tenant;
    let current = report_access(page, people, today)?;
    let (account, facts) = page
        .finish_with::<PeopleFacts>(current, |query| {
            query
                .expr_as(current_gravatars, "current_gravatars")
                .expr_as(Func::cust("clock_timestamp"), "checked_at")
                .expr_as(locked.current_subjects(), "declared")
                .expr_as(Expr::val(Option::<Vec<i64>>::None), "assigned");
        })
        .await?;
    let managed = facts.manageable(tenant, people, &account)?;
    let identity = ShellIdentity::from_options(account, options, facts.current_gravatars);
    Ok((identity, managed))
}

pub(crate) async fn verify_health_download(
    page: &BrowserPage,
    ids: &[i64],
    today: NaiveDate,
) -> Result<(), OperationError> {
    let tenant = &page.tenant;
    let actor = tenant.membership().person_id;
    let people = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.is_in(ids.iter().copied().chain([actor])))
        .all(tenant.transaction())
        .await?;
    let current = report_access(page, &people, today)?;
    if ids == [actor]
        && people
            .iter()
            .any(|p| p.id == actor && authorization::own_person_manage(tenant.membership(), p))
    {
        return page.finish_query(current).await;
    }
    let locked = guardians::lock(tenant, ids).await?;
    let (account, facts) = page
        .finish_with::<PeopleFacts>(current, |query| {
            query
                .expr_as(Expr::val(Option::<Vec<i64>>::None), "current_gravatars")
                .expr_as(Func::cust("clock_timestamp"), "checked_at")
                .expr_as(locked.current_subjects(), "declared")
                .expr_as(Expr::val(Option::<Vec<i64>>::None), "assigned");
        })
        .await?;
    let managed = facts.manageable(tenant, &people, &account)?;
    if ids.iter().all(|id| managed.contains(id)) {
        Ok(())
    } else {
        Err(OperationError::Forbidden)
    }
}
