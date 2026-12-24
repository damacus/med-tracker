mod guardian;
pub(super) use guardian::{GuardianView, ManagementView};

use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, Method, header, request::Parts},
    response::Response,
};
use axum_csrf::CsrfToken;
use axum_session::Session;
use axum_session_sqlx::SessionPgPool;
use loco_rs::{controller::views::ViewRenderer, prelude::*};
use sea_orm::EntityTrait;
use serde::Serialize;
use serde_json::{Value, json};

use super::medications::{
    authentication_error, begin, begin_with_membership_lookup, operation_error, unavailable,
};
use crate::models::{
    access::{MembershipLookup, PersonAccess, TenantTransaction},
    care::{administration, report_pdf},
    entities::account,
    errors::OperationError,
    identity::{
        browser::{
            BrowserHousehold, BrowserPage, BrowserPrincipal, PlatformWorkspace, begin_browser_page,
            platform_workspace,
        },
        resource::AuthenticationError,
    },
    platform, profile,
    profile::shell_identity::ShellIdentity,
};

#[derive(Clone, Serialize)]
pub(super) struct NavigationLink {
    pub id: &'static str,
    pub label: String,
    pub href: String,
}

#[derive(Clone, Serialize)]
pub(super) struct ShellContext {
    #[serde(skip)]
    history: Option<crate::models::identity::browser::HistoryBinding>,
    pub name: String,
    pub initials: String,
    pub avatar_key: Option<&'static str>,
    pub avatar_attached: bool,
    pub gravatar_url: Option<String>,
    pub authenticity_token: String,
    pub sidebar: Vec<NavigationLink>,
    pub choices: Vec<NavigationLink>,
    pub households: Vec<BrowserHousehold>,
    pub active_household_id: Option<String>,
    pub can_manage_household: bool,
    pub system_administrator: bool,
    pub labels: Value,
    pub navigation_label: String,
    pub slug: String,
    pub selected_section: Option<&'static str>,
    pub sidebar_collapsed: bool,
    pub links: Vec<NavigationLink>,
    pub shortcut_label: String,
    #[serde(skip)]
    translations: &'static Value,
    #[serde(skip)]
    locale: String,
}

pub(super) fn choices(slug: &str, labels: &Value, can_manage: bool) -> Vec<NavigationLink> {
    [
        ("dashboard", "dashboard"),
        ("health", "health"),
        ("inventory", "medications"),
        ("locations", "locations"),
        ("people", "people"),
        ("finder", "medications/finder"),
        ("medicine_reviews", "medicine-reviews"),
        ("reports", "reports"),
        ("profile", "profile"),
        ("administration", "admin"),
    ]
    .into_iter()
    .filter(|(id, _)| *id != "administration" || can_manage)
    .map(|(id, path)| {
        let label = match id {
            "profile" => &labels["layouts"]["profile_menu"]["profile"],
            "dashboard" => &labels["layouts"]["mobile_rail"]["home"],
            "finder" => &labels["layouts"]["mobile_rail"]["finder"],
            _ => &labels["layouts"]["sidebar"][id],
        };
        NavigationLink {
            id,
            label: label.as_str().unwrap_or_default().to_owned(),
            href: if id == "profile" {
                "/profile".to_owned()
            } else {
                format!("/households/{slug}/{path}")
            },
        }
    })
    .collect()
}

pub(super) async fn start_page(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    slug: &str,
    request_id: String,
) -> std::result::Result<BrowserPage, Box<Response>> {
    Ok(begin_browser_page(
        &ctx.db,
        session,
        slug,
        request_id,
        ctx.config.settings.as_ref(),
    )
    .await
    .map_err(authentication_error)?)
}

pub(super) async fn load(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    slug: &str,
    headers: &HeaderMap,
    token: &CsrfToken,
    request_id: &str,
    method: Method,
) -> std::result::Result<ShellContext, Box<Response>> {
    if method == Method::GET {
        let page = start_page(ctx, session, slug, request_id.to_owned()).await?;
        let (tenant, layout) = ShellData::finish(page).await?;
        let context = layout.into_context(headers, slug, "", token)?;
        tenant.commit().await.map_err(|_| unavailable())?;
        return Ok(context);
    }
    let (principal, tenant) = begin(ctx, session, slug, request_id)
        .await
        .map_err(authentication_error)?;
    load_authorized(
        ctx,
        (principal, tenant),
        slug,
        headers,
        token,
        "",
        MembershipLookup::Standard,
    )
    .await
}

