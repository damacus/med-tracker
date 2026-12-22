use super::{GuardianEligibility, LockedDeclarations};
use crate::models::{
    access::{self, TenantTransaction},
    entities::{account, carer_relationship as link, person},
    errors::OperationError,
};
use chrono::{DateTime, Utc};
use sea_orm::{
    ColumnTrait, ConnectionTrait,
    sea_query::{
        Alias, Expr, ExprTrait, JoinType, LockType, Order, Query, SelectStatement,
        extension::postgres::PgFunc,
    },
};

fn linked_declarations(tenant: &TenantTransaction) -> SelectStatement {
    Query::select()
        .from_as(
            (Alias::new("public"), Alias::new("guardian_declarations")),
            "declaration",
        )
        .join(
            JoinType::InnerJoin,
            link::Entity,
            Expr::col(("declaration", "id"))
                .equals(link::Column::GuardianDeclarationId.as_column_ref())
                .and(
                    Expr::col(("declaration", "guardian_person_id"))
                        .equals(link::Column::CarerId.as_column_ref()),
                )
                .and(
                    Expr::col(("declaration", "subject_person_id"))
                        .equals(link::Column::PatientId.as_column_ref()),
                ),
        )
        .and_where(link::Column::HouseholdId.eq(tenant.scope().household_id))
        .and_where(link::Column::CarerId.eq(tenant.membership().person_id))
        .and_where(link::Column::Active.eq(true))
        .and_where(
            link::Column::PatientId.in_subquery(access::participating_people(tenant.membership())),
        )
        .and_where(Expr::col(("declaration", "withdrawn_at")).is_null())
        .and_where(Expr::col(("declaration", "superseded_at")).is_null())
        .to_owned()
}

pub(in crate::models::care) async fn lock<'a>(
    tenant: &'a TenantTransaction,
    subjects: &[i64],
) -> Result<LockedDeclarations<'a>, OperationError> {
    let query = linked_declarations(tenant)
        .column(("declaration", "id"))
        .and_where(link::Column::PatientId.is_in(subjects.iter().copied()))
        .order_by(("declaration", "id"), Order::Asc)
        .lock_with_tables(LockType::Share, ["declaration"])
        .to_owned();
    let ids = tenant
        .transaction()
        .query_all(&query)
        .await?
        .iter()
        .map(|row| row.try_get::<i64>("", "id"))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(LockedDeclarations { tenant, ids })
}

impl LockedDeclarations<'_> {
    pub(in crate::models::care) fn current_subjects(&self) -> Expr {
        if self.ids.is_empty() {
            return Expr::val(Option::<Vec<i64>>::None);
        }
        let current = linked_declarations(self.tenant)
            .expr(PgFunc::array_agg(Expr::col(
                link::Column::PatientId.as_column_ref(),
            )))
            .and_where(Expr::col(("declaration", "id")).is_in(self.ids.iter().copied()))
            .to_owned();
        Expr::SubQuery(None, Box::new(current.into()))
    }
}

pub(in crate::models::care) fn eligible(
    guardian: &person::Model,
    subject: &person::Model,
    checked_at: DateTime<Utc>,
    owner: &account::Model,
    settings: Option<&serde_json::Value>,
) -> Result<bool, OperationError> {
    if guardian.id != owner.person_id
        || guardian.person_type != 0
        || !guardian.has_capacity
        || subject.has_capacity
    {
        return Ok(false);
    }
    GuardianEligibility {
        checked_at,
        guardian_birth: guardian.date_of_birth,
        subject_kind: subject.person_type,
        subject_birth: subject.date_of_birth,
    }
    .allows_management(owner, settings)
}
