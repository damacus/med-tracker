use super::{Snapshot, load_sources, read_panel, selected_people};
use crate::models::{
    access::{self, TenantTransaction},
    care::{dose_occurrences::DashboardRead, medications},
    entities::{account, person, person_medication, schedule, shared_schedule},
    errors::OperationError,
    identity::browser::{BrowserPage, BrowserPrincipal},
    ids::PersonId,
    profile::shell_identity::{self, ShellIdentity},
};
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ColumnTrait, EntityTrait, QueryFilter, QuerySelect, QueryTrait, Select,
    sea_query::{Asterisk, Expr, ExprTrait, Query},
};

pub(crate) enum Selection {
    Default,
    Everyone,
    Person(PersonId),
}

pub(crate) struct PageRead {
    pub snapshot: Snapshot,
    pub shell_identity: ShellIdentity,
    pub can_manage_household: bool,
    pub can_add_medication: bool,
}

pub(crate) enum Reader<'a> {
    Page(&'a BrowserPage),
    DoseUpdate(&'a BrowserPrincipal, &'a TenantTransaction),
}

#[derive(sea_orm::FromQueryResult)]
struct Viewer {
    #[sea_orm(nested)]
    account: account::Model,
    current_gravatars: Option<Vec<i64>>,
}

pub(crate) async fn read_page(
    reader: Reader<'_>,
    selection: Selection,
    slug: &str,
) -> Result<PageRead, OperationError> {
    let (principal, tenant, mode) = match reader {
        Reader::Page(page) => (&page.principal, &page.tenant, DashboardRead::FullPage),
        Reader::DoseUpdate(principal, tenant) => (principal, tenant, DashboardRead::Standard),
    };
    let portraits = shell_identity::participant_portraits(tenant).await?;
    let people = &portraits.people;
    let selected = match selection {
        Selection::Default => people
            .iter()
            .find(|row| row.id == tenant.membership().person_id)
            .map(|row| row.id),
        Selection::Everyone => None,
        Selection::Person(id) => Some(id.get()),
    };
    let ids = selected_people(people, selected)?;
    let sources = load_sources(tenant, &ids, mode).await?;
    let disclosure = disclosure(tenant, people, &sources.schedules, &sources.assignments)?;
    let mut snapshot = read_panel(
        tenant,
        principal.time_zone(),
        selected,
        slug,
        people,
        portraits.options,
        sources,
    )
    .await?;
    let can_manage_household = access::can_manage_household(tenant);
    let can_add_medication = can_manage_household || medications::crud::can_create(tenant).await?;
    let (account, approved) = match reader {
        Reader::Page(page) => {
            page.finish_read(disclosure, portraits.current_gravatars)
                .await?
        }
        Reader::DoseUpdate(principal, tenant) => {
            let viewer = account::Entity::find_by_id(principal.account_id())
                .expr_as(portraits.current_gravatars, "current_gravatars")
                .filter(principal.live_household(tenant, slug))
                .filter(disclosure)
                .into_model::<Viewer>()
                .one(tenant.transaction())
                .await?
                .ok_or(OperationError::Forbidden)?;
            (viewer.account, viewer.current_gravatars)
        }
    };
    let shell_identity = ShellIdentity::from_options(account, &mut snapshot.people, approved);
    Ok(PageRead {
        snapshot,
        shell_identity,
        can_manage_household,
        can_add_medication,
    })
}

fn all_visible<E: EntityTrait>(rows: Select<E>, count: usize) -> Result<Expr, OperationError> {
    let count = i64::try_from(count).map_err(|_| OperationError::Unavailable)?;
    Ok(Expr::exists(
        rows.select_only()
            .expr(Expr::val(1))
            .having(Expr::col(Asterisk).count().eq(count))
            .into_query(),
    ))
}

pub(in crate::models::care) fn disclosure(
    tenant: &TenantTransaction,
    people: &[person::Model],
    source_schedules: &[schedule::Model],
    source_assignments: &[person_medication::Model],
) -> Result<Expr, OperationError> {
    let participants = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.is_in(people.iter().map(|row| row.id)));
    let mut current = all_visible(participants, people.len())?;
    if !source_schedules.is_empty() {
        let expected = Query::select()
            .column(Asterisk)
            .from_values(
                source_schedules.iter().map(|row| {
                    (
                        row.id,
                        row.person_id,
                        row.medication_id,
                        row.updated_at,
                        row.person_schedule_id.as_deref().unwrap_or_default(),
                        row.clinical_revision.unwrap_or(-1),
                    )
                }),
                "displayed_schedules",
            )
            .to_owned();
        let state = shared_schedule::Entity::find()
            .select_only()
            .column(shared_schedule::Column::Id)
            .filter(
                Expr::col(shared_schedule::Column::Id.as_column_ref())
                    .equals(schedule::Column::PersonScheduleId.as_column_ref()),
            )
            .filter(
                Expr::col(shared_schedule::Column::ClinicalRevision.as_column_ref())
                    .equals(schedule::Column::ClinicalRevision.as_column_ref()),
            )
            .into_query();
        let ended = source_schedules
            .iter()
            .filter(|row| row.execution_ended_at.is_some())
            .map(|row| row.id);
        let schedules = schedule::Entity::find()
            .in_tenant(tenant.scope().household_id)
            .filter(schedule::Column::RetiredAt.is_null())
            .filter(
                schedule::Column::ExecutionEndedAt
                    .is_not_null()
                    .eq(schedule::Column::Id.eq_any(ended)),
            )
            .filter(
                Expr::tuple([
                    Expr::col(schedule::Column::Id.as_column_ref()),
                    Expr::col(schedule::Column::PersonId.as_column_ref()),
                    Expr::col(schedule::Column::MedicationId.as_column_ref()),
                    Expr::col(schedule::Column::UpdatedAt.as_column_ref()),
                    Expr::col(schedule::Column::PersonScheduleId.as_column_ref()).if_null(""),
                    Expr::col(schedule::Column::ClinicalRevision.as_column_ref()).if_null(-1_i64),
                ])
                .in_subquery(expected),
            )
            .filter(
                schedule::Column::PersonScheduleId
                    .is_null()
                    .or(schedule::Column::ExecutionEndedAt.is_not_null())
                    .or(Expr::exists(state)),
            );
        current = current.and(all_visible(schedules, source_schedules.len())?);
    }
    if !source_assignments.is_empty() {
        let expected = Query::select()
            .column(Asterisk)
            .from_values(
                source_assignments
                    .iter()
                    .map(|row| (row.id, row.person_id, row.medication_id, row.updated_at)),
                "displayed_assignments",
            )
            .to_owned();
        let assignments = person_medication::Entity::find()
            .in_tenant(tenant.scope().household_id)
            .filter(person_medication::Column::RetiredAt.is_null())
            .filter(
                Expr::tuple([
                    Expr::col(person_medication::Column::Id.as_column_ref()),
                    Expr::col(person_medication::Column::PersonId.as_column_ref()),
                    Expr::col(person_medication::Column::MedicationId.as_column_ref()),
                    Expr::col(person_medication::Column::UpdatedAt.as_column_ref()),
                ])
                .in_subquery(expected),
            );
        current = current.and(all_visible(assignments, source_assignments.len())?);
    }
    Ok(current)
}