pub(super) async fn load_authorized(
    ctx: &AppContext,
    authority: (BrowserPrincipal, TenantTransaction),
    slug: &str,
    headers: &HeaderMap,
    token: &CsrfToken,
    path: &str,
    lookup: MembershipLookup,
) -> std::result::Result<ShellContext, Box<Response>> {
    let (principal, tenant) = authority;
    let standard_account = match lookup {
        MembershipLookup::Standard => Some(
            account::Entity::find_by_id(principal.account_id())
                .one(tenant.transaction())
                .await
                .map_err(|error| operation_error(error.into()))?
                .ok_or_else(|| operation_error(OperationError::Unauthenticated))?,
        ),
        MembershipLookup::BrowserRead => None,
    };
    let can_manage = administration::can_manage(&tenant)
        .await
        .map_err(operation_error)?;
    let request = ShellRequest::from_headers(headers)?;
    let identity = match standard_account {
        Some(account) => standard_identity(&tenant, account).await,
        None => profile::shell_identity::for_episode(&tenant).await,
    }
    .map_err(operation_error)?;
    let authenticity_token = token.authenticity_token().map_err(|_| unavailable())?;
    tenant.commit().await.map_err(operation_error)?;
    let (households, active_household) = principal
        .households_with_active_lookup(&ctx.db, Some(slug), lookup)
        .await
        .map_err(authentication_error)?;
    if !households.iter().any(|household| household.slug == slug) {
        return Err(Box::new(operation_error(OperationError::Forbidden)));
    }
    let transaction = platform::begin(&ctx.db).await.map_err(operation_error)?;
    let administrator = match lookup {
        MembershipLookup::Standard => {
            platform::administrator(&transaction, principal.account_id()).await
        }
        MembershipLookup::BrowserRead => {
            platform::episode_layout_administrator(&transaction, principal.account_id()).await
        }
    };
    let system_administrator = match administrator {
        Ok(_) => {
            transaction
                .commit()
                .await
                .map_err(|error| operation_error(error.into()))?;
            true
        }
        Err(OperationError::Forbidden | OperationError::Unauthenticated) => {
            transaction
                .rollback()
                .await
                .map_err(|error| operation_error(error.into()))?;
            false
        }
        Err(error) => return Err(Box::new(operation_error(error))),
    };
    Ok(shell_context(
        request,
        slug,
        path,
        authenticity_token,
        ShellData {
            identity,
            can_manage,
            system_administrator,
            households,
            active_household,
        },
    ))
}

pub(super) struct ShellData {
    pub identity: ShellIdentity,
    pub can_manage: bool,
    pub system_administrator: bool,
    pub households: Vec<BrowserHousehold>,
    pub active_household: Option<BrowserHousehold>,
}

impl ShellData {
    pub(super) async fn finish(
        page: BrowserPage,
    ) -> std::result::Result<(TenantTransaction, Self), Box<Response>> {
        let identity = page.finish_layout().await.map_err(operation_error)?;
        Ok(Self::from_page(page, identity))
    }

    pub(super) fn from_page(
        page: BrowserPage,
        identity: ShellIdentity,
    ) -> (TenantTransaction, Self) {
        let layout = Self {
            identity,
            can_manage: crate::models::access::can_manage_household(&page.tenant),
            system_administrator: page.system_administrator,
            households: page.households,
            active_household: page.active_household,
        };
        (page.tenant, layout)
    }

    pub(super) fn into_context(
        self,
        headers: &HeaderMap,
        slug: &str,
        path: &str,
        token: &CsrfToken,
    ) -> std::result::Result<ShellContext, Box<Response>> {
        let request = ShellRequest::from_headers(headers)?;
        let authenticity_token = token.authenticity_token().map_err(|_| unavailable())?;
        Ok(shell_context(request, slug, path, authenticity_token, self))
    }
}

struct ShellRequest {
    locale: &'static str,
    labels: &'static Value,
    sidebar_collapsed: bool,
}

