use super::{SearchResult, Target, sources};
use crate::models::{
    access::{self, TenantTransaction},
    care::dose_occurrences::SourceKey,
    entities::{medication, person, person_medication, schedule},
    errors::OperationError,
    ids::{MedicationId, PersonId},
};
use sea_orm::{
    ColumnTrait, EntityTrait, QueryFilter, QuerySelect, QueryTrait, Select,
    sea_query::{Asterisk, Expr, ExprTrait, Query},
};
use std::collections::HashSet;

pub(super) fn actor(tenant: &TenantTransaction, row: &person::Model) -> Expr {
    let birth = match row.date_of_birth {
        Some(date) => person::Column::DateOfBirth.eq(date),
        None => person::Column::DateOfBirth.is_null(),
    };
    Expr::exists(
        access::person_queries::household_people(tenant.scope())
            .select_only()
            .column(person::Column::Id)
            .filter(person::Column::Id.eq(row.id))
            .filter(person::Column::PersonType.eq(row.person_type))
            .filter(birth)
            .into_query(),
    )
}

fn visible<E: EntityTrait>(rows: Select<E>, expected: usize) -> Result<Expr, OperationError> {
    let count = i64::try_from(expected).map_err(|_| OperationError::Unavailable)?;
    Ok(Expr::exists(
        rows.select_only()
            .expr(Expr::val(1))
            .having(Expr::col(Asterisk).count().eq(count))
            .into_query(),
    ))
}

pub(super) fn results(
    tenant: &TenantTransaction,
    viewer: &person::Model,
    results: &[SearchResult],
) -> Result<Expr, OperationError> {
    let mut people = HashSet::new();
    let mut medicines = HashSet::new();
    let mut schedules = Vec::new();
    let mut assignments = Vec::new();
    for result in results {
        match result.target {
            Target::Command | Target::Location => {}
            Target::Person(person) => {
                people.insert(person);
            }
            Target::Medication(medicine) => {
                medicines.insert(medicine);
            }
            Target::Source {
                key,
                person,
                medication,
                updated_at,
            } => {
                people.insert(person);
                medicines.insert(medication);
                let record = (key.id(), person.get(), medication.get(), updated_at);
                match key {
                    SourceKey::Schedule(_) => schedules.push(record),
                    SourceKey::Assignment(_) => assignments.push(record),
                }
            }
        }
    }
    let mut current = actor(tenant, viewer);
    if !people.is_empty() {
        let rows = access::person_queries::household_people(tenant.scope())
            .filter(person::Column::Id.eq_any(people.iter().copied().map(PersonId::get)));
        current = current.and(visible(rows, people.len())?);
    }
    if !medicines.is_empty() {
        let rows = access::medication_scope(tenant).filter(
            medication::Column::Id.eq_any(medicines.iter().copied().map(MedicationId::get)),
        );
        current = current.and(visible(rows, medicines.len())?);
    }
    if !schedules.is_empty() {
        let expected = Query::select()
            .column(Asterisk)
            .from_values(schedules.iter().copied(), "displayed_schedules")
            .to_owned();
        let rows = access::schedule_scope(tenant).filter(
            Expr::tuple([
                Expr::col(schedule::Column::Id.as_column_ref()),
                Expr::col(schedule::Column::PersonId.as_column_ref()),
                Expr::col(schedule::Column::MedicationId.as_column_ref()),
                Expr::col(schedule::Column::UpdatedAt.as_column_ref()),
            ])
            .in_subquery(expected),
        );
        current = current.and(visible(rows, schedules.len())?);
    }
    if !assignments.is_empty() {
        let expected = Query::select()
            .column(Asterisk)
            .from_values(assignments.iter().copied(), "displayed_assignments")
            .to_owned();
        let rows = sources::assignments(tenant).filter(
            Expr::tuple([
                Expr::col(person_medication::Column::Id.as_column_ref()),
                Expr::col(person_medication::Column::PersonId.as_column_ref()),
                Expr::col(person_medication::Column::MedicationId.as_column_ref()),
                Expr::col(person_medication::Column::UpdatedAt.as_column_ref()),
            ])
            .in_subquery(expected),
        );
        current = current.and(visible(rows, assignments.len())?);
    }
    Ok(current)
}
