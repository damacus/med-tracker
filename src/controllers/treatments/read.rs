use super::*;
use crate::controllers::shell::{self, DeferredShell, ReadQuery, ShellData};
use crate::models::{
    access::{MembershipLookup, TenantTransaction},
    care::browser_treatments::TreatmentPage,
};

#[derive(Deserialize)]
pub(super) struct Empty {}

impl ReadQuery for Empty {
    const GET_LOOKUP: MembershipLookup = MembershipLookup::Standard;
}
impl ReadQuery for Pagination {
    const GET_LOOKUP: MembershipLookup = MembershipLookup::Standard;
}
impl ReadQuery for NewTreatmentQuery {
    const GET_LOOKUP: MembershipLookup = MembershipLookup::Standard;
}

pub(in crate::controllers) async fn start(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    slug: &str,
    person: &str,
    id: String,
) -> Result<TreatmentPage, Box<Response>> {
    let page = shell::start_page(ctx, session, slug, id).await?;
    TreatmentPage::start(page, person)
        .await
        .map_err(|error| Box::new(browser::operation_error(error)))
}

pub(in crate::controllers) async fn finish(
    page: TreatmentPage,
    deferred: Option<DeferredShell>,
    view: &mut TeraView,
    slug: &str,
    token: &CsrfToken,
) -> Result<TenantTransaction, Box<Response>> {
    let (page, identity) = page
        .finish()
        .await
        .map_err(|error| Box::new(browser::operation_error(error)))?;
    let (tenant, layout) = ShellData::from_page(page, identity);
    if let Some(shell) = deferred {
        shell.attach(view, slug, token, layout)?;
    }
    Ok(tenant)
}

pub(in crate::controllers) async fn commit(
    tenant: TenantTransaction,
    response: Response,
) -> Response {
    if response.status().is_success() && tenant.commit().await.is_err() {
        return browser::unavailable();
    }
    response
}