impl ShellRequest {
    fn from_headers(headers: &HeaderMap) -> std::result::Result<Self, Box<Response>> {
        let locale = report_pdf::locale(
            headers
                .get(header::ACCEPT_LANGUAGE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("en"),
        );
        let labels = report_pdf::shared_translations(locale).map_err(|_| unavailable())?;
        let sidebar_collapsed = headers
            .get(header::COOKIE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|cookies| {
                cookies
                    .split(';')
                    .any(|cookie| cookie.trim() == "medtracker.sidebar=collapsed")
            });
        Ok(Self {
            locale,
            labels,
            sidebar_collapsed,
        })
    }
}

fn shell_context(
    request: ShellRequest,
    slug: &str,
    path: &str,
    authenticity_token: String,
    data: ShellData,
) -> ShellContext {
    let ShellRequest {
        locale,
        labels,
        sidebar_collapsed,
    } = request;
    let ShellData {
        identity,
        can_manage,
        system_administrator,
        households,
        active_household,
    } = data;
    let ShellIdentity {
        account,
        person_name,
        avatar_key,
        avatar_attached,
        gravatar_url,
    } = identity;
    let name = account
        .name
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .or(person_name.as_deref())
        .unwrap_or(&account.email)
        .to_owned();
    let initials = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    let active_household_id = active_household.map(|household| household.id.to_string());
    let mut choices = choices(slug, labels, can_manage || system_administrator);
    if !can_manage
        && let Some(administration) = choices.iter_mut().find(|link| link.id == "administration")
    {
        administration.href = "/administration".to_owned();
    }
    let links = super::profile::stored_shortcuts(&account)
        .into_iter()
        .filter_map(|id| choices.iter().find(|choice| choice.id == id).cloned())
        .collect();
    let sidebar = choices
        .iter()
        .filter(|link| link.id != "profile")
        .cloned()
        .map(|mut link| {
            if link.id != "profile" {
                link.label = labels["layouts"]["sidebar"][link.id]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
            }
            link
        })
        .collect();
    let selected_section = choices
        .iter()
        .filter(|link| path == link.href || path.starts_with(&format!("{}/", link.href)))
        .max_by_key(|link| link.href.len())
        .map(|link| link.id)
        .or_else(|| {
            ((path == "/administration" || path.starts_with("/administration/"))
                && choices.iter().any(|link| link.id == "administration"))
            .then_some("administration")
        })
        .or_else(|| {
            ["add-medication", "dose-occurrences"]
                .iter()
                .any(|section| {
                    let prefix = format!("/households/{slug}/{section}");
                    path == prefix || path.starts_with(&format!("{prefix}/"))
                })
                .then_some("inventory")
        });
    let selected_section = match path
        .strip_prefix(&format!("/households/{slug}/people/"))
        .and_then(|tail| tail.split('/').nth(1))
    {
        Some("health" | "health_events" | "measurements" | "conditions") => Some("health"),
        _ if path
            .strip_prefix("/profile/care-history/")
            .is_some_and(|tail| tail.split('/').nth(1) == Some("referrals")) =>
        {
            Some("health")
        }
        _ => selected_section,
    };
    ShellContext {
        history: None,
        name,
        initials,
        avatar_key,
        avatar_attached,
        gravatar_url,
        authenticity_token,
        sidebar,
        choices,
        households,
        active_household_id,
        can_manage_household: can_manage,
        system_administrator,
        navigation_label: labels["ruby_ui"]["common"]["navigation_menu"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        shortcut_label: labels["profiles"]["mobile_shortcuts"]["title"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        labels: labels["layouts"].clone(),
        translations: labels,
        locale: locale.to_owned(),
        slug: slug.to_owned(),
        selected_section,
        sidebar_collapsed,
        links,
    }
}

async fn standard_identity(
    tenant: &TenantTransaction,
    account: account::Model,
) -> std::result::Result<ShellIdentity, OperationError> {
    let person = match profile::linked_person(tenant, account.id, PersonAccess::View).await {
        Ok(person) => Some(person),
        Err(OperationError::Forbidden | OperationError::NotFound) => None,
        Err(error) => return Err(error),
    };
    let avatar_attached = if person.as_ref().is_some_and(|person| {
        profile::avatar_choice::Source::from_code(person.avatar_source).shows_photo()
    }) {
        profile::avatar::attachment(tenant, account.id, PersonAccess::View)
            .await?
            .is_some()
    } else {
        false
    };
    let gravatar_url = if let Some(person) = &person {
        profile::gravatar::for_person(tenant, person.id, avatar_attached).await?
    } else {
        None
    };
    Ok(ShellIdentity {
        account,
        avatar_key: person
            .as_ref()
            .and_then(|person| profile::builtin_avatar::key(person.avatar_key)),
        person_name: person.map(|person| person.name),
        avatar_attached,
        gravatar_url,
    })
}

fn optional_shell_error<T>(
    error: AuthenticationError,
) -> std::result::Result<Option<T>, Box<Response>> {
    match error {
        AuthenticationError::Unauthenticated
        | AuthenticationError::Forbidden
        | AuthenticationError::NotFound
        | AuthenticationError::InsufficientScope { .. } => Ok(None),
        AuthenticationError::Unavailable => Err(Box::new(authentication_error(error))),
    }
}

#[derive(Clone)]
pub(crate) struct ShellView {
    medication_panel: bool,
    pub(super) deferred_profile: bool,
    canonical_workspace: bool,
    engine: TeraView,
    provider_name: String,
    shell: Option<ShellContext>,
    presentation: Option<super::profile::dialogs::Presentation>,
    flow: Option<super::profile::dialogs::Frame>,
}

pub(crate) struct ShellViewEngine<E>(pub E);

#[derive(Clone)]
struct PlatformSelection(Option<String>);

pub(super) struct PlatformView(pub ShellView, pub Option<PlatformWorkspace>);

impl FromRequestParts<AppContext> for PlatformView {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppContext,
    ) -> std::result::Result<Self, Self::Rejection> {
        let session = Session::<SessionPgPool>::from_request_parts(parts, state)
            .await
            .map_err(|_| unavailable())?;
        let workspace =
            match platform_workspace(&state.db, &session, state.config.settings.as_ref()).await {
                Ok(workspace) => Some(workspace),
                Err(error) => optional_shell_error(error).map_err(|response| *response)?,
            };
        if let Some(workspace) = &workspace {
            let explicit =
                url::form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
                    .find(|(key, _)| key == "household")
                    .map(|(_, value)| value);
            let slug = workspace
                .households
                .iter()
                .find(|household| match explicit.as_deref() {
                    Some(slug) => slug == household.slug,
                    None => Some(household.id) == workspace.active_id,
                })
                .map(|household| household.slug.clone());
            parts.extensions.insert(PlatformSelection(slug));
        }
        let ShellViewEngine(view) =
            ShellViewEngine::<ShellView>::from_request_parts(parts, state).await?;
        Ok(Self(view, workspace))
    }
}

pub(super) struct PostShellView {
    view: ShellView,
    deferred: Option<DeferredShell>,
}

impl FromRequestParts<AppContext> for PostShellView {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppContext,
    ) -> std::result::Result<Self, Self::Rejection> {
        let (view, deferred) = ShellView::extract(
            parts,
            state,
            MembershipLookup::Standard,
            ShellLoading::Deferred,
        )
        .await?;
        Ok(Self { view, deferred })
    }
}

impl From<ShellView> for PostShellView {
    fn from(view: ShellView) -> Self {
        Self {
            view,
            deferred: None,
        }
    }
}

impl PostShellView {
    pub(super) fn view(&self) -> &ShellView {
        &self.view
    }

