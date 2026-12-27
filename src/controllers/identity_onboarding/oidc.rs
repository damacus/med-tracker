use crate::controllers::shell::{ShellView as TeraView, ShellViewEngine as ViewEngine};
use crate::models::identity::better_auth::{BrowserIdentity, IdentityService, browser_identity};
use crate::models::identity::{better_auth::oidc::LINK_ERROR_PATH, browser::signed_in_reference};
use axum::{
    Extension,
    extract::{Form, Query},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
};
use axum_csrf::CsrfToken;
use axum_session::Session;
use axum_session_sqlx::SessionPgPool;
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;

const LINK_PENDING: &str = "profile_link_pending";
const LINK_NOTICE: &str = "profile_link_notice";

#[derive(Serialize, Deserialize)]
enum LinkFailure {
    Cancelled,
    Unavailable,
    Expired,
    Rejected,
}

impl LinkFailure {
    fn redirect(self, session: &Session<SessionPgPool>, reference: String) -> Response {
        session.set(LINK_NOTICE, (reference, self));
        super::rendering::redirect("/profile#security")
    }
}

pub(crate) fn take_link_notice(
    session: &Session<SessionPgPool>,
    current: &str,
) -> Option<&'static str> {
    let (reference, failure) = session.get_remove::<(String, LinkFailure)>(LINK_NOTICE)?;
    if reference != current {
        return None;
    }
    Some(match failure {
        LinkFailure::Cancelled => "link_cancelled",
        LinkFailure::Unavailable => "link_unavailable",
        LinkFailure::Expired => "link_expired",
        LinkFailure::Rejected => "link_rejected",
    })
}

#[derive(Deserialize)]
pub(super) struct Start {
    authenticity_token: String,
    operation_id: Option<String>,
    #[serde(default)]
    link: bool,
}
#[derive(Deserialize)]
pub(super) struct RegistrationForm {
    authenticity_token: String,
    #[serde(flatten)]
    profile: crate::models::identity::better_auth::oidc::Profile,
}
#[derive(Deserialize)]
pub(super) struct Operation {
    operation_id: String,
}

fn provider_error(error: &better_auth_core::AuthError, operation: &'static str) {
    let status = error
        .status_code()
        .ok()
        .and_then(|value| value.typed().ok().copied())
        .unwrap_or(500);
    let category = match error {
        better_auth_core::AuthError::Database(_) => "database",
        better_auth_core::AuthError::Config(_) => "configuration",
        better_auth_core::AuthError::Internal(_) => "internal",
        _ => "native_endpoint",
    };
    if status >= 500 {
        tracing::error!(
            medtracker.operation = operation,
            error.type = category,
            medtracker.identity.status_code = status,
            "Native provider operation failed"
        );
    } else {
        tracing::debug!(
            medtracker.operation = operation,
            error.type = category,
            medtracker.identity.status_code = status,
            "Native provider operation rejected"
        );
    }
}

fn native_redirect(response: better_auth_core::AuthResponse) -> Response {
    if response.status >= 400 {
        return better_auth_core::error::materialize_axum_response(response)
            .unwrap_or_else(|_| super::rendering::unavailable());
    }
    let value = response.body.json().ok().flatten().unwrap_or_default();
    let Some(url) = value["url"].as_str() else {
        return better_auth_core::error::materialize_axum_response(response)
            .unwrap_or_else(|_| super::rendering::unavailable());
    };
    let mut redirect = super::rendering::redirect(url);
    for cookie in response.headers.get_all("set-cookie") {
        let Ok(cookie) = cookie.parse() else {
            return super::rendering::unavailable();
        };
        redirect.headers_mut().append(header::SET_COOKIE, cookie);
    }
    redirect
}

