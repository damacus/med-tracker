use super::medications::{operation_error, unavailable};
use crate::controllers::shell::{
    PlatformView, ShellView as TeraView, ShellViewEngine as ViewEngine,
};
use crate::models::{
    errors::OperationError,
    identity::better_auth::{
        BrowserIdentity, IdentityService, browser_identity, clinical_id, dispatch,
    },
    platform,
};
use axum::{
    Extension,
    extract::{Form, Query},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect},
};
use axum_csrf::CsrfToken;
use better_auth_core::{AuthRequest, HttpMethod};
use loco_rs::{controller::middleware::request_id::LocoRequestId, prelude::*};
use serde::Deserialize;
use serde_json::{Value, json};

mod owner_invitation;
mod recovery;
mod support;

pub fn routes() -> Routes {
    Routes::new()
        .add("/administration", get(index))
        .add("/administration/users", get(users))
        .add(
            "/administration/users/invite-owner",
            get(owner_invitation::show).post(owner_invitation::submit),
        )
        .add(
            "/administration/users/administrator",
            post(administrator_form),
        )
        .add("/administration/users/active", post(active_form))
        .add(
            "/administration/settings",
            get(settings).post(update_settings),
        )
        .add(
            "/administration/owner-recovery",
            get(recovery::show).post(recovery::submit),
        )
        .add(
            "/administration/support",
            get(support::index).post(support::request),
        )
        .add("/administration/support/activate", post(support::activate))
        .add("/administration/support/end", post(support::end))
        .add("/administration/support/{id}", get(support::read))
}

async fn index(
    State(ctx): State<AppContext>,
    token: CsrfToken,
    request: Option<Extension<LocoRequestId>>,
    headers: HeaderMap,
    PlatformView(view, workspace): PlatformView,
) -> Response {
    let Some(workspace) = workspace else {
        return super::medications::authentication_error(
            crate::models::identity::resource::AuthenticationError::Unauthenticated,
        );
    };
    let Ok(transaction) = platform::begin(&ctx.db).await else {
        return unavailable();
    };
    let status = service_status(&ctx, &transaction, workspace.principal.account_id()).await;
    let status = match status {
        Ok(status) => status,
        Err(error) => {
            if let Err(rollback) = transaction.rollback().await {
                return operation_error(rollback.into());
            }
            return operation_error(error);
        }
    };
    if let Err(error) = transaction.commit().await {
        return operation_error(error.into());
    }
    let cards =
        match household_cards(&ctx, &workspace, &super::medications::request_id(request)).await {
            Ok(cards) => cards,
            Err(error) => return operation_error(error),
        };
    let locale = crate::models::care::report_pdf::locale(
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("en"),
    );
    let Ok(labels) = crate::models::care::report_pdf::translations(locale) else {
        return unavailable();
    };
    let Ok(authenticity) = token.authenticity_token() else {
        return unavailable();
    };
    let mut data = super::medications::rendering::appearance_context();
    data["title"] = json!("Administration");
    data["standalone_navigation"] = json!(true);
    data["service_status"] = json!(status);
    data["household_cards"] = json!(cards);
    data["authenticity_token"] = json!(authenticity);
    data["lang"] = json!(locale);
    data["language_suffix"] = json!(super::administration::language_suffix(
        locale,
        locale != "en"
    ));
    data["overview_labels"] = labels["administration"]["overview"].clone();
    data["labels"] = labels;
    match format::render().view(&view, "administration/service/index.html", data) {
        Ok(response) => (token, [(header::CACHE_CONTROL, "no-store")], response).into_response(),
        Err(_) => unavailable(),
    }
}