    pub(super) async fn for_error(
        mut self,
        ctx: &AppContext,
        session: &Session<SessionPgPool>,
        slug: &str,
        request_id: &str,
        headers: &HeaderMap,
        token: &CsrfToken,
    ) -> std::result::Result<ShellView, Box<Response>> {
        if let Some(deferred) = self.deferred {
            let authority = begin(ctx, session, slug, request_id)
                .await
                .map_err(authentication_error)?;
            self.view.shell = Some(
                load_authorized(
                    ctx,
                    authority,
                    slug,
                    headers,
                    token,
                    &deferred.path,
                    MembershipLookup::Standard,
                )
                .await?,
            );
        }
        Ok(self.view)
    }
}

pub(super) trait ReadQuery: serde::de::DeserializeOwned + Send {
    const GET_LOOKUP: MembershipLookup;
    const USE_DECODED_HOUSEHOLD: bool = false;

    fn can_defer(_query: Option<&str>) -> bool {
        true
    }
}

pub(super) struct ReadShellView<F> {
    pub view: ShellView,
    pub filters: F,
    pub lookup: MembershipLookup,
    pub deferred: Option<DeferredShell>,
}

pub(super) struct DeferredShell {
    request: ShellRequest,
    path: String,
}

impl DeferredShell {
    pub(super) fn attached(
        self,
        source: &ShellView,
        slug: &str,
        token: &CsrfToken,
        data: ShellData,
    ) -> std::result::Result<ShellView, Box<Response>> {
        let mut view = source.clone();
        self.attach(&mut view, slug, token, data)?;
        Ok(view)
    }

