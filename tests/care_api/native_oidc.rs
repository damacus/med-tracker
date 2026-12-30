use super::*;
use axum::{
    Json, Router,
    extract::{Form, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use base64::Engine as _;
use josekit::{jwk::Jwk, jws::JwsHeader};
use med_tracker::models::_entities::{
    accounts, app_settings, households, people, platform_admins, support_access_sessions,
};
use sea_orm::sea_query::{Expr, ExprTrait, Query};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

#[path = "account_page_read.rs"]
mod account_page_read;

#[test]
fn oidc_environment_values_remain_strings_in_loco_configuration() {
    use loco_rs::{config::Config, environment::Environment};
    if std::env::var_os("MEDTRACKER_OIDC_CONFIG_CHILD").is_none() {
        for (client_id, provider_name, client_secret) in [
            ("370483510927952408", "Example Identity", "password"),
            (
                "000370483510927952408",
                "Example's \"Identity\": C:\\SSO #1",
                "password:'C:\\oidc\"",
            ),
            ("true", "true", "000123"),
            (
                "000123",
                "Example\nOIDC: <Identity>",
                "password\nwith: 'quotes'",
            ),
        ] {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "native_oidc::oidc_environment_values_remain_strings_in_loco_configuration",
                    "--nocapture",
                ])
                .env("MEDTRACKER_OIDC_CONFIG_CHILD", "1")
                .env("OIDC_ISSUER_URL", "https://identity.example.test")
                .env(
                    "OIDC_REDIRECT_URI",
                    "https://medtracker.example.test/auth/oidc/callback",
                )
                .env("OIDC_CLIENT_ID", client_id)
                .env("OIDC_CLIENT_SECRET", client_secret)
                .env("OIDC_PROVIDER_NAME", provider_name)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        return;
    }
    for environment in [
        Environment::Production,
        Environment::Development,
        Environment::Test,
    ] {
        let config = Config::from_folder(&environment, std::path::Path::new("config")).unwrap();
        let settings = config.settings.unwrap();
        for (field, variable) in [
            ("issuer_url", "OIDC_ISSUER_URL"),
            ("redirect_uri", "OIDC_REDIRECT_URI"),
            ("client_id", "OIDC_CLIENT_ID"),
            ("client_secret", "OIDC_CLIENT_SECRET"),
            ("provider_name", "OIDC_PROVIDER_NAME"),
        ] {
            let expected = std::env::var(variable).unwrap();
            assert_eq!(
                settings["oidc"][field].as_str(),
                Some(expected.as_str()),
                "{environment}: {field}"
            );
        }
    }
}

#[derive(Clone)]
struct Grant {
    nonce: String,
    challenge: String,
    redirect: String,
    subject: String,
    email: String,
}
struct IssuerState {
    origin: String,
    unique: String,
    key: Jwk,
    grants: Mutex<HashMap<String, Grant>>,
    access: Mutex<HashMap<String, Grant>>,
    token_calls: AtomicUsize,
}
struct Issuer {
    state: Arc<IssuerState>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Issuer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn discovery(State(state): State<Arc<IssuerState>>) -> Json<Value> {
    Json(
        json!({"issuer":state.origin,"authorization_endpoint":format!("{}/authorize",state.origin),"token_endpoint":format!("{}/token",state.origin),"userinfo_endpoint":format!("{}/userinfo",state.origin),"jwks_uri":format!("{}/jwks",state.origin),"response_types_supported":["code"],"subject_types_supported":["public"],"id_token_signing_alg_values_supported":["RS256"],"token_endpoint_auth_methods_supported":["client_secret_post","client_secret_basic"]}),
    )
}
async fn jwks(State(state): State<Arc<IssuerState>>) -> Json<Value> {
    let mut key = state.key.to_public_key().unwrap();
    key.set_key_id("native-mock-key");
    Json(json!({"keys":[key]}))
}
async fn token(
    State(state): State<Arc<IssuerState>>,
    Form(input): Form<HashMap<String, String>>,
) -> (StatusCode, Json<Value>) {
    state.token_calls.fetch_add(1, Ordering::SeqCst);
    let grant = input
        .get("code")
        .and_then(|code| state.grants.lock().unwrap().remove(code));
    let Some(grant) = grant else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"invalid_grant"})),
        );
    };
    let verifier = input.get("code_verifier").cloned().unwrap_or_default();
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(Sha256::digest(verifier.as_bytes()));
    if challenge != grant.challenge || input.get("redirect_uri") != Some(&grant.redirect) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"invalid_grant"})),
        );
    }
    let now = chrono::Utc::now().timestamp();
    let nonce = if grant.subject == "wrong-nonce" {
        "invalid-native-nonce"
    } else {
        &grant.nonce
    };
    let claims = json!({"iss":state.origin,"aud":"native-test-client","sub":grant.subject,"nonce":nonce,"email":grant.email,"email_verified":true,"name":"Native provider owner","iat":now,"exp":now+600});
    let mut header = JwsHeader::new();
    header.set_algorithm("RS256");
    header.set_key_id("native-mock-key");
    let id_token = josekit::jws::serialize_compact(
        claims.to_string().as_bytes(),
        &header,
        &josekit::jws::RS256.signer_from_jwk(&state.key).unwrap(),
    )
    .unwrap();
    let access = uuid::Uuid::new_v4().to_string();
    state.access.lock().unwrap().insert(access.clone(), grant);
    (
        StatusCode::OK,
        Json(
            json!({"access_token":access,"token_type":"Bearer","expires_in":600,"id_token":id_token}),
        ),
    )
}
async fn userinfo(
    State(state): State<Arc<IssuerState>>,
    headers: HeaderMap,
) -> (StatusCode, Json<Value>) {
    let access = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    let grant = access.and_then(|access| state.access.lock().unwrap().get(access).cloned());
    let Some(grant) = grant else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"invalid_token"})),
        );
    };
    (
        StatusCode::OK,
        Json(
            json!({"id":grant.subject,"sub":grant.subject,"email":grant.email,"email_verified":true,"name":"Native provider owner"}),
        ),
    )
}
impl Issuer {
    async fn new() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://localhost:{}", listener.local_addr().unwrap().port());
        let mut key = Jwk::generate_rsa_key(2048).unwrap();
        key.set_key_id("native-mock-key");
        let state = Arc::new(IssuerState {
            origin,
            unique: uuid::Uuid::new_v4().to_string(),
            key,
            grants: Mutex::new(HashMap::new()),
            access: Mutex::new(HashMap::new()),
            token_calls: AtomicUsize::new(0),
        });
        let router = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/jwks", get(jwks))
            .route("/token", post(token))
            .route("/userinfo", get(userinfo))
            .with_state(state.clone());
        let task = tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        Self { state, task }
    }
    fn code(&self, authorize: &url::Url, subject: &str, email: &str) -> String {
        let query = authorize
            .query_pairs()
            .into_owned()
            .collect::<HashMap<_, _>>();
        assert_eq!(query["code_challenge_method"], "S256");
        assert!(!query["nonce"].is_empty());
        assert!(!query["state"].is_empty());
        assert!(!query.contains_key("client_secret"));
        assert!(
            url::Url::parse(&query["redirect_uri"])
                .unwrap()
                .path()
                .starts_with("/auth/oidc/")
        );
        let code = uuid::Uuid::new_v4().to_string();
        self.state.grants.lock().unwrap().insert(
            code.clone(),
            Grant {
                nonce: query["nonce"].clone(),
                challenge: query["code_challenge"].clone(),
                redirect: query["redirect_uri"].clone(),
                subject: if subject == "wrong-nonce" {
                    subject.into()
                } else {
                    format!("{}-{subject}", self.state.unique)
                },
                email: email.into(),
            },
        );
        code
    }
}