async fn household_cards(
    ctx: &AppContext,
    workspace: &crate::models::identity::browser::PlatformWorkspace,
    request_id: &str,
) -> std::result::Result<Vec<crate::models::care::administration::overview::Card>, OperationError> {
    use crate::models::{access, care::administration::overview};
    use sea_orm::sea_query::{Expr, ExprTrait};
    let mut cards = Vec::new();
    let mut disclosure = Expr::val(true);
    for household in &workspace.households {
        let tenant = match workspace
            .card_tenant(
                &ctx.db,
                household.id,
                request_id.to_owned(),
                ctx.config.settings.as_ref(),
            )
            .await
        {
            Ok(tenant) => tenant,
            Err(OperationError::Forbidden | OperationError::NotFound) => continue,
            Err(error) => return Err(error),
        };
        if access::can_manage_household(&tenant) {
            let card = overview::card(&tenant).await?;
            access::recheck(&tenant).await?;
            disclosure = disclosure.and(workspace.card_disclosure(&tenant, &card.slug));
            cards.push(card);
        }
        tenant.commit().await?;
    }
    workspace.finish_overview(&ctx.db, disclosure).await?;
    Ok(cards)
}

#[derive(serde::Serialize)]
pub(super) struct ServiceStatus {
    registration_invite_only: bool,
    registration_locked: bool,
    open_requests: i64,
    active_sessions: i64,
    import_status: &'static str,
    last_import: Option<String>,
}

pub(super) async fn service_status(
    ctx: &AppContext,
    transaction: &sea_orm::DatabaseTransaction,
    account_id: i64,
) -> std::result::Result<ServiceStatus, OperationError> {
    let settings =
        platform::settings(transaction, account_id, ctx.config.settings.as_ref()).await?;
    let metrics = platform::service_metrics(transaction, account_id).await?;
    Ok(ServiceStatus {
        registration_invite_only: settings.invite_only,
        registration_locked: settings.invite_only_locked,
        open_requests: metrics.open_requests,
        active_sessions: metrics.active_sessions,
        import_status: metrics
            .latest
            .map_or("No catalogue imported", |status| match status {
                0 => "Import queued",
                1..=3 => "Import in progress",
                4 => "Last import completed",
                _ => "Latest import failed",
            }),
        last_import: metrics
            .completed
            .map(|instant| instant.format("%d %B %Y").to_string()),
    })
}

pub(super) fn session_request(headers: &HeaderMap) -> AuthRequest {
    let mut request = AuthRequest::new(HttpMethod::Get, "/get-session");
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
}

fn render(
    view: &TeraView,
    token: &CsrfToken,
    page: &platform::UsersPage,
    language: &str,
    owner_invited: Option<bool>,
) -> Response {
    let Ok(authenticity) = token.authenticity_token() else {
        return unavailable();
    };
    let mut data = super::medications::rendering::appearance_context();
    data["standalone_navigation"] = json!(true);
    data["title"] = json!("Users");
    data["lang"] = json!(language);
    data["owner_invited"] = json!(owner_invited == Some(true));
    data["owner_invitation_exists"] = json!(owner_invited == Some(false));
    data["users"] = json!(
        page.users
            .iter()
            .map(|entry| json!({
                "id": entry.id,
                "email": entry.email,
                "name": entry.name,
                "account_state": match entry.status { 2 => "Verified", 3 => "Closed", _ => "Unverified" },
                "active": entry.status == 2,
                "sign_in_enabled": entry.sign_in_enabled,
                "administrator": entry.administrator.as_deref() == Some("active"),
            }))
            .collect::<Vec<Value>>()
    );
    data["query"] = json!(page.query);
    data["query_encoded"] =
        json!(url::form_urlencoded::byte_serialize(page.query.as_bytes()).collect::<String>());
    data["page"] = json!(page.page);
    data["pages"] = json!(page.pages);
    data["page_links"] = json!(page.page_links);
    data["total"] = json!(page.total);
    data["authenticity_token"] = json!(authenticity);
    match format::render().view(view, "administration/service/users.html", data) {
        Ok(response) => (
            StatusCode::OK,
            token.clone(),
            [(header::CACHE_CONTROL, "no-store")],
            response,
        )
            .into_response(),
        Err(_) => unavailable(),
    }
}

