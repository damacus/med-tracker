use super::*;
use crate::models::identity::browser::{HistoryBinding, begin_history_page};

pub(in crate::controllers) struct GuardianView(pub ShellView, Option<HistoryBinding>);

impl FromRequestParts<AppContext> for GuardianView {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppContext,
    ) -> std::result::Result<Self, Response> {
        let mut view = own_view(parts, state).await?;
        let requested =
            url::form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
                .find(|(key, _)| key == "household")
                .map(|(_, value)| value.into_owned());
        let session = Session::<SessionPgPool>::from_request_parts(parts, state)
            .await
            .map_err(|_| unavailable())?;
        let id = parts
            .extensions
            .get::<loco_rs::controller::middleware::request_id::LocoRequestId>()
            .map(|id| id.get().to_owned())
            .unwrap_or_default();
        let page = match begin_history_page(
            &state.db,
            &session,
            id,
            state.config.settings.as_ref(),
            requested.as_deref(),
        )
        .await
        {
            Ok(value) => value,
            Err(error) => optional_shell_error(error).map_err(|response| *response)?,
        };
        let Some(page) = page else {
            return Ok(Self(view, None));
        };
        let slug = page
            .households
            .iter()
            .find(|h| h.id == page.tenant.scope().household_id)
            .ok_or_else(unavailable)?
            .slug
            .clone();
        let token = CsrfToken::from_request_parts(parts, state)
            .await
            .map_err(|_| unavailable())?;
        let (identity, binding) = page.history_layout(None).await.map_err(operation_error)?;
        let (tenant, layout) = ShellData::from_page(page, identity);
        view.shell = Some(
            layout
                .into_context(&parts.headers, &slug, parts.uri.path(), &token)
                .map_err(|response| *response)?,
        );
        tenant.commit().await.map_err(operation_error)?;
        Ok(Self(view, Some(binding)))
    }
}

impl GuardianView {
    pub(in crate::controllers) async fn verify_sharing(
        &mut self,
        principal: &BrowserPrincipal,
        transaction: &sea_orm::DatabaseTransaction,
        shares: &[crate::models::care::person_schedules::sharing::GuardianShare],
    ) -> std::result::Result<(), OperationError> {
        let disclosure =
            crate::models::care::person_schedules::sharing::guardian_disclosure(shares)?;
        if let Some(binding) = &mut self.1 {
            binding.require(disclosure);
            return self.verify(principal, transaction).await;
        }
        if self.0.shell.is_some() {
            return Err(OperationError::Forbidden);
        }
        principal
            .check_account_disclosure(transaction, disclosure)
            .await
    }

    pub(in crate::controllers) async fn verify(
        &self,
        principal: &BrowserPrincipal,
        transaction: &sea_orm::DatabaseTransaction,
    ) -> std::result::Result<(), OperationError> {
        match (&self.0.shell, &self.1) {
            (Some(shell), Some(binding)) => {
                binding
                    .verify(principal, transaction, &shell.households)
                    .await
            }
            (None, None) => principal.check_history_session(transaction).await,
            _ => Err(OperationError::Forbidden),
        }
    }
}

#[derive(Clone)]
pub(super) struct OwnShell;

async fn own_view(
    parts: &mut Parts,
    state: &AppContext,
) -> std::result::Result<ShellView, Response> {
    parts.extensions.insert(OwnShell);
    let result = ShellViewEngine::<ShellView>::from_request_parts(parts, state).await;
    parts.extensions.remove::<OwnShell>();
    result.map(|view| view.0)
}

pub(in crate::controllers) struct ManagementView(pub ShellView, pub DeferredShell);

impl FromRequestParts<AppContext> for ManagementView {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppContext,
    ) -> std::result::Result<Self, Response> {
        Ok(Self(
            own_view(parts, state).await?,
            DeferredShell {
                request: ShellRequest::from_headers(&parts.headers)
                    .map_err(|response| *response)?,
                path: parts.uri.path().to_owned(),
            },
        ))
    }
}