fn cookies(response: &reqwest::Response) -> String {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|value| value.to_str().unwrap().split(';').next().unwrap())
        .collect::<Vec<_>>()
        .join("; ")
}
fn session_cookie(response: &reqwest::Response) -> String {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|value| value.to_str().unwrap())
        .find(|value| value.starts_with("better-auth.session_token="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .into()
}
async fn begin(app: &Application, mode: &str, authenticated: &str) -> (url::Url, String) {
    begin_operation(app, mode, authenticated, None).await
}
async fn begin_operation(
    app: &Application,
    mode: &str,
    authenticated: &str,
    operation: Option<&str>,
) -> (url::Url, String) {
    if mode == "operation" {
        let legacy = app
            .client
            .get(format!("{}/account/security", app.origin))
            .header("cookie", authenticated)
            .send()
            .await
            .unwrap();
        assert_eq!(legacy.status(), reqwest::StatusCode::SEE_OTHER);
        assert_eq!(legacy.headers()["location"], "/profile#security");
        assert_eq!(legacy.headers()["cache-control"], "no-store");
    }
    let page_path = match mode {
        "register" => "/auth/oidc/register",
        "link" => "/account/security/provider/link",
        "operation" => "/profile",
        _ => "/login",
    };
    let page = app
        .client
        .get(format!("{}{page_path}", app.origin))
        .header("cookie", authenticated)
        .send()
        .await
        .unwrap();
    assert_eq!(page.status().as_u16(), 200);
    let cookie = format!("{}; {}", authenticated, cookies(&page));
    let text = page.text().await.unwrap();
    let csrf = text
        .split("name=\"authenticity_token\" value=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let mut input = vec![("authenticity_token", csrf)];
    if mode == "register" {
        input.extend([
            ("name", "Native provider owner"),
            ("date_of_birth", "1990-01-01"),
        ]);
    }
    if mode == "link" {
        input.push(("link", "true"));
    }
    if let Some(operation) = operation {
        input.push(("operation_id", operation));
    }
    let path = if mode == "register" {
        "/auth/oidc/register"
    } else {
        "/auth/oidc"
    };
    let response = super::platform::post_form(app, &cookie, path, &input).await;
    let status = response.status();
    let location = response.headers().get("location").cloned();
    let native_cookie = cookies(&response);
    let text = response.text().await.unwrap();
    assert_eq!(status.as_u16(), 303, "{text}");
    (
        url::Url::parse(location.unwrap().to_str().unwrap())
            .expect("Native OAuth must return an absolute authorization URL"),
        format!("{authenticated}; {native_cookie}"),
    )
}
async fn callback(
    app: &Application,
    authorize: &url::Url,
    code: &str,
    cookie: &str,
    tampered: bool,
) -> reqwest::Response {
    let state = authorize
        .query_pairs()
        .find(|(name, _)| name == "state")
        .unwrap()
        .1
        .into_owned();
    let mut url = url::Url::parse(&app.origin).unwrap();
    let redirect = authorize
        .query_pairs()
        .find(|(key, _)| key == "redirect_uri")
        .unwrap()
        .1;
    url.set_path(url::Url::parse(&redirect).unwrap().path());
    url.query_pairs_mut()
        .append_pair("code", code)
        .append_pair("state", if tampered { "invalid-state" } else { &state });
    app.client
        .get(url)
        .header("cookie", cookie)
        .send()
        .await
        .unwrap()
}

async fn recover_passkey_through_oidc(
    app: &Application,
    issuer: &Issuer,
    authenticated: &str,
    email: &str,
    household: &str,
) -> String {
    let continuation = begin_passkey_recovery(app, authenticated, household).await;
    let (authorize, state_cookie) = begin(app, "signin", &continuation).await;
    let code = issuer.code(&authorize, "native-owner-subject", email);
    let signed_in = callback(app, &authorize, &code, &state_cookie, false).await;
    assert_eq!(signed_in.headers()["location"], "/auth/passkey/complete");
    let authenticated = session_cookie(&signed_in);
    let cookie = format!("{authenticated}; {continuation}");
    let scoped = format!("/profile?panel=passkey&household={household}#security");
    for destination in [scoped.as_str(), "/"] {
        assert_passkey_return(app, &cookie, destination).await;
    }
    authenticated
}

async fn begin_passkey_recovery(app: &Application, authenticated: &str, household: &str) -> String {
    let page = app
        .client
        .get(format!(
            "{}/profile?panel=passkey&household={household}",
            app.origin
        ))
        .header("cookie", authenticated)
        .send()
        .await
        .unwrap();
    assert!(page.status().is_success());
    let cookie = format!("{authenticated}; {}", cookies(&page));
    let html = page.text().await.unwrap();
    assert!(html.contains(&format!("name=\"household\" value=\"{household}\"")));
    let csrf = html
        .split_once("data-passkey-sign-in")
        .unwrap()
        .1
        .split_once("name=\"authenticity_token\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let signed_out = super::platform::post_form(
        app,
        &cookie,
        "/logout",
        &[
            ("authenticity_token", csrf),
            ("continue_to", "add_passkey"),
            ("household", household),
        ],
    )
    .await;
    assert_eq!(signed_out.status().as_u16(), 303);
    assert_eq!(signed_out.headers()["location"], "/login");
    signed_out
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|value| value.to_str().unwrap().split(';').next().unwrap())
        .find(|cookie| cookie.starts_with("medtracker_session="))
        .expect("renewed browser session cookie")
        .to_owned()
}

async fn assert_passkey_return(app: &Application, cookie: &str, destination: &str) {
    let complete = app
        .client
        .get(format!("{}/auth/passkey/complete", app.origin))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(complete.status().as_u16(), 303);
    assert_eq!(complete.headers()["location"], destination);
}

async fn graph(app: &Application) -> Value {
    let mut state = serde_json::Map::new();
    for (name, table) in [
        ("accounts", "accounts"),
        ("people", "people"),
        ("households", "households"),
        ("memberships", "household_memberships"),
        ("credentials", "auth_credentials"),
        ("sessions", "identity_sessions"),
        ("queue", "pg_loco_queue"),
    ] {
        let query = Query::select()
            .expr_as(Expr::col("id").count(), "count")
            .from(table)
            .to_owned();
        let count: i64 = app
            .fixture
            .admin
            .query_one_raw(app.fixture.admin.get_database_backend().build(&query))
            .await
            .unwrap()
            .unwrap()
            .try_get("", "count")
            .unwrap();
        state.insert(name.into(), json!(count));
    }
    Value::Object(state)
}

async fn providers(app: &Application, account: i64) -> Vec<String> {
    let query = Query::select()
        .column("id")
        .from("auth_credentials")
        .and_where(Expr::col("user_id").eq(account))
        .and_where(Expr::col("provider_id").eq("oidc"))
        .to_owned();
    app.fixture
        .admin
        .query_all_raw(app.fixture.admin.get_database_backend().build(&query))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_get("", "id").unwrap())
        .collect()
}