async fn users(
    State(ctx): State<AppContext>,
    Extension(service): Extension<IdentityService>,
    headers: HeaderMap,
    Query(params): Query<platform::UsersQuery>,
    token: CsrfToken,
    PlatformView(view, _): PlatformView,
) -> Response {
    let identity = match browser_identity(&service, &session_request(&headers)).await {
        Ok(identity) => identity,
        Err(_) => return unavailable(),
    };
    let BrowserIdentity::Authenticated { user, session } = identity else {
        return Redirect::to("/login").into_response();
    };
    let Ok(account_id) = user.id.display_string().and_then(|id| clinical_id(&id)) else {
        return unavailable();
    };
    let Ok(transaction) = platform::begin(&ctx.db).await else {
        return unavailable();
    };
    let result = async {
        platform::read_administrator(&transaction, account_id, "read_platform_users").await?;
        let page = platform::users(
            &transaction,
            params.q.as_deref().unwrap_or_default(),
            params.page.unwrap_or(1),
        )
        .await?;
        platform::finish_administrator(&transaction, account_id, &session, "read_platform_users")
            .await?;
        Ok(page)
    }
    .await;
    let page = match result {
        Ok(page) => page,
        Err(error) => {
            let unauthenticated = matches!(error, OperationError::Unauthenticated);
            if transaction.rollback().await.is_err() {
                return unavailable();
            }
            return if unauthenticated {
                Redirect::to("/login").into_response()
            } else {
                operation_error(error)
            };
        }
    };
    let language = params
        .lang
        .as_deref()
        .filter(|language| matches!(*language, "en" | "cy" | "ga" | "pt" | "es"))
        .unwrap_or_else(|| {
            crate::models::care::report_pdf::locale(
                headers
                    .get(header::ACCEPT_LANGUAGE)
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or("en"),
            )
        });
    let response = render(&view, &token, &page, language, params.owner_invited);
    if transaction.commit().await.is_err() {
        return unavailable();
    }
    response
}

pub(super) fn browser_meta(
    session: &better_auth_core::wire::SessionView,
    request_id: Option<Extension<LocoRequestId>>,
    headers: &HeaderMap,
) -> better_auth_core::AuthResult<platform::RequestMeta> {
    Ok(platform::RequestMeta {
        session_reference: Some(crate::models::identity::better_auth::session_digest(
            session.token.typed()?,
        )),
        request_id: Some(super::medications::request_id(request_id)),
        ip: headers
            .get("x-forwarded-for")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned),
    })
}

pub(super) async fn proof(
    service: &IdentityService,
    headers: &HeaderMap,
    request_id: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    view: &TeraView,
    authenticity_token: &str,
    operation: (Value, &str),
) -> Response {
    let (action, label) = operation;
    if token.verify(authenticity_token).is_err() {
        return view.profile_rejection(StatusCode::FORBIDDEN);
    }
    let session = session_request(headers);
    if !matches!(
        browser_identity(service, &session).await,
        Ok(BrowserIdentity::Authenticated { .. })
    ) {
        return Redirect::to("/login").into_response();
    }
    let mut request = session;
    request.method = HttpMethod::Post;
    request.path = "/security/operation/start".into();
    request
        .headers
        .insert("content-type".into(), "application/json".into());
    request.body = serde_json::to_vec(&action).ok();
    match dispatch(service, request, super::medications::request_id(request_id)).await {
        Ok(response) if response.status == 200 => {
            let Ok(Some(body)) = response.body.json() else {
                return unavailable();
            };
            let Some(id) = body["operation_id"].as_str() else {
                return unavailable();
            };
            super::identity_onboarding::render_named(
                view,
                token,
                Some(id),
                None,
                StatusCode::OK,
                (
                    body["password_proof"].as_bool() == Some(true),
                    body["passkey_proof"].as_bool() == Some(true),
                    body["oidc_proof"].as_bool() == Some(true),
                ),
                label,
            )
        }
        Ok(response) => {
            let status = if response.status == 403 {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::BAD_REQUEST
            };
            let message = if label == "platform settings change"
                && status == StatusCode::BAD_REQUEST
            {
                "Settings could not be saved. Use only the allowed medicine lookup sources shown on the settings page."
            } else {
                "This platform change is unavailable."
            };
            view.profile_error(status, message)
                .unwrap_or_else(|| (status, message).into_response())
        }
        Err(_) => unavailable(),
    }
}