    pub(super) fn attach(
        self,
        view: &mut ShellView,
        slug: &str,
        token: &CsrfToken,
        data: ShellData,
    ) -> std::result::Result<(), Box<Response>> {
        let authenticity_token = token.authenticity_token().map_err(|_| unavailable())?;
        view.shell = Some(shell_context(
            self.request,
            slug,
            &self.path,
            authenticity_token,
            data,
        ));
        Ok(())
    }
}

impl ShellView {
    pub(super) fn account_view(
        engine: TeraView,
        provider_name: String,
        shell: Option<ShellContext>,
    ) -> Self {
        Self {
            medication_panel: false,
            deferred_profile: false,
            canonical_workspace: true,
            engine,
            provider_name,
            shell,
            presentation: None,
            flow: None,
        }
    }

    pub(super) fn profile_with_shell(&self, shell: ShellContext) -> Self {
        Self::account_view(self.engine.clone(), self.provider_name.clone(), Some(shell))
    }

    pub(super) fn system_administrator(&self) -> bool {
        self.shell
            .as_ref()
            .is_some_and(|shell| shell.system_administrator)
    }

    pub(crate) fn provider_name(&self) -> &str {
        &self.provider_name
    }

    pub(crate) fn document_engine(&self) -> TeraView {
        self.engine.clone()
    }
    pub(crate) fn profile_presentation(&self) -> Option<&super::profile::dialogs::Presentation> {
        self.presentation.as_ref()
    }
    pub(crate) fn profile_destination(&self, path: &str) -> String {
        self.profile_presentation().map_or_else(
            || path.to_owned(),
            |presentation| presentation.destination(path),
        )
    }
    pub(crate) fn profile_redirect(&self, path: &str) -> Response {
        use axum::response::IntoResponse;
        (
            axum::http::StatusCode::SEE_OTHER,
            [
                (header::LOCATION, self.profile_destination(path)),
                (header::CACHE_CONTROL, "no-store".into()),
            ],
        )
            .into_response()
    }
    pub(crate) fn profile_error(
        &self,
        status: axum::http::StatusCode,
        message: &str,
    ) -> Option<Response> {
        use axum::response::IntoResponse;
        self.flow.as_ref().map(|flow| {
            match flow.render(
                &self.engine,
                "profile/flow-error.html",
                json!({"title":"Profile","error":message}),
            ) {
                Ok(html) => (
                    status,
                    [
                        (header::CACHE_CONTROL, "no-store"),
                        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                    ],
                    html,
                )
                    .into_response(),
                Err(_) => unavailable(),
            }
        })
    }
    pub(crate) fn profile_rejection(&self, status: axum::http::StatusCode) -> Response {
        use axum::response::IntoResponse;
        self.flow
            .as_ref()
            .and_then(|flow| self.profile_error(status, &flow.rejected()))
            .unwrap_or_else(|| status.into_response())
    }
}

impl std::ops::Deref for ShellView {
    type Target = TeraView;

    fn deref(&self) -> &Self::Target {
        &self.engine
    }
}

mod history;
pub(crate) use history::HistoryView;

impl FromRequestParts<AppContext> for ShellViewEngine<ShellView> {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppContext,
    ) -> std::result::Result<Self, Self::Rejection> {
        ShellView::extract(
            parts,
            state,
            MembershipLookup::Standard,
            ShellLoading::Standard,
        )
        .await
        .map(|(view, _)| Self(view))
    }
}

