use super::*;
use crate::models::{
    care::people, identity::browser::BrowserPage, profile::shell_identity::ShellIdentity,
};
use sea_orm::{
    QueryTrait,
    sea_query::{Asterisk, Expr, ExprTrait, Query},
};

pub(crate) struct Index {
    pub reviews: ReviewCollection,
    pub people: HashMap<i64, String>,
    pub managed: HashSet<i64>,
    pub identity: ShellIdentity,
}

pub(crate) struct ReportSelection {
    household: i64,
    member: i64,
    version: i32,
    prompts: Vec<(i64, i64, chrono::NaiveDateTime)>,
}

impl ReportSelection {
    pub(crate) fn new(
        tenant: &TenantTransaction,
        report: &crate::models::care::reports::MedicationReviewReport,
    ) -> Self {
        Self {
            household: tenant.scope().household_id,
            member: tenant.membership().id,
            version: tenant.membership().permissions_version,
            prompts: report
                .prompts
                .iter()
                .map(|row| (row.id, row.person_id, row.updated_at.0.naive_utc()))
                .collect(),
        }
    }

    pub(crate) async fn verify(
        &self,
        page: &BrowserPage,
        people: &[i64],
    ) -> Result<(), OperationError> {
        let tenant = &page.tenant;
        if tenant.scope().household_id != self.household
            || tenant.membership().id != self.member
            || tenant.membership().permissions_version != self.version
        {
            return Err(OperationError::Forbidden);
        }
        let today = Utc::now()
            .with_timezone(&page.principal.time_zone())
            .date_naive();
        let mut allowed = adult(tenant, today)?.and(current_prompts(tenant, &self.prompts)?);
        if !people.is_empty() {
            let count = i64::try_from(people.len()).map_err(|_| OperationError::Unavailable)?;
            let current = access::person_queries::household_people(tenant.scope())
                .filter(person::Column::Id.eq_any(people.iter().copied()))
                .select_only()
                .expr(Expr::val(1))
                .having(Expr::col(Asterisk).count().eq(count))
                .into_query();
            allowed = allowed.and(Expr::exists(current));
        }
        page.finish_query(allowed).await
    }
}

pub(crate) fn adult(tenant: &TenantTransaction, today: NaiveDate) -> Result<Expr, OperationError> {
    let cutoff = today
        .checked_sub_months(chrono::Months::new(216))
        .ok_or(OperationError::Unavailable)?;
    let current = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.eq(tenant.membership().person_id))
        .filter(
            Condition::any()
                .add(person::Column::PersonType.eq(0))
                .add(person::Column::DateOfBirth.lte(cutoff)),
        )
        .select_only()
        .column(person::Column::Id)
        .into_query();
    Ok(Expr::exists(current))
}

pub(crate) fn current_prompts(
    tenant: &TenantTransaction,
    prompts: &[(i64, i64, chrono::NaiveDateTime)],
) -> Result<Expr, OperationError> {
    if prompts.is_empty() {
        return Ok(Expr::val(true));
    }
    let expected = Query::select()
        .column(Asterisk)
        .from_values(prompts.iter().copied(), "displayed_reviews")
        .to_owned();
    let count = i64::try_from(prompts.len()).map_err(|_| OperationError::Unavailable)?;
    let rows = review_prompt::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(
            review_prompt::Column::PersonId
                .in_subquery(access::participating_people(tenant.membership())),
        )
        .filter(
            Expr::tuple([
                Expr::col(review_prompt::Column::Id.as_column_ref()),
                Expr::col(review_prompt::Column::PersonId.as_column_ref()),
                Expr::col(review_prompt::Column::UpdatedAt.as_column_ref()),
            ])
            .in_subquery(expected),
        )
        .select_only()
        .expr(Expr::val(1))
        .having(Expr::col(Asterisk).count().eq(count))
        .into_query();
    Ok(Expr::exists(rows))
}

fn disclosure(
    tenant: &TenantTransaction,
    rows: &[review_prompt::Model],
) -> Result<Expr, OperationError> {
    let prompts = rows
        .iter()
        .map(|row| (row.id, row.person_id, row.updated_at))
        .collect::<Vec<_>>();
    Ok(
        adult(tenant, today_in_app_zone(tenant.settings()))?
            .and(current_prompts(tenant, &prompts)?),
    )
}

pub(crate) async fn index(page: &BrowserPage, query: ListQuery) -> Result<Index, OperationError> {
    let (reviews, rows, people) = index_records(&page.tenant, Some(query)).await?;
    let ids = rows.iter().map(|row| row.person_id).collect::<HashSet<_>>();
    if ids
        .iter()
        .any(|id| !people.iter().any(|person| person.id == *id))
    {
        return Err(OperationError::Forbidden);
    }
    let displayed = ids.into_iter().collect::<Vec<_>>();
    let (identity, managed) = people::browser::finish_actions(
        page,
        &people,
        &displayed,
        disclosure(&page.tenant, &rows)?,
    )
    .await?;
    Ok(Index {
        reviews,
        people: people
            .into_iter()
            .map(|person| (person.id, person.name))
            .collect(),
        managed,
        identity,
    })
}

pub(crate) async fn history(
    page: &BrowserPage,
    id: &str,
) -> Result<(ReviewDetail, ShellIdentity), OperationError> {
    let (detail, record) = show_record(&page.tenant, id).await?;
    let identity = page
        .finish_actor(disclosure(&page.tenant, &[record])?)
        .await?;
    Ok((detail, identity))
}
