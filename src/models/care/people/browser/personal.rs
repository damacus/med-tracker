use super::*;
use crate::models::identity::browser::BrowserPage;

pub(in crate::models::care) async fn subject(
    page: &BrowserPage,
    id: &str,
) -> Result<person::Model, OperationError> {
    let tenant = &page.tenant;
    let record = super::super::projection::selected_query(tenant, id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    if !access::can_access_loaded_person(tenant, &record, PersonAccess::View).await? {
        return Err(OperationError::Forbidden);
    }
    Ok(record)
}

pub(in crate::models::care) fn person(page: &BrowserPage, record: &person::Model) -> Person {
    let today = Utc::now()
        .with_timezone(&page.principal.time_zone())
        .date_naive();
    super::super::projection::value(record, today, None)
}

pub(in crate::models::care) fn current(
    tenant: &TenantTransaction,
    record: &person::Model,
) -> Result<sea_orm::sea_query::Expr, OperationError> {
    page::disclosure(tenant, std::slice::from_ref(record), true)
}
