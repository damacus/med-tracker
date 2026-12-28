use super::{
    HistoryQuery, Kind,
    store::{self, measurement},
    trends::preferences::{self, Choices},
};
use crate::models::{
    access::{self, PersonAccess},
    care::people::browser::personal,
    entities::person,
    errors::OperationError,
    identity::browser::BrowserPage,
    ids::PersonId,
    profile::shell_identity::{self, ShellIdentity},
};
use sea_orm::{
    ColumnTrait, FromQueryResult, QueryFilter, QueryOrder, QuerySelect, QueryTrait,
    sea_query::{Asterisk, Expr, ExprTrait, Query, UnionType},
};
use std::{collections::BTreeSet, sync::OnceLock};

pub(in crate::models::care) async fn health_tiles(
    page: &BrowserPage,
    person: &crate::views::people::Person,
) -> Result<(Vec<super::Reading>, Expr), OperationError> {
    use measurement::Column;
    let tenant = &page.tenant;
    let scope = || {
        store::household_scope(tenant)
            .filter(Column::PersonId.eq(person.id))
            .filter(Column::PersonPortableId.eq(&person.portable_id))
            .filter(Column::DeletedAt.is_null())
    };
    let recent = |kind: Kind| {
        let rows = scope()
            .select_only()
            .column(Column::InternalId)
            .filter(Column::Kind.eq(kind.as_str()))
            .order_by_desc(Column::ObservedAt)
            .order_by_desc(Column::Id)
            .limit(if kind == Kind::BodyWeight { 1 } else { 8 })
            .into_query();
        Query::select()
            .column(Asterisk)
            .from_subquery(rows, "recent")
            .to_owned()
    };
    let mut groups = Kind::ALL.into_iter().map(recent);
    let mut ids = groups.next().ok_or(OperationError::Unavailable)?;
    ids.unions(groups.map(|group| (UnionType::All, group)));
    let rows = scope()
        .filter(Column::InternalId.in_subquery(ids))
        .order_by_desc(Column::ObservedAt)
        .order_by_desc(Column::Id)
        .all(tenant.transaction())
        .await?;
    let current = current_readings(
        scope(),
        rows.iter()
            .map(|row| (row.internal_id, row.version))
            .collect(),
    )?;
    let readings = rows
        .into_iter()
        .map(super::Reading::try_from)
        .collect::<Result<_, _>>()?;
    Ok((readings, current))
}

fn current_readings(
    scope: sea_orm::Select<measurement::Entity>,
    rows: BTreeSet<(i64, i64)>,
) -> Result<Expr, OperationError> {
    if rows.is_empty() {
        return Ok(Expr::val(true));
    }
    let count = i64::try_from(rows.len()).map_err(|_| OperationError::Unavailable)?;
    let expected = Query::select()
        .column(Asterisk)
        .from_values(rows.iter().copied(), "displayed_readings")
        .to_owned();
    Ok(Expr::exists(
        scope
            .filter(
                Expr::tuple([
                    Expr::col(measurement::Column::InternalId.as_column_ref()),
                    Expr::col(measurement::Column::Version.as_column_ref()),
                ])
                .in_subquery(expected),
            )
            .select_only()
            .expr(Expr::val(1))
            .having(Expr::col(Asterisk).count().eq(count))
            .into_query(),
    ))
}

pub(crate) struct Read {
    pub page: BrowserPage,
    subject: person::Model,
    pub can_record: bool,
    pub choices: Choices,
    revisions: OnceLock<Vec<(i64, i64)>>,
    chart_revisions: OnceLock<Vec<(i64, i64)>>,
}

#[derive(FromQueryResult)]
struct Consent {
    actor_current: bool,
    subject_current: bool,
}

pub(crate) struct Presentation {
    pub shell: ShellIdentity,
    pub key: Option<&'static str>,
    pub attached: bool,
    pub gravatar_url: Option<String>,
}

impl Read {
    pub(crate) async fn open(
        page: BrowserPage,
        id: &str,
    ) -> Result<(Self, crate::views::people::Person), OperationError> {
        let subject = personal::subject(&page, id).await?;
        let can_record =
            access::can_access_loaded_person(&page.tenant, &subject, PersonAccess::Record).await?;
        let person = personal::person(&page, &subject);
        let choices = preferences::read_from(&page.recheck().await?, &person.portable_id);
        Ok((
            Self {
                page,
                subject,
                can_record,
                choices,
                revisions: OnceLock::new(),
                chart_revisions: OnceLock::new(),
            },
            person,
        ))
    }

