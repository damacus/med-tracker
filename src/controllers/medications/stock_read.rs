use super::*;
use crate::{
    controllers::shell::{self, DeferredShell, ReadQuery, ShellData},
    models::{care::stock_check::disclosure::Subjects, identity::browser::BrowserPage},
};

#[derive(serde::Deserialize)]
pub(in crate::controllers) struct NoFilters {}

impl ReadQuery for NoFilters {
    const GET_LOOKUP: MembershipLookup = MembershipLookup::Standard;
}

pub(in crate::controllers) enum Read {
    Page(Box<(BrowserPage, DeferredShell)>),
    Fallback(Box<TenantTransaction>),
}

impl Read {
    pub(in crate::controllers) async fn start(
        ctx: &AppContext,
        session: &Session<SessionPgPool>,
        slug: &str,
        id: String,
        deferred: Option<DeferredShell>,
    ) -> std::result::Result<Self, Box<Response>> {
        if let Some(shell) = deferred {
            let page = shell::start_page(ctx, session, slug, id).await?;
            Ok(Self::Page(Box::new((page, shell))))
        } else {
            let (_, tenant) = begin(ctx, session, slug, &id)
                .await
                .map_err(authentication_error)?;
            Ok(Self::Fallback(Box::new(tenant)))
        }
    }

    pub(in crate::controllers) fn tenant(&self) -> &TenantTransaction {
        match self {
            Self::Page(pair) => &pair.0.tenant,
            Self::Fallback(tenant) => tenant,
        }
    }

    pub(in crate::controllers) async fn finish(
        self,
        view: &mut TeraView,
        slug: &str,
        token: &CsrfToken,
        subjects: Subjects,
    ) -> std::result::Result<TenantTransaction, Box<Response>> {
        match self {
            Self::Fallback(tenant) => Ok(*tenant),
            Self::Page(pair) => {
                let (page, shell) = *pair;
                let identity = subjects.finish(&page).await.map_err(operation_error)?;
                let (tenant, layout) = ShellData::from_page(page, identity);
                shell.attach(view, slug, token, layout)?;
                Ok(tenant)
            }
        }
    }
}
