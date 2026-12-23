use super::CardMedicine;
use crate::models::{
    access::{self, TenantTransaction},
    care::person_schedules::{self, projection},
    entities::{
        medication, person_schedule, schedule, shared_execution, shared_schedule, sharing_approval,
    },
    errors::OperationError,
};
use chrono::NaiveDateTime;
use sea_orm::{
    ColumnTrait, Condition, FromQueryResult, IdenStatic, IntoActiveModel, Iterable, QueryFilter,
    QueryOrder, QuerySelect, QueryTrait, Select, TryIntoModel,
    sea_query::{Asterisk, Expr, ExprTrait, JoinType, Query},
};
use std::collections::BTreeMap;

pub(super) struct CardSchedule {
    pub(super) row: schedule::Model,
    pub(super) medicine: CardMedicine,
    persisted_at: NaiveDateTime,
    persisted_revision: Option<i64>,
    link_approval: Option<i64>,
}

#[derive(FromQueryResult)]
pub(super) struct Execution {
    #[sea_orm(nested)]
    local: schedule::Model,
    #[sea_orm(nested(prefix = "state_"))]
    state: Option<shared_schedule::Model>,
    #[sea_orm(nested(prefix = "private_"))]
    origin: Option<person_schedule::Model>,
    link_approval: Option<i64>,
    current_approval: Option<i64>,
}

fn approval() -> Expr {
    Expr::col(schedule::Column::SharingApprovalId.as_column_ref()).if_null(Expr::col(
        shared_execution::Column::ApprovalId.as_column_ref(),
    ))
}

fn scope(tenant: &TenantTransaction) -> Select<schedule::Entity> {
    let mut sources = access::schedule_scope(tenant);
    QueryTrait::query(&mut sources)
        .join(
            JoinType::LeftJoin,
            shared_execution::Entity,
            Condition::all()
                .add(
                    Expr::col(shared_execution::Column::ScheduleId.as_column_ref())
                        .equals(schedule::Column::Id.as_column_ref()),
                )
                .add(shared_execution::Column::HouseholdId.eq(tenant.scope().household_id)),
        )
        .join(
            JoinType::LeftJoin,
            sharing_approval::Entity,
            Condition::all()
                .add(approval().equals(sharing_approval::Column::Id.as_column_ref()))
                .add(sharing_approval::Column::HouseholdId.eq(tenant.scope().household_id))
                .add(
                    Expr::col(sharing_approval::Column::PersonId.as_column_ref())
                        .equals(schedule::Column::PersonId.as_column_ref()),
                )
                .add(sharing_approval::Column::EndedAt.is_null()),
        )
        .join(
            JoinType::LeftJoin,
            shared_schedule::Entity,
            Condition::all()
                .add(
                    Expr::col(shared_schedule::Column::Id.as_column_ref())
                        .equals(schedule::Column::PersonScheduleId.as_column_ref()),
                )
                .add(
                    Expr::col(shared_schedule::Column::PersonId.as_column_ref())
                        .equals(schedule::Column::PersonId.as_column_ref()),
                ),
        )
        .join(
            JoinType::LeftJoin,
            person_schedule::Entity,
            Condition::all()
                .add(schedule::Column::CanonicalOrigin.eq(true))
                .add(
                    Expr::col(person_schedule::Column::Id.as_column_ref())
                        .equals(schedule::Column::PersonScheduleId.as_column_ref()),
                )
                .add(
                    Expr::col(person_schedule::Column::PersonId.as_column_ref())
                        .equals(schedule::Column::PersonId.as_column_ref()),
                )
                .add(person_schedule::Column::OriginHouseholdId.eq(tenant.scope().household_id))
                .add(
                    Expr::col(person_schedule::Column::OriginScheduleId.as_column_ref())
                        .equals(schedule::Column::Id.as_column_ref()),
                ),
        );
    sources
}

pub(super) async fn read(
    tenant: &TenantTransaction,
    filter: Expr,
) -> Result<Vec<Execution>, OperationError> {
    window(tenant, filter, None).await
}

pub(super) async fn window(
    tenant: &TenantTransaction,
    filter: Expr,
    offset: Option<u64>,
) -> Result<Vec<Execution>, OperationError> {
    let mut query = scope(tenant)
        .filter(filter)
        .order_by_asc(schedule::Column::Id)
        .column_as(shared_execution::Column::ApprovalId, "link_approval")
        .column_as(sharing_approval::Column::Id, "current_approval");
    if let Some(offset) = offset {
        query = query.offset(offset).limit(21);
    }
    for column in shared_schedule::Column::iter() {
        query = query.column_as(column, format!("state_{}", column.as_str()));
    }
    for column in person_schedule::Column::iter() {
        query = query.column_as(column, format!("private_{}", column.as_str()));
    }
    Ok(query
        .into_model::<Execution>()
        .all(tenant.transaction())
        .await?)
}