async fn verification(app: &Application, identifier: &str) -> Option<String> {
    let query = Query::select()
        .column("value")
        .from("identity_verifications")
        .and_where(Expr::col("identifier").eq(identifier))
        .to_owned();
    app.fixture
        .admin
        .query_one_raw(app.fixture.admin.get_database_backend().build(&query))
        .await
        .unwrap()
        .map(|row| row.try_get("", "value").unwrap())
}

#[tokio::test]
async fn native_oidc_link_failures_return_to_security_once() {
    let issuer = Issuer::new().await;
    let issuer_url = issuer.state.origin.clone();
    let mut app = Application::new_configured(Some("synthetic-dose-occurrence-signing-key"), move |settings| {
        settings["oidc"] = json!({"issuer_url":issuer_url,"client_id":"native-test-client","client_secret":"password","provider_name":"Test Identity"});
    }).await;
    app.client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let auth =
        super::platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email).await;
    for (error, expected) in [
        ("access_denied", "Test Identity linking was cancelled"),
        (
            "temporarily_unavailable",
            "Test Identity is temporarily unavailable",
        ),
        ("expired", "This linking request has expired"),
        (
            "unrecognised",
            "Check that you’re using the correct account",
        ),
    ] {
        let (authorize, cookie) = begin(&app, "link", &auth).await;
        let state = authorize
            .query_pairs()
            .find(|(key, _)| key == "state")
            .unwrap()
            .1;
        if error == "expired" {
            let mut payload: Value =
                serde_json::from_str(&verification(&app, &state).await.unwrap()).unwrap();
            payload["expiresAt"] = json!(1);
            let update = Query::update()
                .table("identity_verifications")
                .value("value", payload.to_string())
                .and_where(Expr::col("identifier").eq(state.as_ref()))
                .to_owned();
            app.fixture
                .admin
                .execute_raw(app.fixture.admin.get_database_backend().build(&update))
                .await
                .unwrap();
        }
        let mut url = url::Url::parse(&format!("{}/auth/oidc/callback", app.origin)).unwrap();
        url.query_pairs_mut()
            .append_pair("state", &state)
            .append_pair("error", error)
            .append_pair("error_description", "private-provider-detail");
        let callback = || app.client.get(url.clone()).header("cookie", &cookie);
        let response = callback().send().await.unwrap();
        assert_eq!(response.headers()["location"], "/profile#security");
        assert_eq!(response.headers()["cache-control"], "no-store");
        let profile = || {
            app.client
                .get(format!("{}/profile", app.origin))
                .header("cookie", &cookie)
        };
        let page = profile().send().await.unwrap().text().await.unwrap();
        assert!(page.contains(expected), "{error}");
        assert!(!page.contains("private-provider-detail"));
        assert!(
            !profile()
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap()
                .contains(expected)
        );
        let replay = callback().send().await.unwrap();
        assert_ne!(replay.headers()["location"], "/profile#security");
        assert!(providers(&app, app.fixture.account.id).await.is_empty());
    }
    let (authorize, cookie) = begin(&app, "link", &auth).await;
    let another =
        super::platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email).await;
    let switched = cookie.replacen(&auth, &another, 1);
    let denied = callback(&app, &authorize, "unknown", &switched, false).await;
    assert_ne!(denied.headers()["location"], "/profile#security");
    let page = app
        .client
        .get(format!("{}/profile", app.origin))
        .header("cookie", switched)
        .send()
        .await
        .unwrap();
    assert_eq!(page.status().as_u16(), 200);
    assert!(!page.text().await.unwrap().contains("data-link-notice"));
    assert!(providers(&app, app.fixture.account.id).await.is_empty());
    app.close().await;
}