pub(crate) async fn link(
    Extension(service): Extension<IdentityService>,
    headers: HeaderMap,
    csrf: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
) -> Response {
    if service.provider.is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !matches!(
        crate::models::identity::better_auth::browser_identity(
            &service,
            &super::passkeys::request(&headers)
        )
        .await,
        Ok(crate::models::identity::better_auth::BrowserIdentity::Authenticated { .. })
    ) {
        return super::rendering::redirect("/login");
    }
    let Ok(token) = csrf.authenticity_token() else {
        return super::rendering::unavailable();
    };
    let mut data = crate::controllers::medications::rendering::appearance_context();
    data["title"] = json!("Link %{provider}");
    data["authenticity_token"] = json!(token);
    match super::security_locale::view(&view, "identity_onboarding/provider_link.html", data) {
        Ok(response) => (csrf, [(header::CACHE_CONTROL, "no-store")], response).into_response(),
        Err(_) => super::rendering::unavailable(),
    }
}

pub(super) async fn registration(
    Extension(service): Extension<IdentityService>,
    csrf: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
) -> Response {
    if service.provider.is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Ok(token) = csrf.authenticity_token() else {
        return super::rendering::unavailable();
    };
    let mut data = crate::controllers::medications::rendering::appearance_context();
    data["title"] = json!("Create your account with %{provider}");
    data["authenticity_token"] = json!(token);
    match super::security_locale::view(
        &view,
        "identity_onboarding/provider_registration.html",
        data,
    ) {
        Ok(response) => (
            csrf,
            [
                (header::CACHE_CONTROL, "no-store"),
                (header::REFERRER_POLICY, "strict-origin"),
            ],
            response,
        )
            .into_response(),
        Err(_) => super::rendering::unavailable(),
    }
}

pub(super) async fn register(
    Extension(service): Extension<IdentityService>,
    request_id: Option<Extension<loco_rs::controller::middleware::request_id::LocoRequestId>>,
    headers: HeaderMap,
    csrf: CsrfToken,
    Form(form): Form<RegistrationForm>,
) -> Response {
    if csrf.verify(&form.authenticity_token).is_err() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(provider) = service.provider.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let request = super::passkeys::request(&headers);
    match provider.preflight(&service, &request).await {
        Ok(Some(response)) => return native_redirect(response),
        Err(_) => return super::rendering::unavailable(),
        Ok(None) => {}
    }
    match crate::models::identity::better_auth::trusted(
        &service,
        &request,
        crate::controllers::medications::request_id(request_id),
        provider.register(&service, &request, form.profile),
    )
    .await
    {
        Ok(response) => native_redirect(response),
        Err(error) => {
            provider_error(&error, "register");
            super::rendering::redirect("/auth/oidc/register")
        }
    }
}

pub(super) async fn start(
    Extension(service): Extension<IdentityService>,
    request_id: Option<Extension<loco_rs::controller::middleware::request_id::LocoRequestId>>,
    headers: HeaderMap,
    session: Session<SessionPgPool>,
    csrf: CsrfToken,
    Form(form): Form<Start>,
) -> Response {
    if csrf.verify(&form.authenticity_token).is_err() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(provider) = service.provider.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let request = super::passkeys::request(&headers);
    if !form.link && form.operation_id.is_none() {
        match browser_identity(&service, &request).await {
            Ok(BrowserIdentity::Authenticated { .. }) => {
                return crate::controllers::auth::authenticated_redirect(&session);
            }
            Ok(BrowserIdentity::Enrolment { .. }) => {
                return super::rendering::redirect("/auth/passkey/setup");
            }
            Ok(BrowserIdentity::SignedOut) => {}
            Err(_) => return super::rendering::unavailable(),
        }
    }
    match provider.preflight(&service, &request).await {
        Ok(Some(response)) => return native_redirect(response),
        Err(_) => return super::rendering::unavailable(),
        Ok(None) => {}
    }
    let attempt = form.link.then(uuid::Uuid::new_v4);
    match crate::models::identity::better_auth::trusted(
        &service,
        &request,
        crate::controllers::medications::request_id(request_id),
        provider.begin(&service, &request, form.operation_id, attempt),
    )
    .await
    {
        Ok(response) => {
            if let Some(id) = attempt
                && let Some(reference) = signed_in_reference(&session)
            {
                session.set(LINK_PENDING, (reference, id));
            }
            native_redirect(response)
        }
        Err(error) => {
            provider_error(&error, "start");
            if form.link
                && let Some(reference) = signed_in_reference(&session)
            {
                return LinkFailure::Unavailable.redirect(&session, reference);
            }
            super::rendering::redirect("/login?error=provider_unavailable")
        }
    }
}

