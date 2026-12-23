use super::*;
use crate::views::{
    PaginationMeta,
    treatments::{Assignment, AssignmentResponse, TreatmentCollection},
};
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    Condition, QueryTrait,
    sea_query::{Asterisk, Expr, ExprTrait},
};
use serde::Deserialize;

#[derive(Default, Deserialize)]
pub struct Pagination {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    pub updated_since: Option<String>,
}
fn scope(tenant: &TenantTransaction) -> sea_orm::Select<person_medication::Entity> {
    person_medication::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(person_medication::Column::RetiredAt.is_null())
        .filter(
            person_medication::Column::PersonId
                .in_subquery(access::participating_people(tenant.membership())),
        )
}
pub(crate) async fn wizard_assignment_names(
    tenant: &TenantTransaction,
    people: &[person::Model],
) -> Result<(std::collections::BTreeMap<i64, Vec<String>>, Expr), OperationError> {
    access::recheck(tenant).await?;
    let mut visible = Vec::new();
    for subject in people {
        if access::can_access_loaded_person(tenant, subject, PersonAccess::View).await? {
            visible.push(subject.id);
        }
    }
    let assignments = scope(tenant)
        .filter(person_medication::Column::PersonId.is_in(visible))
        .filter(person_medication::Column::Active.eq(true))
        .order_by_asc(person_medication::Column::Position)
        .order_by_asc(person_medication::Column::Id)
        .all(tenant.transaction())
        .await?;
    let medicines: std::collections::HashMap<_, _> = access::medication_scope(tenant)
        .filter(medication::Column::Id.is_in(assignments.iter().map(|row| row.medication_id)))
        .all(tenant.transaction())
        .await?
        .into_iter()
        .filter_map(|row| {
            let id = row.id;
            row.friendly_name
                .filter(|name| !name.trim().is_empty())
                .or(row.name)
                .filter(|name| !name.trim().is_empty())
                .map(|name| (id, name))
        })
        .collect();
    let mut expected = Condition::any();
    let mut count = 0_i64;
    let mut names = std::collections::BTreeMap::<_, Vec<_>>::new();
    for row in assignments {
        if let Some(name) = medicines.get(&row.medication_id) {
            expected = expected.add(
                Condition::all()
                    .add(person_medication::Column::Id.eq(row.id))
                    .add(person_medication::Column::PersonId.eq(row.person_id))
                    .add(person_medication::Column::MedicationId.eq(row.medication_id)),
            );
            count += 1;
            names.entry(row.person_id).or_default().push(name.clone());
        }
    }
    let disclosure = if count == 0 {
        Expr::val(true)
    } else {
        let visible = access::medication_scope(tenant)
            .select_only()
            .column(medication::Column::Id)
            .into_query();
        Expr::exists(
            scope(tenant)
                .filter(person_medication::Column::Active.eq(true))
                .filter(person_medication::Column::MedicationId.in_subquery(visible))
                .filter(expected)
                .select_only()
                .expr(Expr::val(1))
                .having(Expr::col(Asterisk).count().eq(count))
                .into_query(),
        )
    };
    Ok((names, disclosure))
}

pub async fn list(
    tenant: &TenantTransaction,
    page: Pagination,
) -> Result<TreatmentCollection<Assignment>, OperationError> {
    access::recheck(tenant).await?;
    let number = page.page.unwrap_or(1);
    let per_page = page.per_page.unwrap_or(20);
    if number < 1 || !(1..=100).contains(&per_page) {
        return Err(invalid());
    }
    let mut query = scope(tenant);
    if let Some(value) = page.updated_since {
        let value = chrono::DateTime::parse_from_rfc3339(&value)
            .map(|value| value.naive_utc())
            .map_err(|_| invalid())?;
        query = query.filter(person_medication::Column::UpdatedAt.gte(value));
    }
    let count = query.clone().count(tenant.transaction()).await?;
    let rows = query
        .order_by_asc(person_medication::Column::Id)
        .limit(per_page as u64)
        .offset(number.saturating_sub(1).saturating_mul(per_page) as u64)
        .all(tenant.transaction())
        .await?;
    let data = super::super::treatments::projection::serialize_assignments(
        tenant.transaction(),
        tenant,
        rows,
    )
    .await?;
    Ok(TreatmentCollection {
        data,
        meta: PaginationMeta {
            page: number,
            per_page,
            total_count: count,
        },
    })
}
pub(super) async fn find(
    tenant: &TenantTransaction,
    id: &str,
    lock: bool,
) -> Result<person_medication::Model, OperationError> {
    access::recheck(tenant).await?;
    let query = scope(tenant);
    let query = if let Ok(id) = id.parse::<i64>() {
        query.filter(person_medication::Column::Id.eq(id))
    } else {
        query.filter(person_medication::Column::PortableId.eq(id))
    };
    let query = if lock { query.lock_exclusive() } else { query };
    let row = query
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    if !access::can_access_person(tenant, row.person_id, PersonAccess::View).await? {
        return Err(OperationError::NotFound);
    }
    Ok(row)
}
pub async fn read(
    tenant: &TenantTransaction,
    id: &str,
) -> Result<(AssignmentResponse, String), OperationError> {
    project(tenant, find(tenant, id, false).await?).await
}
pub(super) async fn project(
    tenant: &TenantTransaction,
    row: person_medication::Model,
) -> Result<(AssignmentResponse, String), OperationError> {
    let rows = super::super::treatments::projection::serialize_assignments(
        tenant.transaction(),
        tenant,
        vec![row],
    )
    .await?;
    let body = AssignmentResponse {
        data: rows.into_iter().next().ok_or(OperationError::NotFound)?,
    };
    let etag = crate::views::canonical_etag(&body)?;
    Ok((body, etag))
}
