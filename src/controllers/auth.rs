use crate::controllers::shell::{ShellView as TeraView, ShellViewEngine as ViewEngine};
use crate::models::identity::better_auth::{BrowserIdentity, IdentityService, browser_identity};
use crate::models::{identity::browser::PasskeyRecoveryIdentity, ids::AccountId};
use axum::{
    Extension,
    extract::{Form as AxumForm, Query},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
};
use axum_csrf::CsrfToken;
use axum_session::Session;
use axum_session_sqlx::SessionPgPool;
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

const PASSKEY_SIGN_IN: &str = "passkey_sign_in";

#[derive(Deserialize)]
struct Login {
    email: String,
    password: String,
    authenticity_token: String,
}

#[derive(Deserialize)]
struct Logout {
    authenticity_token: String,
    continue_to: Option<LogoutContinuation>,
    household: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum LogoutContinuation {
    AddPasskey,
}

#[derive(Deserialize, Serialize)]
struct PasskeyRecovery {
    account: AccountId,
    household: Option<String>,
    deadline: i64,
}

#[derive(Deserialize)]
struct LoginQuery {
    error: Option<ProviderSignInError>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ProviderSignInError {
    #[serde(alias = "state_not_found")]
    StateMismatch,
    AccessDenied,
    #[serde(alias = "user_not_found", alias = "account_not_linked")]
    SignupDisabled,
    #[serde(other)]
    Unavailable,
}

impl ProviderSignInError {
    fn message(self) -> &'static str {
        match self {
            Self::StateMismatch => {
                "Your sign-in session expired or could not be verified. Please start sign-in again."
            }
            Self::AccessDenied => "Sign-in was cancelled or denied. Please try again.",
            Self::SignupDisabled => {
                concat!(
                    "This identity is not linked to a ",
                    env!("MEDTRACKER_WORDMARK"),
                    " account. Sign in another way or create an account."
                )
            }
            Self::Unavailable => {
                "We could not sign you in with your identity provider. Please try again."
            }
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum InvitationLanguage {
    En,
    Cy,
    Ga,
    Pt,
    Es,
}

impl InvitationLanguage {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "en" => Some(Self::En),
            "cy" => Some(Self::Cy),
            "ga" => Some(Self::Ga),
            "pt" => Some(Self::Pt),
            "es" => Some(Self::Es),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Cy => "cy",
            Self::Ga => "ga",
            Self::Pt => "pt",
            Self::Es => "es",
        }
    }
}

#[derive(Deserialize, Serialize)]
struct InvitationContinuation {
    token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    lang: Option<InvitationLanguage>,
}

pub fn routes() -> Routes {
    Routes::new()
        .add("/login", get(login).post(sign_in))
        .add("/logout", post(sign_out))
        .add("/multifactor-manage", get(retired))
        .add("/webauthn-setup", get(retired).post(retired))
        .add("/webauthn-remove", get(retired).post(retired))
        .add("/webauthn-login/options", get(retired))
        .add("/webauthn-login", post(retired))
        .add("/webauthn-auth", get(retired).post(retired))
        .add("/otp-auth", get(retired).post(retired))
        .add("/recovery-auth", get(retired).post(retired))
}

async fn retired() -> Response {
    (
        StatusCode::GONE,
        [(header::CACHE_CONTROL, "no-store")],
        "This sign-in route has been retired. Use /login or /account/security.",
    )
        .into_response()
}

async fn login(
    State(ctx): State<AppContext>,
    Extension(service): Extension<IdentityService>,
    headers: HeaderMap,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Query(query): Query<LoginQuery>,
) -> Response {
    match browser_identity(
        &service,
        &crate::controllers::identity_onboarding::identity_request(&headers),
    )
    .await
    {
        Ok(BrowserIdentity::Authenticated { .. }) => return authenticated_redirect(&session),
        Ok(BrowserIdentity::Enrolment { .. }) => return redirect("/auth/passkey/setup"),
        Ok(BrowserIdentity::SignedOut) => {}
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
    let notice = session.get::<String>("auth_notice");
    session.remove("auth_notice");
    login_form(
        &ctx,
        &token,
        &view,
        query.error.map(ProviderSignInError::message),
        StatusCode::OK,
        notice,
    )
    .await
}

async fn login_form(
    ctx: &AppContext,
    token: &CsrfToken,
    view: &TeraView,
    error: Option<&str>,
    status: StatusCode,
    notice: Option<String>,
) -> Response {
    let registration_open = match crate::models::identity::signup::registration_open(
        &ctx.db,
        ctx.config.settings.as_ref(),
    )
    .await
    {
        Ok(value) => value,
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    let Ok(authenticity_token) = token.authenticity_token() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let data = serde_json::json!({ "title":"Sign in", "allow_palette":false, "authenticity_token":authenticity_token, "error":error, "auth_notice":notice, "registration_open":registration_open, "provider_name":crate::models::identity::better_auth::oidc::provider_name(ctx.config.settings.as_ref()), "oidc":crate::models::settings::text(ctx.config.settings.as_ref(), &["oidc","issuer_url"]).is_some() });
    match format::render().view(view, "auth/login.html", data) {
        Ok(response) => (
            status,
            token.clone(),
            [(header::CACHE_CONTROL, "no-store")],
            response,
        )
            .into_response(),
        Err(error) => error.into_response(),
    }
}

async fn sign_in(
    (State(ctx), axum::Extension(service)): (
        State<AppContext>,
        axum::Extension<crate::models::identity::better_auth::IdentityService>,
    ),
    headers: axum::http::HeaderMap,
    request_id: Option<axum::Extension<loco_rs::controller::middleware::request_id::LocoRequestId>>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(form): AxumForm<Login>,
) -> Response {
    if token.verify(&form.authenticity_token).is_err() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut request =
        better_auth_core::AuthRequest::new(better_auth_core::HttpMethod::Post, "/sign-in/email");
    request.headers = headers
        .iter()
        .filter_map(|(name, value)| {
            value
                .to_str()
                .ok()
                .map(|value| (name.as_str().to_owned(), value.to_owned()))
        })
        .collect();
    request
        .headers
        .insert("content-type".into(), "application/json".into());
    request.body =
        serde_json::to_vec(&serde_json::json!({"email":form.email,"password":form.password})).ok();
    let result = crate::models::identity::better_auth::dispatch(
        &service,
        request,
        crate::controllers::medications::request_id(request_id),
    )
    .await;
    if let Ok(ref response) = result
        && response.status == 429
    {
        let mut limited = login_form(
            &ctx,
            &token,
            &view,
            Some("Too many sign-in attempts. Try again later."),
            StatusCode::TOO_MANY_REQUESTS,
            None,
        )
        .await;
        if let Some(value) = response
            .headers
            .get("retry-after")
            .and_then(|value| value.parse().ok())
        {
            limited.headers_mut().insert(header::RETRY_AFTER, value);
        }
        return limited;
    }
    if let Ok(ref response) = result
        && response.status < 400
    {
        let Ok(Some(body)) = response.body.json() else {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        };
        let issued = if let Some(token) = body.get("token").and_then(serde_json::Value::as_str) {
            match service.context().database.get_session(token).await {
                Ok(Some(session)) => Some(session),
                _ => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
            }
        } else {
            None
        };
        let requires_totp = body
            .get("twoFactorRedirect")
            .and_then(serde_json::Value::as_bool)
            == Some(true);
        let enrolment = issued.as_ref().is_some_and(|session| {
            session
                .additional_fields
                .get("clinical_session_purpose")
                .and_then(better_auth_core::FieldValue::as_str)
                == Some("enrolment")
        });
        let mut redirect = if requires_totp {
            redirect("/auth/totp")
        } else if enrolment {
            redirect("/auth/passkey/setup")
        } else {
            authenticated_redirect(&session)
        };
        for cookie in response.headers.get_all("set-cookie") {
            let Ok(value) = cookie.parse() else {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            };
            redirect.headers_mut().append(header::SET_COOKIE, value);
        }
        return redirect;
    }
    if result.as_ref().is_ok_and(|response| response.status < 500)
        || matches!(
            result,
            Err(better_auth_core::AuthError::InvalidCredentials
                | better_auth_core::AuthError::Unauthenticated)
        )
    {
        login_form(
            &ctx,
            &token,
            &view,
            Some("Invalid email or password"),
            StatusCode::UNAUTHORIZED,
            None,
        )
        .await
    } else {
        StatusCode::SERVICE_UNAVAILABLE.into_response()
    }
}

fn redirect(destination: &str) -> Response {
    (
        StatusCode::SEE_OTHER,
        [
            (header::LOCATION, destination),
            (header::CACHE_CONTROL, "no-store"),
        ],
    )
        .into_response()
}

pub(crate) fn store_invitation_continuation(
    session: &Session<SessionPgPool>,
    token: &str,
    language: Option<&str>,
) {
    let continuation = InvitationContinuation {
        token: token.to_owned(),
        lang: language.and_then(InvitationLanguage::parse),
    };
    session.set("invitation_pending", continuation);
    session.set_store(true);
}

pub(crate) fn authenticated_redirect(session: &Session<SessionPgPool>) -> Response {
    if let Some(destination) = pending_sign_in_redirect(session) {
        let _ = session.get_remove::<PasskeyRecovery>(PASSKEY_SIGN_IN);
        return destination;
    }
    if session.get::<PasskeyRecovery>(PASSKEY_SIGN_IN).is_some() {
        return redirect("/auth/passkey/complete");
    }
    redirect("/")
}

fn pending_sign_in_redirect(session: &Session<SessionPgPool>) -> Option<Response> {
    if let Some(query) = session
        .get::<crate::models::identity::authorization::AuthorizationInput>("oauth_pending")
        .and_then(|input| serde_urlencoded::to_string(input.0).ok())
    {
        return Some(redirect(&format!("/authorize?{query}")));
    }
    if let Some(destination) = pending_invitation_url(session) {
        session.remove("invitation_pending");
        return Some(redirect(&destination));
    }
    if let Some((household, week)) = session.get::<(i64, chrono::NaiveDate)>("weekly_recap_pending")
    {
        session.remove("weekly_recap_pending");
        return Some(redirect(&format!("/weekly-recaps/{household}/{week}")));
    }
    None
}

pub(crate) async fn complete_passkey_sign_in(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    identity: Option<&PasskeyRecoveryIdentity>,
) -> Response {
    let recovery = session.get_remove::<PasskeyRecovery>(PASSKEY_SIGN_IN);
    if let Some(destination) = pending_sign_in_redirect(session) {
        return destination;
    }
    let Some((recovery, identity)) = recovery.zip(identity).filter(|(recovery, identity)| {
        recovery.deadline > chrono::Utc::now().timestamp() && identity.account() == recovery.account
    }) else {
        return redirect("/");
    };
    let household = if let Some(slug) = recovery.household {
        match identity.can_access_household(&ctx.db, &slug).await {
            Ok(true) => Some(slug),
            Ok(false) => None,
            Err(error) => return super::medications::authentication_error(error),
        }
    } else {
        None
    };
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.append_pair("panel", "passkey");
    if let Some(slug) = household {
        query.append_pair("household", &slug);
    }
    redirect(&format!("/profile?{}#security", query.finish()))
}

pub(crate) fn pending_invitation_url(session: &Session<SessionPgPool>) -> Option<String> {
    let invitation = session
        .get::<InvitationContinuation>("invitation_pending")
        .or_else(|| {
            session
                .get::<String>("invitation_pending")
                .map(|token| InvitationContinuation { token, lang: None })
        });
    invitation.map(|invitation| {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("token", &invitation.token);
        if let Some(language) = invitation.lang {
            query.append_pair("lang", language.as_str());
        }
        format!("/invitations/accept?{}", query.finish())
    })
}

async fn sign_out(
    axum::Extension(service): axum::Extension<
        crate::models::identity::better_auth::IdentityService,
    >,
    identity: Option<Extension<PasskeyRecoveryIdentity>>,
    headers: axum::http::HeaderMap,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    AxumForm(form): AxumForm<Logout>,
) -> Response {
    if token.verify(&form.authenticity_token).is_err() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let recovery = match form.continue_to {
        Some(LogoutContinuation::AddPasskey) => identity.map(|Extension(identity)| {
            let household = form.household.filter(|slug| {
                !slug.is_empty()
                    && slug.len() <= 128
                    && slug
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            });
            PasskeyRecovery {
                account: identity.account(),
                household,
                deadline: (chrono::Utc::now() + chrono::Duration::minutes(10)).timestamp(),
            }
        }),
        None => None,
    };
    let mut request =
        better_auth_core::AuthRequest::new(better_auth_core::HttpMethod::Post, "/sign-out");
    request.headers = headers
        .iter()
        .filter_map(|(name, value)| {
            value
                .to_str()
                .ok()
                .map(|value| (name.as_str().to_owned(), value.to_owned()))
        })
        .collect();
    request.body = Some(b"{}".to_vec());
    request
        .headers
        .insert("content-type".into(), "application/json".into());
    match crate::models::identity::better_auth::dispatch(
        &service,
        request,
        uuid::Uuid::new_v4().to_string(),
    )
    .await
    {
        Ok(response) if response.status < 400 => {
            match recovery {
                Some(recovery) => {
                    session.clear();
                    session.renew();
                    session.set_store(true);
                    session.set(PASSKEY_SIGN_IN, recovery);
                }
                None => session.destroy(),
            }
            let mut redirect = redirect("/login");
            for cookie in response.headers.get_all("set-cookie") {
                let Ok(value) = cookie.parse() else {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                };
                redirect.headers_mut().append(header::SET_COOKIE, value);
            }
            redirect
        }
        Ok(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}