#[derive(Deserialize)]
pub struct AdministratorForm {
    account_id: i64,
    grant: bool,
    authenticity_token: String,
}

async fn administrator_form(
    Extension(service): Extension<IdentityService>,
    headers: HeaderMap,
    request_id: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Query(directory): Query<platform::UsersQuery>,
    Form(form): Form<AdministratorForm>,
) -> Response {
    proof(
        &service,
        &headers,
        request_id,
        token,
        &view,
        &form.authenticity_token,
        (json!({"action":"platform_administrator","account_id":form.account_id,"grant":form.grant,"directory":directory}), "platform administrator change"),
    )
    .await
}

#[derive(Deserialize)]
pub struct ActiveForm {
    account_id: i64,
    active: bool,
    authenticity_token: String,
}

async fn active_form(
    Extension(service): Extension<IdentityService>,
    headers: HeaderMap,
    request_id: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Query(directory): Query<platform::UsersQuery>,
    Form(form): Form<ActiveForm>,
) -> Response {
    proof(
        &service,
        &headers,
        request_id,
        token,
        &view,
        &form.authenticity_token,
        (
            json!({"action":"platform_user","account_id":form.account_id,"active":form.active,"directory":directory}),
            "platform user change",
        ),
    )
    .await
}

fn render_settings(view: &TeraView, token: &CsrfToken, settings: &platform::Settings) -> Response {
    let Ok(authenticity) = token.authenticity_token() else {
        return unavailable();
    };
    let mut data = super::medications::rendering::appearance_context();
    data["standalone_navigation"] = json!(true);
    data["title"] = json!("Registration and medicine settings");
    data["invite_only"] = json!(settings.invite_only);
    data["invite_only_locked"] = json!(settings.invite_only_locked);
    data["medicine_lookup_base_url"] = json!(settings.medicine_lookup_base_url);
    data["medicine_lookup_token_url"] = json!(settings.medicine_lookup_token_url);
    let mut sources = Vec::new();
    for source in settings
        .medicine_lookup_source_priority
        .iter()
        .map(String::as_str)
        .chain(platform::LOOKUP_SOURCES)
    {
        if platform::LOOKUP_SOURCES.contains(&source) && !sources.contains(&source) {
            sources.push(source);
        }
    }
    data["medicine_lookup_source_priority"] = json!(sources.join(","));
    data["lookup_priority_items"] = json!(
        sources
            .iter()
            .map(|source| {
                let (name, description) = match *source {
                    "imported_catalog" => (
                        "Imported medicines",
                        "Products from your imported medicine catalogue.",
                    ),
                    "local_nhs_dmd" => (
                        "NHS medicines dictionary",
                        "Medicine and pack information from your NHS dm+d import.",
                    ),
                    "cached_open_products_facts" => (
                        "Cached Open Products Facts",
                        "Product information already saved in your local catalogue.",
                    ),
                    "open_food_facts" => (
                        "Open Food Facts",
                        "Live barcode lookup for vitamins and other dietary supplements.",
                    ),
                    _ => (
                        "Curated medicines",
                        concat!(
                            "The reference catalogue included with ",
                            env!("MEDTRACKER_WORDMARK"),
                            "."
                        ),
                    ),
                };
                json!({"id": source, "name": name, "description": description})
            })
            .collect::<Vec<_>>()
    );
    data["authenticity_token"] = json!(authenticity);
    match format::render().view(view, "administration/service/settings.html", data) {
        Ok(response) => (
            StatusCode::OK,
            token.clone(),
            [(header::CACHE_CONTROL, "no-store")],
            response,
        )
            .into_response(),
        Err(_) => unavailable(),
    }
}