    fn rows(&self) -> sea_orm::Select<measurement::Entity> {
        store::household_scope(&self.page.tenant)
            .filter(measurement::Column::PersonId.eq(self.subject.id))
            .filter(measurement::Column::DeletedAt.is_null())
    }

    pub(super) fn trend_query(
        &self,
        person: &str,
        first: chrono::NaiveDate,
        last: chrono::NaiveDate,
    ) -> Result<sea_orm::Select<measurement::Entity>, OperationError> {
        Ok(self
            .weight_query(person)?
            .filter(measurement::Column::LocalDate.between(first, last)))
    }

    pub(super) fn weight_query(
        &self,
        person: &str,
    ) -> Result<sea_orm::Select<measurement::Entity>, OperationError> {
        if person != self.subject.portable_id {
            return Err(OperationError::NotFound);
        }
        Ok(self
            .rows()
            .filter(measurement::Column::Kind.eq(Kind::BodyWeight.as_str())))
    }

    pub(super) fn remember_trend(
        &self,
        rows: impl Iterator<Item = (i64, i64)>,
    ) -> Result<(), OperationError> {
        self.chart_revisions
            .set(rows.collect())
            .map_err(|_| OperationError::Unavailable)
    }

    fn remember(
        target: &OnceLock<Vec<(i64, i64)>>,
        rows: &[measurement::Model],
    ) -> Result<(), OperationError> {
        let revisions = rows
            .iter()
            .map(|row| (row.internal_id, row.version))
            .collect();
        target
            .set(revisions)
            .map_err(|_| OperationError::Unavailable)
    }

    pub(crate) async fn history(
        &self,
        query: &HistoryQuery,
    ) -> Result<Vec<measurement::Model>, OperationError> {
        let rows = store::page(self.page.tenant.transaction(), self.rows(), query).await?;
        Self::remember(&self.revisions, &rows)?;
        Ok(rows)
    }

    pub(crate) async fn latest(&self) -> Result<Vec<measurement::Model>, OperationError> {
        use measurement::Column;
        let rows = self
            .rows()
            .filter(Column::Kind.is_in(Kind::ALL.into_iter().map(|kind| kind.as_str())))
            .distinct_on([(measurement::Entity, Column::Kind)])
            .order_by_asc(Column::Kind)
            .order_by_desc(Column::ObservedAt)
            .order_by_desc(Column::Id)
            .all(self.page.tenant.transaction())
            .await?;
        Self::remember(&self.revisions, &rows)?;
        Ok(rows)
    }

    pub(crate) async fn chart(
        &self,
        query: &HistoryQuery,
    ) -> Result<Vec<measurement::Model>, OperationError> {
        let rows = store::page(self.page.tenant.transaction(), self.rows(), query).await?;
        if rows.len() <= query.limit as usize {
            Self::remember(&self.chart_revisions, &rows)?;
        }
        Ok(rows)
    }

    pub(crate) async fn finish(&self) -> Result<Presentation, OperationError> {
        let tenant = &self.page.tenant;
        let mut disclosure = personal::current(tenant, &self.subject)?;
        let rows = self
            .revisions
            .get()
            .into_iter()
            .chain(self.chart_revisions.get())
            .flatten()
            .copied()
            .collect::<BTreeSet<_>>();
        disclosure = disclosure.and(current_readings(self.rows(), rows)?);
        let portraits = shell_identity::episode_portraits(tenant, self.subject.id).await?;
        let actor = PersonId::from_database(tenant.membership().person_id);
        let subject = PersonId::from_database(self.subject.id);
        let (account, consent) = self
            .page
            .finish_with::<Consent>(disclosure, |query| {
                query
                    .expr_as(portraits.current(actor), "actor_current")
                    .expr_as(portraits.current(subject), "subject_current");
            })
            .await?;
        if preferences::read_from(&account, &self.subject.portable_id) != self.choices {
            return Err(OperationError::Conflict {
                code: "stale_weight_trend_choices".into(),
                details: serde_json::json!({}),
            });
        }
        let (shell, _, avatar) =
            portraits.resolve(account, consent.actor_current, consent.subject_current)?;
        Ok(Presentation {
            shell,
            key: avatar.key,
            attached: avatar.attached,
            gravatar_url: avatar.gravatar_url,
        })
    }
}
