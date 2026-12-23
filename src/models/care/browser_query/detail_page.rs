use super::{
    Detail, DoseHistory, LocationChoice, MovedLocations, assemble_sources, moved_location_ids,
    moved_names,
};
use crate::models::{
    access::{self, TenantTransaction},
    care::{browser_treatments, medications},
    entities::{
        dosage, location, medication, medication_take, person, person_medication, schedule,
    },
    errors::OperationError,
    identity::browser::BrowserPage,
    profile::shell_identity::ShellIdentity,
};
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, FromQueryResult, JoinType, QueryFilter, QueryOrder,
    QuerySelect, QueryTrait, RelationTrait, Select,
    sea_query::{Asterisk, Expr, ExprTrait, Query},
};
use std::collections::HashMap;

pub(crate) struct DetailRead {
    pub detail: Detail,
    pub moved: Option<MovedLocations>,
    pub filter_location_name: Option<String>,
}

#[derive(FromQueryResult)]
struct History {
    #[sea_orm(nested)]
    take: medication_take::Model,
    subject: i64,
}

fn history_scope(
    tenant: &TenantTransaction,
    medication_id: i64,
) -> Select<medication_take::Entity> {
    let household = tenant.scope().household_id;
    let participants = access::participating_people(tenant.membership());
    medication_take::Entity::find()
        .in_tenant(household)
        .join(
            JoinType::LeftJoin,
            medication_take::Relation::Schedules1.def(),
        )
        .join(
            JoinType::LeftJoin,
            medication_take::Relation::PersonMedications1.def(),
        )
        .filter(
            Condition::any()
                .add(
                    Condition::all()
                        .add(schedule::Column::HouseholdId.eq(household))
                        .add(schedule::Column::MedicationId.eq(medication_id))
                        .add(schedule::Column::PersonId.in_subquery(participants.clone())),
                )
                .add(
                    Condition::all()
                        .add(medication_take::Column::ScheduleId.is_null())
                        .add(person_medication::Column::HouseholdId.eq(household))
                        .add(person_medication::Column::MedicationId.eq(medication_id))
                        .add(person_medication::Column::PersonId.in_subquery(participants)),
                ),
        )
}

fn active_assignments(
    tenant: &TenantTransaction,
    medication_id: i64,
) -> Select<person_medication::Entity> {
    person_medication::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(person_medication::Column::MedicationId.eq(medication_id))
        .filter(person_medication::Column::Active.eq(true))
        .filter(person_medication::Column::RetiredAt.is_null())
        .filter(
            person_medication::Column::PersonId
                .in_subquery(access::participating_people(tenant.membership())),
        )
}

fn all_current<E: EntityTrait>(rows: Select<E>, count: usize) -> Result<Expr, OperationError> {
    let count = i64::try_from(count).map_err(|_| OperationError::Unavailable)?;
    Ok(Expr::exists(
        rows.select_only()
            .expr(Expr::val(1))
            .having(Expr::col(Asterisk).count().eq(count))
            .into_query(),
    ))
}

fn disclosure(
    tenant: &TenantTransaction,
    medication_id: i64,
    records: &[person_medication::Model],
    history: &[History],
    mut current: Expr,
) -> Result<Expr, OperationError> {
    if !records.is_empty() {
        let expected = Query::select()
            .column(Asterisk)
            .from_values(
                records
                    .iter()
                    .map(|row| (row.id, row.person_id, row.updated_at)),
                "detail_assignments",
            )
            .to_owned();
        let active = active_assignments(tenant, medication_id).filter(
            Expr::tuple([
                Expr::col(person_medication::Column::Id.as_column_ref()),
                Expr::col(person_medication::Column::PersonId.as_column_ref()),
                Expr::col(person_medication::Column::UpdatedAt.as_column_ref()),
            ])
            .in_subquery(expected),
        );
        current = current.and(all_current(active, records.len())?);
    }
    if !history.is_empty() {
        let mut expected = Condition::any();
        for row in history {
            let source = if let Some(id) = row.take.schedule_id {
                schedule::Column::Id
                    .eq(id)
                    .and(schedule::Column::PersonId.eq(row.subject))
            } else {
                let id = row
                    .take
                    .person_medication_id
                    .ok_or(OperationError::Forbidden)?;
                person_medication::Column::Id
                    .eq(id)
                    .and(person_medication::Column::PersonId.eq(row.subject))
            };
            expected = expected.add(medication_take::Column::Id.eq(row.take.id).and(source));
        }
        let takes = history_scope(tenant, medication_id).filter(expected);
        current = current.and(all_current(takes, history.len())?);
    }
    Ok(current)
}