#[tokio::test]
async fn native_oidc_signin_checks_local_session_and_requests_account_selection() {
    let issuer = Issuer::new().await;
    let issuer_url = issuer.state.origin.clone();
    let mut app = Application::new_configured(Some("synthetic-dose-occurrence-signing-key"), move |settings| {
        settings["oidc"] = json!({"issuer_url":issuer_url,"client_id":"native-test-client","client_secret":"password"});
    }).await;
    app.client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let (authorize, state_cookie) = begin(&app, "signin", "").await;
    assert!(
        authorize
            .query_pairs()
            .any(|(key, value)| key == "prompt" && value == "select_account")
    );
    assert!(
        authorize
            .query_pairs()
            .any(|(key, value)| key == "code_challenge_method" && value == "S256")
    );
    assert!(
        authorize
            .query_pairs()
            .any(|(key, value)| key == "nonce" && !value.is_empty())
    );
    let code = issuer.code(&authorize, "unknown", "unknown@example.test");
    let failed = callback(&app, &authorize, &code, &state_cookie, true).await;
    let destination = url::Url::parse(&app.origin)
        .unwrap()
        .join(failed.headers()["location"].to_str().unwrap())
        .unwrap();
    assert_eq!(destination.path(), "/login");
    assert!(
        destination
            .query_pairs()
            .any(|(key, value)| key == "error" && value == "state_mismatch")
    );
    assert_eq!(issuer.state.token_calls.load(Ordering::SeqCst), 0);

    let missing_state = app
        .client
        .get(format!("{}/auth/oidc/callback", app.origin))
        .send()
        .await
        .unwrap();
    let missing_state = url::Url::parse(&app.origin)
        .unwrap()
        .join(missing_state.headers()["location"].to_str().unwrap())
        .unwrap();
    assert_eq!(missing_state.path(), "/login");
    assert!(
        missing_state
            .query_pairs()
            .any(|(key, value)| key == "error" && value == "state_not_found")
    );
    assert_eq!(issuer.state.token_calls.load(Ordering::SeqCst), 0);

    let page = app
        .client
        .get(format!("{}/login", app.origin))
        .send()
        .await
        .unwrap();
    let csrf_cookie = cookies(&page);
    let html = page.text().await.unwrap();
    let csrf = html
        .split("name=\"authenticity_token\" value=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let authenticated =
        super::platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email).await;
    let page = app
        .client
        .get(format!("{}/login", app.origin))
        .header("cookie", &authenticated)
        .send()
        .await
        .unwrap();
    assert_eq!(page.status().as_u16(), 303);
    assert_eq!(page.headers()["location"], "/");
    let started = super::platform::post_form(
        &app,
        &format!("{authenticated}; {csrf_cookie}"),
        "/auth/oidc",
        &[("authenticity_token", csrf)],
    )
    .await;
    assert_eq!(started.status().as_u16(), 303);
    assert_eq!(started.headers()["location"], "/");
}