impl<F: ReadQuery> FromRequestParts<AppContext> for ReadShellView<F> {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppContext,
    ) -> std::result::Result<Self, Self::Rejection> {
        use axum::{extract::Query, response::IntoResponse};

        let lookup = if parts.method == Method::GET {
            F::GET_LOOKUP
        } else {
            MembershipLookup::Standard
        };
        let filters = Query::<F>::from_request_parts(parts, state).await;
        let defer_shell =
            parts.method == Method::GET && filters.is_ok() && F::can_defer(parts.uri.query());
        let loading = if defer_shell {
            ShellLoading::Deferred
        } else {
            ShellLoading::Standard
        };
        let (view, deferred) = ShellView::extract(parts, state, lookup, loading).await?;
        let Query(filters) = filters.map_err(IntoResponse::into_response)?;
        let deferred = if F::USE_DECODED_HOUSEHOLD && defer_shell && deferred.is_none() {
            Some(DeferredShell {
                request: ShellRequest::from_headers(&parts.headers)
                    .map_err(|response| *response)?,
                path: parts.uri.path().to_owned(),
            })
        } else {
            deferred
        };
        Ok(Self {
            view,
            filters,
            lookup,
            deferred,
        })
    }
}

enum ShellLoading {
    Standard,
    Deferred,
    History,
}

