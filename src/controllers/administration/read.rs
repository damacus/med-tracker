use super::*;
use crate::controllers::shell::{DeferredShell, ReadQuery, ShellData};
use crate::models::identity::browser::{self, BrowserPage, BrowserPrincipal};
use sea_orm::sea_query::Expr;

#[derive(serde::Deserialize)]
pub(in crate::controllers) struct Filters {}
impl ReadQuery for Filters {
    const USE_DECODED_HOUSEHOLD: bool = true;
    const GET_LOOKUP: crate::models::access::MembershipLookup =
        crate::models::access::MembershipLookup::Standard;
}

pub(in crate::controllers) enum Admission {
    Page(Box<BrowserPage>, DeferredShell),
    Original(Box<(BrowserPrincipal, TenantTransaction)>),
}

impl Admission {
    pub(in crate::controllers) async fn begin(
        ctx: &AppContext,
        session: &Session<SessionPgPool>,
        slug: &str,
        request_id: &str,
        shell: Option<DeferredShell>,
    ) -> Result<Self, AuthenticationError> {
        if let Some(shell) = shell {
            let page = browser::begin_browser_page(
                &ctx.db,
                session,
                slug,
                request_id.to_owned(),
                ctx.config.settings.as_ref(),
            )
            .await?;
            Ok(Self::Page(Box::new(page), shell))
        } else {
            let (principal, tenant) = begin(ctx, session, slug, request_id).await?;
            Ok(Self::Original(Box::new((principal, tenant))))
        }
    }
    pub(in crate::controllers) fn parts(&self) -> (&BrowserPrincipal, &TenantTransaction) {
        match self {
            Self::Page(page, _) => (&page.principal, &page.tenant),
            Self::Original(pair) => (&pair.0, &pair.1),
        }
    }
    pub(in crate::controllers) async fn finish(
        self,
        view: &TeraView,
        token: &CsrfToken,
        slug: &str,
        language: &str,
        disclosure: Expr,
    ) -> Result<Option<TeraView>, Box<Response>> {
        let error = |error| Box::new(presentation_error(view, language, error));
        let (tenant, attached) = match self {
            Self::Page(page, shell) => {
                let identity = page.finish_actor(disclosure).await.map_err(error)?;
                let (tenant, layout) = ShellData::from_page(*page, identity);
                (tenant, Some(shell.attached(view, slug, token, layout)?))
            }
            Self::Original(pair) => (pair.1, None),
        };
        tenant.commit().await.map_err(error)?;
        Ok(attached)
    }
}

pub(super) struct Workspace {
    pub cards: HashMap<String, administration::overview::Card>,
    pub status: Option<crate::controllers::platform::ServiceStatus>,
    pub disclosure: Expr,
}

impl Workspace {
    pub fn empty() -> Self {
        Self {
            cards: HashMap::new(),
            status: None,
            disclosure: Expr::val(true),
        }
    }
}

impl Admission {
    pub(super) async fn workspace(
        self,
        ctx: &AppContext,
        session: &Session<SessionPgPool>,
        slug: &str,
        request_id: &str,
    ) -> Result<(Self, Workspace), OperationError> {
        use sea_orm::sea_query::ExprTrait;
        let mut workspace = Workspace::empty();
        let Self::Page(page, shell) = self else {
            return Err(OperationError::Forbidden);
        };
        if page.households.len() == 1 && !page.system_administrator {
            return Ok((Self::Page(page, shell), workspace));
        }
        if !administration::can_manage(&page.tenant).await? {
            return Err(OperationError::Forbidden);
        }
        let mut scope = page.tenant.scope().clone();
        let member = page.tenant.membership().clone();
        page.tenant.commit().await?;
        for household in &page.households {
            if household.id == member.household_id {
                continue;
            }
            scope.household_id = household.id;
            if let Some((card, guard)) = administration::overview::extra_card(
                &ctx.db,
                &scope,
                ctx.config.settings.as_ref(),
                &page.principal,
                member.person_id,
            )
            .await?
            {
                if card.slug != household.slug || card.name != household.name {
                    return Err(OperationError::Forbidden);
                }
                workspace.cards.insert(card.slug.clone(), card);
                workspace.disclosure = workspace.disclosure.and(guard);
            }
        }
        if page.system_administrator {
            let tx = crate::models::platform::begin(&ctx.db).await?;
            workspace.status = Some(
                crate::controllers::platform::service_status(ctx, &tx, page.principal.account_id())
                    .await?,
            );
            tx.commit().await?;
        }
        let current = browser::begin_browser_page(
            &ctx.db,
            session,
            slug,
            request_id.to_owned(),
            ctx.config.settings.as_ref(),
        )
        .await
        .map_err(|error| match error {
            AuthenticationError::Unavailable => OperationError::Unavailable,
            AuthenticationError::Unauthenticated => OperationError::Unauthenticated,
            _ => OperationError::Forbidden,
        })?;
        if current.principal.account_id() != page.principal.account_id()
            || current.tenant.membership() != &member
            || current.households != page.households
            || current.system_administrator != page.system_administrator
            || current.active_household != page.active_household
        {
            return Err(OperationError::Forbidden);
        }
        Ok((Self::Page(Box::new(current), shell), workspace))
    }
}
