use super::*;
use crate::controllers::shell::{DeferredShell, ReadQuery, ShellData};
use crate::models::{
    access::MembershipLookup,
    identity::browser::{BrowserPage, finish_subject_page},
    profile::shell_identity::ShellIdentity,
};
use sea_orm::sea_query::Expr;

#[derive(Deserialize)]
pub(super) struct Empty {}

impl ReadQuery for Empty {
    const GET_LOOKUP: MembershipLookup = MembershipLookup::BrowserRead;
}

pub(super) async fn subject(
    tenant: &TenantTransaction,
    id: i64,
) -> Result<person::Model, OperationError> {
    let person = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.eq(id))
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    if !access::can_access_loaded_person(tenant, &person, PersonAccess::Manage).await? {
        return Err(OperationError::NotFound);
    }
    Ok(person)
}

pub(super) async fn managed(
    page: &BrowserPage,
    id: i64,
    records: Expr,
) -> Result<ShellIdentity, OperationError> {
    let presentation = finish_subject_page(page, id, records).await?;
    if !presentation.can_manage {
        return Err(OperationError::Forbidden);
    }
    Ok(presentation.shell_identity)
}

pub(super) async fn finish(
    page: BrowserPage,
    identity: ShellIdentity,
    deferred: Option<DeferredShell>,
    view: &mut TeraView,
    slug: &str,
    token: &CsrfToken,
) -> Result<(), OperationError> {
    let (tenant, layout) = ShellData::from_page(page, identity);
    if let Some(shell) = deferred {
        shell
            .attach(view, slug, token, layout)
            .map_err(|_| OperationError::Unavailable)?;
    }
    tenant.commit().await?;
    Ok(())
}