impl ShellView {
    async fn extract(
        parts: &mut Parts,
        state: &AppContext,
        lookup: MembershipLookup,
        loading: ShellLoading,
    ) -> std::result::Result<(Self, Option<DeferredShell>), Response> {
        let ViewEngine(engine) = ViewEngine::<TeraView>::from_request_parts(parts, state)
            .await
            .map_err(|_| unavailable())?;
        let presentation = super::profile::dialogs::Presentation::from_request(parts)
            .map_err(|response| *response)?;
        let own_shell = parts.extensions.get::<guardian::OwnShell>().is_some();
        let mut segments = parts.uri.path().split('/');
        let slug = match (
            segments.next(),
            segments.next(),
            segments.next(),
            segments.next(),
        ) {
            (Some(""), Some("households"), Some(slug), Some(_))
            | (Some(""), Some("profile"), Some("households"), Some(slug)) => Some(slug.to_owned()),
            _ => None,
        }
        .filter(|_| !own_shell)
        .or_else(|| {
            presentation
                .as_ref()
                .and_then(|value| value.household.clone())
        });
        let platform = parts.extensions.remove::<PlatformSelection>();
        let lookup = if platform.is_some() {
            MembershipLookup::BrowserRead
        } else {
            lookup
        };
        let standalone = matches!(platform, Some(PlatformSelection(None)));
        let slug = slug.or_else(|| platform.and_then(|selected| selected.0));
        let path = parts.uri.path();
        let history_flow = history::is_flow(parts, presentation.as_ref());
        let canonical_profile = !history_flow
            && !matches!(loading, ShellLoading::History)
            && (path == "/profile" || path.starts_with("/profile/"));
        let canonical_workspace =
            canonical_profile || path == "/administration" || path.starts_with("/administration/");
        let profile_read = path == "/profile" && parts.method == Method::GET;
        let deferred_profile = profile_read && presentation.is_none();
        let slug = if deferred_profile
            || (profile_read
                && presentation
                    .as_ref()
                    .is_some_and(|flow| flow.account_fragment()))
        {
            None
        } else if slug.is_none() && canonical_workspace {
            let explicit =
                url::form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
                    .find(|(key, _)| key == "household")
                    .filter(|_| !standalone)
                    .map(|(_, value)| value.into_owned());
            if own_shell {
                None
            } else if explicit.is_some() {
                explicit
            } else if profile_read {
                let session = Session::<SessionPgPool>::from_request_parts(parts, state)
                    .await
                    .map_err(|_| unavailable())?;
                match crate::models::identity::browser::begin_account_read(
                    &state.db,
                    &session,
                    state.config.settings.as_ref(),
                )
                .await
                {
                    Ok((principal, transaction)) => {
                        let selection = principal.profile_households(&transaction, true).await;
                        transaction.commit().await.map_err(|_| unavailable())?;
                        match selection {
                            Ok((mut households, active)) => active
                                .or_else(|| {
                                    if households.len() == 1 {
                                        households.pop()
                                    } else {
                                        None
                                    }
                                })
                                .map(|h| h.slug),
                            Err(error) => {
                                optional_shell_error(error).map_err(|response| *response)?
                            }
                        }
                    }
                    Err(error) => optional_shell_error(error).map_err(|response| *response)?,
                }
            } else {
                let session = Session::<SessionPgPool>::from_request_parts(parts, state)
                    .await
                    .map_err(|_| unavailable())?;
                if standalone {
                    None
                } else {
                    match crate::models::identity::browser::authenticate(
                        &state.db,
                        &session,
                        state.config.settings.as_ref(),
                    )
                    .await
                    {
                        Ok(principal) => match principal.active_household(&state.db).await {
                            Ok(Some(household)) => Some(household.slug),
                            Ok(None) if canonical_profile => {
                                match principal.households(&state.db).await {
                                    Ok(mut households) if households.len() == 1 => {
                                        households.pop().map(|household| household.slug)
                                    }
                                    Ok(_) => None,
                                    Err(error) => {
                                        optional_shell_error(error).map_err(|response| *response)?
                                    }
                                }
                            }
                            Ok(None) => None,
                            Err(error) => {
                                optional_shell_error(error).map_err(|response| *response)?
                            }
                        },
                        Err(error) => optional_shell_error(error).map_err(|response| *response)?,
                    }
                }
            }
        } else {
            slug
        };
        let canonical_workspace = canonical_workspace || history_flow;
        let mut deferred = None;
        let shell = if history_flow {
            let slug = slug
                .or_else(|| history::requested_household(parts.uri.query().unwrap_or_default()));
            if presentation.as_ref().is_some_and(|flow| flow.fragment) && slug.is_none() {
                None
            } else {
                history::load(parts, state, slug.as_deref()).await?.0
            }
        } else if matches!(loading, ShellLoading::Deferred)
            && presentation.is_none()
            && slug.as_ref().is_some_and(|slug| !slug.contains('%'))
        {
            deferred = Some(DeferredShell {
                request: ShellRequest::from_headers(&parts.headers)
                    .map_err(|response| *response)?,
                path: parts.uri.path().to_owned(),
            });
            None
        } else if let Some(slug) = slug {
            let session = Session::<SessionPgPool>::from_request_parts(parts, state)
                .await
                .map_err(|_| unavailable())?;
            let token = CsrfToken::from_request_parts(parts, state)
                .await
                .map_err(|_| unavailable())?;
            let request_id = parts
                .extensions
                .get::<loco_rs::controller::middleware::request_id::LocoRequestId>()
                .map(|id| id.get().to_owned())
                .unwrap_or_default();
            if profile_read {
                match begin_browser_page(
                    &state.db,
                    &session,
                    &slug,
                    request_id,
                    state.config.settings.as_ref(),
                )
                .await
                {
                    Ok(page) => {
                        let (tenant, layout) = ShellData::finish(page)
                            .await
                            .map_err(|response| *response)?;
                        let shell = layout
                            .into_context(&parts.headers, &slug, parts.uri.path(), &token)
                            .map_err(|response| *response)?;
                        tenant.commit().await.map_err(operation_error)?;
                        Some(shell)
                    }
                    Err(error) => optional_shell_error(error).map_err(|response| *response)?,
                }
            } else {
                match begin_with_membership_lookup(state, &session, &slug, &request_id, lookup)
                    .await
                {
                    Ok(authority) => Some(
                        load_authorized(
                            state,
                            authority,
                            &slug,
                            &parts.headers,
                            &token,
                            parts.uri.path(),
                            lookup,
                        )
                        .await
                        .map_err(|response| *response)?,
                    ),
                    Err(error) => optional_shell_error(error).map_err(|response| *response)?,
                }
            }
        } else {
            None
        };
        let flow = if let Some(presentation) = presentation.clone() {
            let session = Session::<SessionPgPool>::from_request_parts(parts, state)
                .await
                .map_err(|_| unavailable())?;
            super::profile::dialogs::Frame::load(
                state,
                &session,
                &parts.headers,
                presentation,
                profile_read,
            )
            .await
            .map_err(|response| *response)?
        } else {
            None
        };
        let view = Self {
            medication_panel: presentation.is_none()
                && parts
                    .headers
                    .get(header::ACCEPT)
                    .is_some_and(|value| value == "text/html")
                && flow.is_none()
                && matches!(parts.method, Method::GET | Method::POST)
                && parts
                    .headers
                    .get("sec-fetch-dest")
                    .is_some_and(|value| value == "empty")
                && parts.uri.query().is_some_and(|query| {
                    url::form_urlencoded::parse(query.as_bytes())
                        .any(|(k, v)| k == "medication_panel" && v == "1")
                }),
            deferred_profile,
            canonical_workspace,
            engine,
            provider_name: crate::models::identity::better_auth::oidc::provider_name(
                state.config.settings.as_ref(),
            )
            .to_owned(),
            shell,
            presentation,
            flow,
        };
        Ok((view, deferred))
    }
}