impl Execution {
    pub(super) fn medication_id(&self) -> i64 {
        self.local.medication_id
    }

    pub(super) fn project(
        self,
        medicines: &BTreeMap<i64, medication::Model>,
    ) -> Result<Option<CardSchedule>, OperationError> {
        let persisted_at = self.local.updated_at;
        let persisted_revision = self.local.clinical_revision;
        let mut medicine = CardMedicine::Stock(self.local.medication_id);
        let row = if self.local.person_schedule_id.is_some() {
            if self.local.sharing_approval_id.or(self.link_approval) != self.current_approval {
                return Err(OperationError::Forbidden);
            }
            let state = self.state.ok_or(OperationError::NotFound)?;
            let stock = medicines
                .get(&self.local.medication_id)
                .ok_or(OperationError::Forbidden)?;
            let origin = self.local.canonical_origin;
            let mut next = self.local.into_active_model();
            let (matches, prescribed) = if origin {
                let canonical = self.origin.ok_or(OperationError::NotFound)?;
                if canonical.clinical_revision != state.clinical_revision {
                    return Err(OperationError::Unavailable);
                }
                person_schedules::project_clinical(&canonical, &mut next);
                (
                    person_schedules::stock_matches(&canonical, stock),
                    canonical.medicine_name,
                )
            } else {
                projection::project(&state, &mut next);
                (
                    projection::stock_matches(&state, stock),
                    state.medicine_name,
                )
            };
            let mut row = next
                .try_into_model()
                .map_err(|_| OperationError::Unavailable)?;
            if row.retired_at.is_some() || state.retired_at.is_some() {
                return Ok(None);
            }
            if !matches {
                let Some(name) = prescribed.filter(|name| !name.trim().is_empty()) else {
                    return Ok(None);
                };
                medicine = CardMedicine::Prescription(name);
            }
            row.active &= state.active
                && state.pause_started_at.is_none()
                && state.pause_instance_id.is_none();
            row
        } else {
            self.local
        };
        Ok(Some(CardSchedule {
            row,
            medicine,
            persisted_at,
            persisted_revision,
            link_approval: self.link_approval,
        }))
    }
}

pub(super) fn disclosure(
    tenant: &TenantTransaction,
    cards: &[CardSchedule],
) -> Result<Expr, OperationError> {
    let expected = Query::select()
        .column(Asterisk)
        .from_values(
            cards.iter().map(|card| {
                let row = &card.row;
                (
                    row.id,
                    row.person_id,
                    row.medication_id,
                    card.persisted_at,
                    row.person_schedule_id.as_deref().unwrap_or_default(),
                    card.persisted_revision.unwrap_or(-1),
                    row.canonical_origin,
                    row.sharing_approval_id.unwrap_or(-1),
                    card.link_approval.unwrap_or(-1),
                    row.person_schedule_id
                        .as_ref()
                        .and(row.clinical_revision)
                        .unwrap_or(-1),
                )
            }),
            "displayed_schedules",
        )
        .to_owned();
    let schedules = scope(tenant)
        .filter(
            Expr::tuple([
                Expr::col(schedule::Column::Id.as_column_ref()),
                Expr::col(schedule::Column::PersonId.as_column_ref()),
                Expr::col(schedule::Column::MedicationId.as_column_ref()),
                Expr::col(schedule::Column::UpdatedAt.as_column_ref()),
                schedule::Column::PersonScheduleId.if_null(""),
                schedule::Column::ClinicalRevision.if_null(-1_i64),
                Expr::col(schedule::Column::CanonicalOrigin.as_column_ref()),
                schedule::Column::SharingApprovalId.if_null(-1_i64),
                shared_execution::Column::ApprovalId.if_null(-1_i64),
                shared_schedule::Column::ClinicalRevision.if_null(-1_i64),
            ])
            .in_subquery(expected),
        )
        .filter(
            approval()
                .is_null()
                .or(sharing_approval::Column::Id.is_not_null()),
        )
        .filter(shared_schedule::Column::RetiredAt.is_null())
        .filter(
            schedule::Column::PersonScheduleId
                .is_null()
                .or(schedule::Column::CanonicalOrigin.eq(false))
                .or(
                    Expr::col(person_schedule::Column::ClinicalRevision.as_column_ref())
                        .equals(shared_schedule::Column::ClinicalRevision.as_column_ref())
                        .and(person_schedule::Column::RetiredAt.is_null()),
                ),
        );
    super::visible(schedules, cards.len())
}