async fn settings(
    State(ctx): State<AppContext>,
    Extension(service): Extension<IdentityService>,
    headers: HeaderMap,
    token: CsrfToken,
    PlatformView(view, _): PlatformView,
) -> Response {
    let identity = match browser_identity(&service, &session_request(&headers)).await {
        Ok(identity) => identity,
        Err(_) => return unavailable(),
    };
    let BrowserIdentity::Authenticated { user, session } = identity else {
        return Redirect::to("/login").into_response();
    };
    let Ok(account_id) = user.id.display_string().and_then(|id| clinical_id(&id)) else {
        return unavailable();
    };
    let Ok(transaction) = platform::begin(&ctx.db).await else {
        return unavailable();
    };
    let result = async {
        let settings =
            platform::settings(&transaction, account_id, ctx.config.settings.as_ref()).await?;
        platform::finish_administrator(
            &transaction,
            account_id,
            &session,
            "read_platform_settings",
        )
        .await?;
        Ok(settings)
    }
    .await;
    let settings = match result {
        Ok(settings) => settings,
        Err(error) => {
            let unauthenticated = matches!(error, OperationError::Unauthenticated);
            if transaction.rollback().await.is_err() {
                return unavailable();
            }
            return if unauthenticated {
                Redirect::to("/login").into_response()
            } else {
                operation_error(error)
            };
        }
    };
    let response = render_settings(&view, &token, &settings);
    if transaction.commit().await.is_err() {
        return unavailable();
    }
    response
}

#[derive(Deserialize)]
pub struct SettingsForm {
    invite_only: bool,
    medicine_lookup_base_url: String,
    medicine_lookup_token_url: String,
    medicine_lookup_source_priority: String,
    authenticity_token: String,
}

async fn update_settings(
    Extension(service): Extension<IdentityService>,
    headers: HeaderMap,
    request_id: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Form(form): Form<SettingsForm>,
) -> Response {
    let sources = form
        .medicine_lookup_source_priority
        .split(',')
        .map(str::trim)
        .filter(|source| !source.is_empty())
        .map(str::to_owned)
        .collect::<Vec<String>>();
    proof(
        &service,
        &headers,
        request_id,
        token,
        &view,
        &form.authenticity_token,
        (
            json!({
                "action": "platform_settings",
                "invite_only": form.invite_only,
                "medicine_lookup_base_url": form.medicine_lookup_base_url,
                "medicine_lookup_token_url": form.medicine_lookup_token_url,
                "medicine_lookup_source_priority": sources,
            }),
            "platform settings change",
        ),
    )
    .await
}

#[derive(Deserialize)]
pub(super) struct SupportEndForm {
    support_id: i64,
    authenticity_token: String,
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn end_support(
    ctx: &AppContext,
    service: &IdentityService,
    headers: &HeaderMap,
    request_id: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    support_id: i64,
    authenticity_token: &str,
    redirect: &str,
) -> Response {
    if token.verify(authenticity_token).is_err() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let identity = match browser_identity(service, &session_request(headers)).await {
        Ok(identity) => identity,
        Err(_) => return unavailable(),
    };
    let BrowserIdentity::Authenticated { user, session } = identity else {
        return Redirect::to("/login").into_response();
    };
    let Ok(account_id) = user.id.display_string().and_then(|id| clinical_id(&id)) else {
        return unavailable();
    };
    let Ok(transaction) = platform::begin(&ctx.db).await else {
        return unavailable();
    };
    let Ok(meta) = browser_meta(&session, request_id, headers) else {
        return unavailable();
    };
    match platform::support::end(&transaction, account_id, support_id, &meta).await {
        Ok(_) => {
            if transaction.commit().await.is_err() {
                return unavailable();
            }
            Redirect::to(redirect).into_response()
        }
        Err(error) => {
            let unauthenticated = matches!(error, OperationError::Unauthenticated);
            let persisted = matches!(error, OperationError::Forbidden);
            let ended = if persisted {
                transaction.commit().await
            } else {
                transaction.rollback().await
            };
            if ended.is_err() {
                return unavailable();
            }
            if unauthenticated {
                Redirect::to("/login").into_response()
            } else {
                operation_error(error)
            }
        }
    }
}
