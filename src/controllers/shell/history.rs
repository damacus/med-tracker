use super::*;
use crate::models::{access, identity::browser::begin_history_page};
use std::collections::HashMap;

pub(crate) struct HistoryView(pub ShellView, pub Option<String>);

pub(super) fn requested_household(query: &str) -> Option<String> {
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == "household")
        .map(|(_, value)| value.into_owned())
}

pub(super) fn is_flow(
    parts: &Parts,
    presentation: Option<&super::super::profile::dialogs::Presentation>,
) -> bool {
    use super::super::profile::dialogs::FlowKind;
    parts.method == Method::GET
        && presentation.is_some_and(|flow| match parts.uri.path() {
            "/profile" => {
                !flow.complete && matches!(flow.kind, FlowKind::History | FlowKind::Plans)
            }
            "/profile/history" | "/profile/schedules" => true,
            _ => false,
        })
}

impl FromRequestParts<AppContext> for HistoryView {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppContext,
    ) -> std::result::Result<Self, Response> {
        let path = parts.uri.path();
        let presentation = super::super::profile::dialogs::Presentation::from_request(parts)
            .map_err(|response| *response)?;
        let referral_submission = parts.method == Method::POST
            && (path.ends_with("/referrals") || path.rsplit('/').nth(1) == Some("referrals"));
        if (parts.method != Method::GET && !referral_submission) || presentation.is_some() {
            let ShellViewEngine(view) =
                ShellViewEngine::<ShellView>::from_request_parts(parts, state).await?;
            return Ok(Self(view, None));
        }
        let query = parts.uri.query().unwrap_or_default();
        let check = !referral_submission
            && path.ends_with("/referrals")
            && url::form_urlencoded::parse(query.as_bytes())
                .any(|(key, value)| key == "check" && value == "true");
        let json = path.ends_with("/measurements")
            && !parts
                .headers
                .get(header::ACCEPT)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.split(',').any(|mime| mime.trim() == "text/html"));
        let render = !(check || json || path.ends_with("/timeline/authority"));
        let requested = requested_household(query);
        let (mut view, _) = ShellView::extract(
            parts,
            state,
            MembershipLookup::BrowserRead,
            ShellLoading::History,
        )
        .await?;
        view.canonical_workspace = true;
        if !render {
            return Ok(Self(view, None));
        }
        let (shell, health) = load(parts, state, requested.as_deref()).await?;
        view.shell = shell;
        Ok(Self(view, health))
    }
}

pub(super) async fn load(
    parts: &mut Parts,
    state: &AppContext,
    requested: Option<&str>,
) -> std::result::Result<(Option<ShellContext>, Option<String>), Response> {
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
        requested,
    )
    .await
    {
        Ok(page) => page,
        Err(error) => optional_shell_error(error).map_err(|response| *response)?,
    };
    let Some(page) = page else {
        return Ok((None, None));
    };
    let slug = page
        .households
        .iter()
        .find(|row| row.id == page.tenant.scope().household_id)
        .ok_or_else(unavailable)?
        .slug
        .clone();
    let subject = axum::extract::Path::<HashMap<String, String>>::from_request_parts(parts, state)
        .await
        .ok()
        .and_then(|params| params.get("person_id")?.parse::<i64>().ok());
    let parent = parts.uri.path().rsplit('/').nth(1);
    let referral_detail = parent == Some("referrals");
    let health = if let Some(person) = subject
        && (parts.uri.path().ends_with("/referrals")
            || referral_detail
            || parent == Some("care-history"))
        && ((referral_detail && person == page.tenant.membership().person_id)
            || access::can_access_person(&page.tenant, person, PersonAccess::View)
                .await
                .map_err(operation_error)?)
    {
        Some(slug.clone())
    } else {
        None
    };
    let token = CsrfToken::from_request_parts(parts, state)
        .await
        .map_err(|_| unavailable())?;
    let (identity, binding) = page
        .history_layout(subject.filter(|_| health.is_some()))
        .await
        .map_err(operation_error)?;
    let (tenant, layout) = ShellData::from_page(page, identity);
    let mut context = layout
        .into_context(&parts.headers, &slug, parts.uri.path(), &token)
        .map_err(|response| *response)?;
    context.history = Some(binding);
    tenant.commit().await.map_err(operation_error)?;
    Ok((Some(context), health))
}

impl ShellView {
    pub(in crate::controllers) async fn check_history(
        &self,
        principal: &BrowserPrincipal,
        transaction: &sea_orm::DatabaseTransaction,
    ) -> std::result::Result<(), OperationError> {
        if let Some(shell) = &self.shell
            && let Some(binding) = &shell.history
        {
            return binding
                .verify(principal, transaction, &shell.households)
                .await;
        }
        principal.check_history_session(transaction).await
    }
}