fn medication_panel_template(key: &str) -> Option<&'static str> {
    match key {
        "medications/form.html" => Some("medications/edit_panel.html"),
        "medications/move.html" => Some("medications/move_panel.html"),
        "dosage_options/index.html" => Some("dosage_options/list.html"),
        "dosage_options/form.html" => Some("dosage_options/form_panel.html"),
        "locations/form.html" => Some("locations/form_panel.html"),
        _ => None,
    }
}

impl ViewRenderer for ShellView {
    fn render<S: Serialize>(&self, key: &str, data: S) -> Result<String> {
        let mut data = serde_json::to_value(data)?;
        if let Some(slug) = self
            .presentation
            .as_ref()
            .and_then(|presentation| presentation.household.as_ref())
        {
            data["slug"] = json!(slug);
        }
        if self.canonical_workspace
            && data
                .get("slug")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
            && let Some(shell) = &self.shell
        {
            data["slug"] = json!(shell.slug);
        }
        if let Some(shell) = &self.shell
            && data.get("slug").and_then(Value::as_str) == Some(shell.slug.as_str())
        {
            if data.get("labels").is_none() {
                data["labels"] = shell.translations.clone();
            }
            if data.get("lang").is_none() {
                data["lang"] = json!(shell.locale);
            }
            if self.medication_panel
                && let Some(panel) = medication_panel_template(key)
            {
                return self.engine.render(panel, data);
            }
            let labels = &data["labels"];
            let mut choices = choices(
                &shell.slug,
                labels,
                shell.choices.iter().any(|link| link.id == "administration"),
            );
            let language_suffix = data
                .get("language_suffix")
                .and_then(Value::as_str)
                .unwrap_or_default();
            for link in &mut choices {
                if link.id == "administration"
                    && let Some(original) = shell.choices.iter().find(|item| item.id == link.id)
                {
                    link.href.clone_from(&original.href);
                }
                if link.id == "health"
                    && let Some(id) = data["dashboard"]["selected"]
                        .as_i64()
                        .or_else(|| data["report"]["selector"]["selected"].as_i64())
                        .or_else(|| data["person"]["id"].as_i64())
                {
                    link.href = format!("/households/{}/people/{id}/health", shell.slug);
                    continue;
                }
                link.href.push_str(language_suffix);
            }
            let sidebar = choices
                .iter()
                .filter(|link| link.id != "profile")
                .cloned()
                .map(|mut link| {
                    link.label = labels["layouts"]["sidebar"][link.id]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned();
                    link
                })
                .collect::<Vec<_>>();
            let links = shell
                .links
                .iter()
                .filter_map(|link| choices.iter().find(|choice| choice.id == link.id).cloned())
                .collect::<Vec<_>>();
            let mut presentation = json!(shell);
            presentation["labels"] = labels["layouts"].clone();
            presentation["sidebar"] = json!(sidebar);
            presentation["choices"] = json!(choices);
            presentation["links"] = json!(links);
            presentation["shortcut_label"] =
                labels["profiles"]["mobile_shortcuts"]["title"].clone();
            data["shell"] = presentation;
        }
        if let Some(flow) = &self.flow {
            flow.render(&self.engine, key, data).map_err(|error| *error)
        } else {
            self.engine.render(key, data)
        }
    }
}
