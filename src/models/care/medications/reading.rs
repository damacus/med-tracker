use super::{database_error, projection, validation};
use crate::models::{
    access::{self, TenantTransaction},
    entities::medication,
    errors::OperationError,
};
use crate::views::{PaginationMeta, medications::MedicationCollectionResponse};
use chrono::NaiveDateTime;
use sea_orm::{ColumnTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect};

pub(crate) async fn form_medication(
    tenant: &TenantTransaction,
    id: &str,
) -> Result<medication::Model, OperationError> {
    access::recheck(tenant).await?;
    super::visible_medication(tenant, id)
        .await?
        .ok_or(OperationError::NotFound)
}

pub async fn list(
    tenant: &TenantTransaction,
    page: i64,
    per_page: i64,
    updated_since: Option<NaiveDateTime>,
) -> Result<MedicationCollectionResponse, OperationError> {
    access::recheck(tenant).await?;
    if page < 1 || !(1..=100).contains(&per_page) {
        return Err(validation("Invalid pagination"));
    }
    super::super::person_schedules::projection::refresh(tenant).await?;
    let mut query = access::medication_scope(tenant);
    if let Some(timestamp) = updated_since {
        query = query.filter(medication::Column::UpdatedAt.gte(timestamp));
    }
    let count = query
        .clone()
        .count(tenant.transaction())
        .await
        .map_err(database_error)?;
    let records = query
        .order_by_asc(medication::Column::Id)
        .limit(per_page as u64)
        .offset(page.saturating_sub(1).saturating_mul(per_page) as u64)
        .all(tenant.transaction())
        .await
        .map_err(database_error)?;
    let data = projection::serialize_many(tenant.transaction(), records, tenant.settings()).await?;
    Ok(MedicationCollectionResponse {
        data,
        meta: PaginationMeta {
            page,
            per_page,
            total_count: count,
        },
    })
}