pub(crate) async fn detail_page(
    page: &BrowserPage,
    id: &str,
    movement: Option<(i64, Option<i64>)>,
    filter: Option<i64>,
) -> Result<(DetailRead, ShellIdentity), OperationError> {
    let tenant = &page.tenant;
    let zone = page.principal.time_zone();
    let household = tenant.scope().household_id;
    let (medication, dose_options) = medications::visible_medication_query(tenant, id)
        .join_rev(
            JoinType::LeftJoin,
            dosage::Entity::belongs_to(medication::Entity)
                .from((dosage::Column::MedicationId, dosage::Column::HouseholdId))
                .to((medication::Column::Id, medication::Column::HouseholdId))
                .into(),
        )
        .order_by_asc(dosage::Column::Id)
        .select_with(dosage::Entity)
        .all(tenant.transaction())
        .await?
        .into_iter()
        .next()
        .ok_or(OperationError::NotFound)?;
    let medication_id = medication.id;
    let history = history_scope(tenant, medication_id)
        .expr_as(
            Expr::col(schedule::Column::PersonId.as_column_ref()).if_null(Expr::col(
                person_medication::Column::PersonId.as_column_ref(),
            )),
            "subject",
        )
        .order_by_desc(medication_take::Column::TakenAt)
        .order_by_desc(medication_take::Column::Id)
        .limit(5)
        .into_model::<History>()
        .all(tenant.transaction())
        .await?;
    let moved_ids = match movement {
        Some((from, to)) => moved_location_ids(tenant, medication_id, from, to).await?,
        None => None,
    };
    let ids = std::iter::once(medication.location_id)
        .chain(filter)
        .chain(moved_ids.into_iter().flat_map(|(a, b)| [a, b]))
        .chain(
            history
                .iter()
                .filter_map(|row| row.take.taken_from_location_id),
        );
    let locations = location::Entity::find()
        .in_tenant(household)
        .filter(location::Column::Id.is_in(ids))
        .all(tenant.transaction())
        .await?;
    let location = locations
        .iter()
        .find(|row| row.id == medication.location_id)
        .ok_or(OperationError::NotFound)?;
    let location_name = location.name.clone();
    let stock =
        medications::page_snapshot(tenant, medication, location.portable_id.clone()).await?;
    let choices: Vec<_> = locations
        .into_iter()
        .map(|row| LocationChoice {
            id: row.id,
            name: row.name,
        })
        .collect();
    let location_for = |id| {
        choices
            .iter()
            .find(|row| row.id == id)
            .map(|row| row.name.clone())
    };
    let (schedules, check) =
        browser_treatments::stock_schedules(tenant, &stock.medication, zone).await?;
    let records = active_assignments(tenant, medication_id)
        .order_by_asc(person_medication::Column::Position)
        .order_by_asc(person_medication::Column::Id)
        .all(tenant.transaction())
        .await?;
    let subjects = records
        .iter()
        .map(|row| row.person_id)
        .chain(schedules.iter().map(|row| row.person_id))
        .chain(history.iter().map(|row| row.subject));
    let people: HashMap<_, _> = access::person_queries::household_participants(household)
        .filter(person::Column::Id.is_in(subjects))
        .all(tenant.transaction())
        .await?
        .into_iter()
        .map(|row| (row.id, row))
        .collect();
    let mut current = disclosure(
        tenant,
        medication_id,
        &records,
        &history,
        check.current(tenant, &stock.medication),
    )?;
    if !dose_options.is_empty() {
        let options = dosage::Entity::find()
            .in_tenant(household)
            .filter(dosage::Column::MedicationId.eq(medication_id))
            .filter(dosage::Column::Id.is_in(dose_options.iter().map(|option| option.id)));
        current = current.and(all_current(options, dose_options.len())?);
    }
    let identity = page.finish_actor(current).await?;
    let dose_history = history
        .into_iter()
        .map(|row| {
            let take = row.take;
            Ok(DoseHistory {
                person_name: people
                    .get(&row.subject)
                    .ok_or(OperationError::Forbidden)?
                    .name
                    .clone(),
                amount: take.dose_amount.map(|value| value.normalize().to_string()),
                unit: take.dose_unit,
                location_name: take.taken_from_location_id.and_then(location_for),
                taken_at: take.taken_at,
                historical_entry: take.historical_entry,
            })
        })
        .collect::<Result<Vec<_>, OperationError>>()?;
    let detail = Detail {
        stock,
        assignments: assemble_sources(tenant, zone, records, schedules, &people),
        dose_options,
        dose_history,
        can_adjust: super::can_adjust(tenant),
        location_name,
    };
    Ok((
        DetailRead {
            detail,
            moved: moved_ids.and_then(|ids| moved_names(&choices, ids)),
            filter_location_name: filter.and_then(location_for),
        },
        identity,
    ))
}
