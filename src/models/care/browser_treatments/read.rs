use super::{
    CardKind, CardMedicine, CardSource, CardTreatment, Period, TreatmentCard, build_cards,
    load_medicines, load_periods,
};
use crate::models::{
    access::{self, TenantTransaction},
    care::{
        doses, medications,
        treatment_command::{AdministrationKind, DoseCycle, ScheduleType},
        treatments::projection,
    },
    entities::{medication, person_medication},
    errors::OperationError,
};
use chrono::Utc;
use chrono_tz::Tz;
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, QueryFilter, QueryOrder, QuerySelect, QueryTrait, Select,
    sea_query::{Asterisk, Expr, ExprTrait, Query},
};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

mod schedules;

pub(in crate::models::care) struct ReadCards {
    schedules: Vec<schedules::CardSchedule>,
    assignments: Vec<person_medication::Model>,
    medicines: BTreeMap<i64, medication::Model>,
    periods: Vec<Period>,
    app_zone: Tz,
}

pub(in crate::models::care) async fn read_cards(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<ReadCards, OperationError> {
    let executions = schedules::read(tenant, person_id).await?;
    let assignments = person_medication::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(person_medication::Column::PersonId.eq(person_id))
        .filter(person_medication::Column::RetiredAt.is_null())
        .order_by_asc(person_medication::Column::Position)
        .order_by_asc(person_medication::Column::Id)
        .all(tenant.transaction())
        .await?;
    let mut medicines = load_medicines(
        tenant,
        executions
            .iter()
            .map(schedules::Execution::medication_id)
            .chain(assignments.iter().map(|row| row.medication_id)),
    )
    .await?;
    let schedules = executions
        .into_iter()
        .filter_map(|execution| execution.project(&medicines).transpose())
        .collect::<Result<Vec<_>, _>>()?;
    let displayed_stock: HashSet<_> = schedules
        .iter()
        .filter_map(|source| match &source.medicine {
            CardMedicine::Stock(id) => Some(*id),
            CardMedicine::Prescription(_) => None,
        })
        .chain(assignments.iter().map(|row| row.medication_id))
        .collect();
    medicines.retain(|id, _| displayed_stock.contains(id));
    let periods = load_periods(
        tenant,
        schedules.iter().map(|source| source.row.id).collect(),
        assignments.iter().map(|row| row.id).collect(),
    )
    .await?;
    Ok(ReadCards {
        schedules,
        assignments,
        medicines,
        periods,
        app_zone: doses::app_zone(tenant.settings()),
    })
}

fn stock_identity(stock: &medication::Model) -> Condition {
    let mut identity = Condition::all()
        .add(medication::Column::Id.eq(stock.id))
        .add(medication::Column::PortableId.eq(&stock.portable_id));
    for (column, value) in [
        (medication::Column::DmdSystem, &stock.dmd_system),
        (
            medication::Column::DmdConceptClass,
            &stock.dmd_concept_class,
        ),
        (medication::Column::DmdCode, &stock.dmd_code),
        (medication::Column::DoseUnit, &stock.dose_unit),
    ] {
        identity = identity.add(match value {
            Some(value) => column.eq(value),
            None => column.is_null(),
        });
    }
    identity.add(match stock.dose_amount {
        Some(amount) => medication::Column::DoseAmount.eq(amount),
        None => medication::Column::DoseAmount.is_null(),
    })
}

fn visible<E: EntityTrait>(query: Select<E>, count: usize) -> Result<Expr, OperationError> {
    let count = i64::try_from(count).map_err(|_| OperationError::Unavailable)?;
    Ok(Expr::exists(
        query
            .select_only()
            .expr(Expr::val(1))
            .having(Expr::col(Asterisk).count().eq(count))
            .into_query(),
    ))
}

impl ReadCards {
    pub(in crate::models::care) fn disclosure(
        &self,
        tenant: &TenantTransaction,
    ) -> Result<Expr, OperationError> {
        let mut current = Expr::val(true);
        if !self.medicines.is_empty() {
            let identities = self
                .medicines
                .values()
                .fold(Condition::any(), |any, stock| {
                    any.add(stock_identity(stock))
                });
            let medicines = access::medication_scope(tenant).filter(identities);
            current = visible(medicines, self.medicines.len())?;
        }
        if !self.schedules.is_empty() {
            current = current.and(schedules::disclosure(tenant, &self.schedules)?);
        }
        if !self.assignments.is_empty() {
            let expected = Query::select()
                .column(Asterisk)
                .from_values(
                    self.assignments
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
            current = current.and(visible(assignments, self.assignments.len())?);
        }
        Ok(current)
    }

    pub(in crate::models::care) fn render(
        self,
        can_manage: bool,
        can_record: bool,
        zone: Tz,
        labels: &Value,
    ) -> Vec<TreatmentCard> {
        let reference_date = Utc::now().with_timezone(&self.app_zone).date_naive();
        let schedules = self.schedules.into_iter().map(|source| {
            let row = source.row;
            CardSource {
                source: CardTreatment {
                    id: row.id,
                    medicine: source.medicine,
                    active: projection::schedule_active(&row, reference_date),
                    paused: !row.active,
                    can_manage,
                    can_record,
                    dose_amount: row
                        .dose_amount
                        .map(|amount| medications::decimal_string(amount.to_string())),
                    dose_unit: row.dose_unit,
                    max_daily_doses: row.max_daily_doses,
                    min_hours_between_doses: row
                        .min_hours_between_doses
                        .map(|hours| hours.to_string()),
                    dose_cycle: row.dose_cycle.and_then(DoseCycle::from_database),
                    notes: row.notes,
                },
                kind: CardKind::Schedules,
                assignment_position: 0,
                schedule_type: Some(projection::schedule_type(row.schedule_type)),
                frequency: row.frequency,
                start_date: row.start_date.map(|day| day.to_string()),
                end_date: row.end_date.map(|day| day.to_string()),
            }
        });
        let assignments = self.assignments.into_iter().map(|row| CardSource {
            source: CardTreatment {
                id: row.id,
                medicine: CardMedicine::Stock(row.medication_id),
                active: row.active,
                paused: !row.active,
                can_manage,
                can_record,
                dose_amount: row
                    .dose_amount
                    .map(|amount| medications::decimal_string(amount.to_string())),
                dose_unit: row.dose_unit,
                max_daily_doses: row.max_daily_doses,
                min_hours_between_doses: row.min_hours_between_doses.map(|hours| hours.to_string()),
                dose_cycle: row.dose_cycle.and_then(DoseCycle::from_database),
                notes: row.notes,
            },
            kind: CardKind::Assignments,
            assignment_position: row.position,
            schedule_type: (row.administration_kind != AdministrationKind::Routine.database())
                .then_some(ScheduleType::AsNeeded),
            frequency: None,
            start_date: None,
            end_date: None,
        });
        build_cards(
            schedules.chain(assignments),
            self.medicines,
            self.periods,
            zone,
            labels,
        )
    }
}
