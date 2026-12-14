use super::*;
use crate::models::{
    identity::browser::BrowserPrincipal,
    ids::PersonId,
    profile::{
        avatar_choice::managed::{self, Authority},
        builtin_avatar::{self, BuiltInAvatar},
    },
};
use axum::extract::rejection::FormRejection;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize, Serialize)]
struct Binding {
    token: Uuid,
    account_id: i64,
    membership_id: i64,
    permissions_version: i32,
    session_reference: String,
    authority: Authority,
}

impl Binding {
    fn belongs_to(&self, tenant: &TenantTransaction, principal: &BrowserPrincipal) -> bool {
        self.account_id == principal.account_id()
            && self.membership_id == tenant.membership().id
            && self.permissions_version == tenant.membership().permissions_version
            && self.session_reference == principal.provenance().reference
    }
}

fn binding_key(tenant: &TenantTransaction, id: i64) -> String {
    format!("managed_avatar:{}:{id}", tenant.scope().household_id)
}

pub(super) fn form(
    tenant: &TenantTransaction,
    principal: &BrowserPrincipal,
    session: &Session<SessionPgPool>,
    id: i64,
    authority: Authority,
    failed: bool,
) -> Value {
    let key = binding_key(tenant, id);
    let binding = session
        .get::<Binding>(&key)
        .filter(|binding| binding.belongs_to(tenant, principal) && binding.authority == authority)
        .unwrap_or_else(|| {
            let binding = Binding {
                token: Uuid::new_v4(),
                account_id: principal.account_id(),
                membership_id: tenant.membership().id,
                permissions_version: tenant.membership().permissions_version,
                session_reference: principal.provenance().reference.clone(),
                authority,
            };
            session.set(&key, &binding);
            binding
        });
    let pending_success = session.get_remove::<Uuid>(&format!("{key}:saved"));
    let saved = !failed && pending_success == Some(binding.token);
    json!({"token":binding.token, "groups":builtin_avatar::KEYS.chunks(3).collect::<Vec<_>>(), "saved":saved, "failed":failed})
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Source {
    BuiltIn,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ChoiceForm {
    authenticity_token: String,
    avatar_form_token: Uuid,
    #[serde(rename = "source")]
    _source: Source,
    key: String,
}

pub(super) async fn save(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, i64)>,
    session: Session<SessionPgPool>,
    (request, headers, RawQuery(query)): (Option<Extension<LocoRequestId>>, HeaderMap, RawQuery),
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    input: Result<AxumForm<ChoiceForm>, FormRejection>,
) -> Response {
    let Ok(AxumForm(input)) = input else {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            [(header::CACHE_CONTROL, "no-store")],
        )
            .into_response();
    };
    if token.verify(&input.authenticity_token).is_err() {
        return operation_error(OperationError::Forbidden);
    }
    let Some(avatar) = BuiltInAvatar::parse(&input.key) else {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            [(header::CACHE_CONTROL, "no-store")],
        )
            .into_response();
    };
    let id_request = request_id(request.clone());
    let page = match page::Page::new(&ctx, &session, &token, &view, &slug, request).form_language(
        &headers,
        query.as_deref(),
        &[],
    ) {
        Ok(page) => page,
        Err(_) => return super::super::administration::presentation_invalid_link(&view, &headers),
    };
    let (principal, tenant) = match begin(&ctx, &session, &slug, &id_request).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let key = binding_key(&tenant, id);
    let Some(binding) = session.get::<Binding>(&key).filter(|binding| {
        binding.token == input.avatar_form_token && binding.belongs_to(&tenant, &principal)
    }) else {
        return operation_error(OperationError::Forbidden);
    };
    match managed::write(
        &tenant,
        &principal,
        PersonId::from_database(id),
        avatar,
        binding.authority,
    )
    .await
    {
        Ok(()) => {
            if tenant.commit().await.is_err() {
                return page.avatar_failure(id).await;
            }
            session.set(&format!("{key}:saved"), binding.token);
            (
                StatusCode::SEE_OTHER,
                [
                    (
                        header::LOCATION,
                        format!(
                            "/households/{slug}/people/{id}{}#managed-avatar-feedback",
                            page.language_suffix()
                        ),
                    ),
                    (header::CACHE_CONTROL, "no-store".into()),
                ],
            )
                .into_response()
        }
        Err(error) => {
            if tenant.rollback().await.is_err() || matches!(error, OperationError::Unavailable) {
                return page.avatar_failure(id).await;
            }
            operation_error(error)
        }
    }
}