pub(super) async fn callback(
    Extension(service): Extension<IdentityService>,
    session: Session<SessionPgPool>,
    request_id: Option<Extension<loco_rs::controller::middleware::request_id::LocoRequestId>>,
    headers: HeaderMap,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> Response {
    let Some(provider) = service.provider.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let request = super::passkeys::request(&headers);
    let result = crate::models::identity::better_auth::trusted(
        &service,
        &request,
        crate::controllers::medications::request_id(request_id),
        provider.finish(&service, &request, json!(query)),
    )
    .await;
    let thrown = result.is_err();
    let response = result
        .or_else(|error| {
            if error.is_found_redirect()? {
                error.to_auth_response()
            } else {
                Err(error)
            }
        })
        .and_then(better_auth_core::error::materialize_axum_response);
    match response {
        Ok(response) => callback_redirect(&session, response, thrown),
        Err(error) => {
            provider_error(&error, "callback");
            super::rendering::redirect("/login?error=provider_unavailable")
        }
    }
}

#[derive(Deserialize)]
struct LinkErrorQuery {
    attempt: uuid::Uuid,
    error: String,
}

fn callback_redirect(
    session: &Session<SessionPgPool>,
    response: Response,
    thrown: bool,
) -> Response {
    let fallback = || super::rendering::redirect("/login?error=provider_unavailable");
    let location = response
        .headers()
        .get(header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if location == "/profile#security" {
        session.remove(LINK_PENDING);
        session.remove(LINK_NOTICE);
        return response;
    }
    let Some((LINK_ERROR_PATH, params)) = location.split_once('?') else {
        return if thrown { fallback() } else { response };
    };
    let Ok(failure) = serde_urlencoded::from_str::<LinkErrorQuery>(params) else {
        return fallback();
    };
    let Some((reference, attempt)) = session.get::<(String, uuid::Uuid)>(LINK_PENDING) else {
        return fallback();
    };
    if attempt != failure.attempt || signed_in_reference(session).as_ref() != Some(&reference) {
        return fallback();
    }
    session.remove(LINK_PENDING);
    let message = match failure.error.as_str() {
        "access_denied" => LinkFailure::Cancelled,
        "state_mismatch" | "state_expired" => LinkFailure::Expired,
        "temporarily_unavailable"
        | "server_error"
        | "unable_to_get_user_info"
        | "oauth_provider_not_found" => LinkFailure::Unavailable,
        _ => LinkFailure::Rejected,
    };
    let mut redirect = message.redirect(session, reference);
    for cookie in response.headers().get_all(header::SET_COOKIE) {
        redirect
            .headers_mut()
            .append(header::SET_COOKIE, cookie.clone());
    }
    redirect
}

pub(super) async fn complete_operation(
    Extension(service): Extension<IdentityService>,
    headers: HeaderMap,
    ViewEngine(view): ViewEngine<TeraView>,
    Query(operation): Query<Operation>,
) -> Response {
    let Some(provider) = service.provider.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let request = super::passkeys::request(&headers);
    match crate::models::identity::better_auth::trusted(
        &service,
        &request,
        uuid::Uuid::new_v4().to_string(),
        provider.complete_operation(&service, &request, &operation.operation_id),
    )
    .await
    {
        Ok(response) if response.status < 400 => {
            let body = response.body.json().ok().flatten().unwrap_or_default();
            if body["apiKey"].is_string() {
                return super::keys::result_with_cookies(&view, &body, &response);
            }
            let mut redirect =
                view.profile_redirect(body["redirect"].as_str().unwrap_or("/account/security"));
            for cookie in response.headers.get_all("set-cookie") {
                let Ok(cookie) = cookie.parse() else {
                    return super::rendering::unavailable();
                };
                redirect.headers_mut().append(header::SET_COOKIE, cookie);
            }
            redirect
        }
        Ok(response) => native_redirect(response),
        Err(_) => view
            .profile_error(
                StatusCode::BAD_REQUEST,
                "This confirmation is invalid or expired. Start the account change again.",
            )
            .unwrap_or_else(|| super::rendering::redirect("/account/security")),
    }
}