#[tokio::test]
async fn native_oidc_login_errors_are_useful_and_do_not_echo_provider_input() {
    let app = Application::new().await;
    for (code, expected) in [
        (
            "state_mismatch",
            "Your sign-in session expired or could not be verified. Please start sign-in again.",
        ),
        (
            "access_denied",
            "Sign-in was cancelled or denied. Please try again.",
        ),
        (
            "untrusted-provider-message",
            "We could not sign you in with your identity provider. Please try again.",
        ),
    ] {
        let response = app
            .client
            .get(format!(
                "{}/login?error={code}&error_description=private-provider-detail",
                app.origin
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        assert_eq!(response.headers()["cache-control"], "no-store");
        let html = response.text().await.unwrap();
        assert!(html.contains(expected), "{html}");
        assert!(html.contains("role=\"alert\""));
        assert!(!html.contains("private-provider-detail"));
        assert!(!html.contains("untrusted-provider-message"));
    }
}

#[tokio::test]
async fn native_oidc_custom_callback_and_provider_branding_use_generic_configuration() {
    let issuer = Issuer::new().await;
    let issuer_url = issuer.state.origin.clone();
    let public_origin = "http://localhost:5150";
    let mut app = Application::new_configured(
        Some("synthetic-dose-occurrence-signing-key"),
        move |settings| {
            settings["public_origin"] = json!(public_origin);
            settings["oidc"] = json!({
                "issuer_url": issuer_url,
                "client_id": "native-test-client",
                "client_secret": "password",
                "provider_name": "Example <Identity>",
                "redirect_uri": format!("{public_origin}/auth/oidc/return")
            });
        },
    )
    .await;
    app.client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let login = app
        .client
        .get(format!("{}/login", app.origin))
        .send()
        .await
        .unwrap();
    let body = login.text().await.unwrap();
    assert!(body.contains("Sign in with Example &lt;Identity&gt;"));
    assert!(!body.contains("ZITADEL"));
    let registration = super::signup::open_registration(&app).await;
    let registration_page = app
        .client
        .get(format!("{}/auth/oidc/register", app.origin))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(registration_page.contains("Create your account with Example &lt;Identity&gt;"));
    let cookie =
        super::platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email).await;
    for path in [
        "/profile?panel=provider".to_owned(),
        format!(
            "/profile?panel=provider&household={}",
            app.fixture.household.slug
        ),
        format!("/profile?household={}", app.fixture.household.slug),
    ] {
        let response = app
            .client
            .get(format!("{}{path}", app.origin))
            .header("cookie", &cookie)
            .send()
            .await
            .unwrap();
        assert!(
            response.status().is_success(),
            "{path}: {}",
            response.status()
        );
        let html = response.text().await.unwrap();
        assert!(
            html.contains("Example &lt;Identity&gt;"),
            "{path}: configured provider name missing"
        );
        assert!(
            !html.contains("%{provider}"),
            "{path}: unresolved provider placeholder"
        );
        assert!(
            !html.contains("OpenID Connect"),
            "{path}: fallback replaced configured provider name"
        );
    }
    let (authorize, state_cookie) = begin(&app, "register", "").await;
    assert_eq!(
        authorize
            .query_pairs()
            .find(|(key, _)| key == "redirect_uri")
            .unwrap()
            .1,
        format!("{public_origin}/auth/oidc/return")
    );
    let code = issuer.code(
        &authorize,
        "custom-callback",
        &format!("custom-oidc-{}@example.test", uuid::Uuid::new_v4()),
    );
    let response = callback(&app, &authorize, &code, &state_cookie, false).await;
    assert!(response.status().is_redirection());
    assert_eq!(issuer.state.token_calls.load(Ordering::SeqCst), 1);
    assert_eq!(response.headers()["location"], "/auth/passkey/setup");
    assert!(
        app.client
            .get(format!("{}/auth/zitadel/callback", app.origin))
            .send()
            .await
            .unwrap()
            .status()
            .is_client_error()
    );
    super::signup::restore_registration(&app, registration).await;
}

#[tokio::test]
async fn native_oidc_registration_signin_link_unlink_and_state_replay_use_mounted_provider() {
    let issuer = Issuer::new().await;
    let settings = issuer.state.origin.clone();
    let mut app=Application::new_configured(Some("synthetic-dose-occurrence-signing-key"),move |value|value["oidc"]=json!({"issuer_url":settings,"provider_name":"Example Identity","client_id":"native-test-client","client_secret":"synthetic-native-client-secret"})).await;
    app.client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap();
    let registration = super::signup::open_registration(&app).await;
    let owner_email = format!("new-oidc-owner-{}@example.test", uuid::Uuid::new_v4());
    let before = graph(&app).await;
    let (authorize, state_cookie) = begin(&app, "register", "").await;
    let code = issuer.code(
        &authorize,
        "tampered-subject",
        &format!("tampered-oidc-{}@example.test", uuid::Uuid::new_v4()),
    );
    let denied = callback(&app, &authorize, &code, &state_cookie, true).await;
    assert!(denied.status().is_redirection());
    assert_eq!(issuer.state.token_calls.load(Ordering::SeqCst), 0);
    assert_eq!(graph(&app).await, before);
    let (authorize, state_cookie) = begin(&app, "register", "").await;
    let code = issuer.code(
        &authorize,
        "wrong-nonce",
        &format!("wrong-nonce-oidc-{}@example.test", uuid::Uuid::new_v4()),
    );
    let denied = callback(&app, &authorize, &code, &state_cookie, false).await;
    assert!(denied.status().is_redirection());
    assert_eq!(graph(&app).await, before);
    app_settings::Entity::update_many()
        .col_expr(app_settings::Column::InviteOnly, Expr::value(true))
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    let (authorize, state_cookie) = begin(&app, "register", "").await;
    let code = issuer.code(
        &authorize,
        "closed-registration",
        &format!("closed-oidc-{}@example.test", uuid::Uuid::new_v4()),
    );
    let denied = callback(&app, &authorize, &code, &state_cookie, false).await;
    assert!(denied.status().is_redirection());
    assert_eq!(graph(&app).await, before);
    app_settings::Entity::update_many()
        .col_expr(app_settings::Column::InviteOnly, Expr::value(false))
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    let (authorize, state_cookie) = begin(&app, "register", "").await;
    let code = issuer.code(&authorize, "native-owner-subject", &owner_email);
    let signed_in = callback(&app, &authorize, &code, &state_cookie, false).await;
    let status = signed_in.status();
    let cookie = session_cookie(&signed_in);
    assert!(status.is_redirection());
    let account = accounts::Entity::find()
        .filter(accounts::Column::Email.eq(&owner_email))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let account_id = account.id;
    let person = people::Entity::find_by_id(account.person_id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let membership = household_memberships::Entity::find()
        .filter(household_memberships::Column::PersonId.eq(person.id))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let household = households::Entity::find_by_id(membership.household_id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let native = Query::select()
        .columns(["email_verified", "metadata"])
        .from("accounts")
        .and_where(Expr::col("id").eq(account_id))
        .to_owned();
    let native = app
        .fixture
        .admin
        .query_one_raw(app.fixture.admin.get_database_backend().build(&native))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(account.status, 2);
    assert_eq!(account.person_id, person.id);
    assert!(native.try_get::<bool>("", "email_verified").unwrap());
    assert_eq!(
        super::signup::legacy_column_count(&app, "users", "password_digest").await,
        0
    );
    assert_eq!(native.try_get::<Value>("", "metadata").unwrap(), json!({}));
    assert_eq!(providers(&app, account_id).await.len(), 1);
    let sessions = graph(&app).await["sessions"].clone();
    let token_calls = issuer.state.token_calls.load(Ordering::SeqCst);
    let replay = callback(&app, &authorize, &code, &state_cookie, false).await;
    assert!(replay.status().is_redirection());
    assert_eq!(graph(&app).await["sessions"], sessions);
    assert_eq!(issuer.state.token_calls.load(Ordering::SeqCst), token_calls);
    let login_page = app
        .client
        .get(format!("{}/login", app.origin))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(login_page.status().as_u16(), 303);
    assert_eq!(login_page.headers()["location"], "/auth/passkey/setup");
    let setup = app
        .client
        .get(format!("{}/auth/passkey/setup", app.origin))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(setup.status().as_u16(), 200);
    let setup = setup.text().await.unwrap();
    assert!(
        setup.contains("data-complete-onboarding"),
        "provider-only setup must expose Continue: {setup}"
    );
    assert!(
        !setup.contains("data-passkey-enrolment"),
        "provider registration must not require another credential"
    );
    let complete = app
        .client
        .post(format!("{}/api/auth/onboarding/complete", app.origin))
        .header("origin", app.context.config.server.full_url())
        .header("cookie", &cookie)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(complete.status().as_u16(), 200);
    let care = app
        .client
        .get(format!(
            "{}/households/{}/medications",
            app.origin, household.slug
        ))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    let status = care.status();
    let body = care.text().await.unwrap();
    assert_eq!(status.as_u16(), 200, "{body}");
    let request_reset = app
        .client
        .post(format!("{}/api/auth/request-password-reset", app.origin))
        .header("origin", app.context.config.server.full_url())
        .json(&json!({"email":owner_email,"redirectTo":"/reset-password/confirm"}))
        .send()
        .await
        .unwrap();
    assert_eq!(request_reset.status().as_u16(), 200);
    let messages =
        super::native_password_reset::queued_mail(&app, &owner_email, "Reset your password").await;
    assert_eq!(messages.len(), 1);
    let mail = &messages[0];
    let reset = url::Url::parse(
        mail["text"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .last()
            .unwrap(),
    )
    .unwrap();
    let reset_token = reset.path_segments().unwrap().next_back().unwrap();
    let reset = app
        .client
        .post(format!("{}/api/auth/reset-password", app.origin))
        .header("origin", app.context.config.server.full_url())
        .json(&json!({"token":reset_token,"newPassword":"Native-oidc-local-passphrase-42"}))
        .send()
        .await
        .unwrap();
    assert_eq!(reset.status().as_u16(), 200);
    let login = app
        .client
        .post(format!("{}/api/auth/sign-in/email", app.origin))
        .header("origin", app.context.config.server.full_url())
        .json(&json!({"email":owner_email,"password":"Native-oidc-local-passphrase-42"}))
        .send()
        .await
        .unwrap();
    assert_eq!(login.status().as_u16(), 200);
    let cookie = session_cookie(&login);
    let provider_id = providers(&app, account_id)
        .await
        .into_iter()
        .next()
        .unwrap();
    assert!(uuid::Uuid::parse_str(&provider_id).is_ok());
    let unlink = app
        .client
        .post(format!("{}/api/auth/unlink-account", app.origin))
        .header("origin", app.context.config.server.full_url())
        .header("cookie", &cookie)
        .json(&json!({"accountId":provider_id}))
        .send()
        .await
        .unwrap();
    let status = unlink.status();
    let body = unlink.text().await.unwrap();
    assert_eq!(status.as_u16(), 200, "{body}");
    let graph_unlinked = graph(&app).await;
    let (authorize, state_cookie) = begin(&app, "signin", "").await;
    let code = issuer.code(&authorize, "native-owner-subject", &owner_email);
    let denied = callback(&app, &authorize, &code, &state_cookie, false).await;
    assert!(denied.status().is_redirection());
    assert_eq!(graph(&app).await, graph_unlinked);
    let (authorize, state_cookie) = begin(&app, "link", &cookie).await;
    let code = issuer.code(&authorize, "native-owner-subject", &owner_email);
    let linked = callback(&app, &authorize, &code, &state_cookie, false).await;
    assert!(linked.status().is_redirection());
    assert_eq!(linked.headers()["location"], "/profile#security");
    let count = providers(&app, account_id).await.len();
    assert_eq!(count, 1);
    let before = graph(&app).await;
    let (authorize, state_cookie) = begin(&app, "signin", "").await;
    let code = issuer.code(&authorize, "native-owner-subject", &owner_email);
    let signed_in = callback(&app, &authorize, &code, &state_cookie, false).await;
    assert!(signed_in.status().is_redirection());
    assert_eq!(signed_in.headers()["location"], "/auth/passkey/complete");
    let cookie = session_cookie(&signed_in);
    let session = app
        .client
        .get(format!("{}/api/auth/get-session", app.origin))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    let body: Value = session.json().await.unwrap();
    assert_eq!(body["user"]["id"].as_str().unwrap(), account_id.to_string());
    let after = graph(&app).await;
    for name in [
        "accounts",
        "people",
        "households",
        "memberships",
        "credentials",
    ] {
        assert_eq!(before[name], after[name], "{name}");
    }
    let cookie =
        recover_passkey_through_oidc(&app, &issuer, &cookie, &owner_email, &household.slug).await;
    let original = super::platform::fixture_session(&app, app.fixture.account.id).await;
    let continuation = begin_passkey_recovery(&app, &original, &app.fixture.household.slug).await;
    assert_passkey_return(&app, &format!("{cookie}; {continuation}"), "/").await;

    let original = super::platform::fixture_session(&app, app.fixture.account.id).await;
    let continuation = begin_passkey_recovery(&app, &original, &household.slug).await;
    let refreshed = super::platform::fixture_session(&app, app.fixture.account.id).await;
    assert_passkey_return(
        &app,
        &format!("{refreshed}; {continuation}"),
        "/profile?panel=passkey#security",
    )
    .await;
    provider_support_retry(&app, &issuer, &cookie, account_id, &owner_email).await;
    let now = chrono::Utc::now().naive_utc();
    household_memberships::ActiveModel {
        household_id: Set(household.id),
        person_id: Set(app.fixture.adult.id),
        role: Set("owner".into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let operation = app
        .client
        .post(format!("{}/api/auth/security/operation/start", app.origin))
        .header("origin", app.context.config.server.full_url())
        .header("cookie", &cookie)
        .json(&json!({"action":"close_account"}))
        .send()
        .await
        .unwrap();
    let status = operation.status();
    let operation: Value = operation.json().await.unwrap();
    assert_eq!(status.as_u16(), 200, "{operation}");
    let operation_id = operation["operation_id"].as_str().unwrap();
    let identifier = format!("password-change:{operation_id}");
    let original = verification(&app, &identifier).await.unwrap();
    let (authorize, state_cookie) =
        begin_operation(&app, "operation", &cookie, Some(operation_id)).await;
    let code = issuer.code(&authorize, "native-owner-subject", &owner_email);
    let proved = callback(&app, &authorize, &code, &state_cookie, false).await;
    let proof_cookie = session_cookie(&proved);
    assert!(proved.status().is_redirection());
    let complete_url = format!(
        "{}/account/security/provider/confirm?operation_id={operation_id}",
        app.origin
    );
    let fault = format!("oidc_closure_notice_{}", uuid::Uuid::new_v4().simple());
    // SeaORM has no trigger or PL/pgSQL function builder. Whole-run exclusivity
    // isolates this registration policy and schema fault; objects are removed below.
    app.fixture.admin.execute_unprepared(&format!("CREATE FUNCTION {fault}() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'synthetic provider closure notice failure'; END $$; CREATE TRIGGER {fault} BEFORE INSERT ON pg_loco_queue FOR EACH ROW WHEN(NEW.task_data->>'subject'='Account closed') EXECUTE FUNCTION {fault}()")).await.unwrap();
    let failed = app
        .client
        .get(&complete_url)
        .header("cookie", &proof_cookie)
        .send()
        .await;
    app.fixture
        .admin
        .execute_unprepared(&format!(
            "DROP TRIGGER {fault} ON pg_loco_queue; DROP FUNCTION {fault}()"
        ))
        .await
        .unwrap();
    assert_invalid_provider_operation(failed.unwrap()).await;
    assert_eq!(
        accounts::Entity::find_by_id(account_id)
            .one(&app.fixture.admin)
            .await
            .unwrap()
            .unwrap()
            .status,
        2
    );
    assert_eq!(verification(&app, &identifier).await.unwrap(), original);
    let closed = app
        .client
        .get(&complete_url)
        .header("cookie", &proof_cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(closed.status().as_u16(), 303);
    assert_eq!(closed.headers()["location"], "/login");
    assert_eq!(
        accounts::Entity::find_by_id(account_id)
            .one(&app.fixture.admin)
            .await
            .unwrap()
            .unwrap()
            .status,
        3
    );
    assert!(verification(&app, &identifier).await.is_none());
    assert_eq!(
        super::native_password_reset::queued_mail(&app, &owner_email, "Account closed")
            .await
            .len(),
        1
    );
    super::signup::restore_registration(&app, registration).await;
    app.close().await;
}

async fn provider_support_retry(
    app: &Application,
    issuer: &Issuer,
    cookie: &str,
    account_id: i64,
    owner_email: &str,
) {
    let now = chrono::Utc::now().naive_utc();
    let admin = platform_admins::ActiveModel {
        account_id: Set(account_id),
        status: Set("active".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let operation=app.client.post(format!("{}/api/auth/security/operation/start",app.origin)).header("origin",app.context.config.server.full_url()).header("cookie",cookie).json(&json!({"action":"support_request","household_id":app.fixture.household.id,"reason":"Native provider support proof"})).send().await.unwrap();
    let status = operation.status();
    let operation: Value = operation.json().await.unwrap();
    assert_eq!(status.as_u16(), 200, "{operation}");
    let operation_id = operation["operation_id"].as_str().unwrap();
    let identifier = format!("password-change:{operation_id}");
    let original = verification(app, &identifier).await.unwrap();
    let (authorize, state_cookie) =
        begin_operation(app, "operation", cookie, Some(operation_id)).await;
    let code = issuer.code(&authorize, "native-owner-subject", owner_email);
    let proof = callback(app, &authorize, &code, &state_cookie, false).await;
    assert!(proof.status().is_redirection());
    let proof_cookie = session_cookie(&proof);
    let fault = format!("oidc_support_audit_{}", uuid::Uuid::new_v4().simple());
    // SeaORM has no trigger or PL/pgSQL function builder. The caller reserves
    // whole-run exclusivity; both schema objects are removed before retry.
    app.fixture.admin.execute_unprepared(&format!("CREATE FUNCTION {fault}() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'synthetic provider support audit failure'; END $$; CREATE TRIGGER {fault} BEFORE INSERT ON versions FOR EACH ROW WHEN(NEW.event='platform/support/requested') EXECUTE FUNCTION {fault}()")).await.unwrap();
    let complete_url = format!(
        "{}/account/security/provider/confirm?operation_id={operation_id}",
        app.origin
    );
    let failed = app
        .client
        .get(&complete_url)
        .header("cookie", &proof_cookie)
        .send()
        .await;
    app.fixture
        .admin
        .execute_unprepared(&format!(
            "DROP TRIGGER {fault} ON versions; DROP FUNCTION {fault}()"
        ))
        .await
        .unwrap();
    assert_invalid_provider_operation(failed.unwrap()).await;
    assert_eq!(verification(app, &identifier).await.unwrap(), original);
    assert_eq!(support_requests(app, admin.id).await, 0);
    let retry = app
        .client
        .get(&complete_url)
        .header("cookie", &proof_cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(retry.status().as_u16(), 303);
    assert_eq!(retry.headers()["location"], "/administration/support");
    assert!(verification(app, &identifier).await.is_none());
    assert_eq!(support_requests(app, admin.id).await, 1);
    let replay = app
        .client
        .get(&complete_url)
        .header("cookie", &proof_cookie)
        .send()
        .await
        .unwrap();
    assert_invalid_provider_operation(replay).await;
    let count = support_requests(app, admin.id).await;
    assert_eq!(count, 1);
    let mut admin = admin.into_active_model();
    admin.status = Set("revoked".into());
    admin.update(&app.fixture.admin).await.unwrap();
}

async fn support_requests(app: &Application, admin: i64) -> u64 {
    support_access_sessions::Entity::find()
        .filter(support_access_sessions::Column::PlatformAdminId.eq(admin))
        .count(&app.fixture.admin)
        .await
        .unwrap()
}

async fn assert_invalid_provider_operation(response: reqwest::Response) {
    assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert!(!response.headers().contains_key("location"));
    let body = response.text().await.unwrap();
    assert!(body.contains("data-profile-dialog-host"));
    assert!(body.contains("data-flow-kind=\"operation\""));
    assert!(body.contains("data-flow-outcome=\"invalid\""));
    assert!(!body.contains("Profile updated"));
}
