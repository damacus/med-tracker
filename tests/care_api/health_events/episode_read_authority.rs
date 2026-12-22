use super::*;
use axum::http::{Method, StatusCode, header};
use loco_rs::{TestServer, boot::BootResult};
use med_tracker::models::{
    _entities::account_lockouts,
    access::{self, HouseholdScope, PersonAccess, TenantTransaction},
    entities::identity_session,
    errors::OperationError,
};
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_sdk::trace::{InMemorySpanExporter, Sampler, SdkTracerProvider};
use sea_orm::sea_query::{Expr, Func, LockType, SelectStatement};
use sea_orm::{DatabaseConnection, DatabaseTransaction, QuerySelect, TransactionTrait};
use std::time::Duration;
use tracing::instrument::WithSubscriber;
use tracing_subscriber::{filter::filter_fn, prelude::*};

#[path = "episode_read_changes.rs"]
mod changes;

async fn assert_rechecks(
    standard: &TenantTransaction,
    read: &TenantTransaction,
    failure: OperationError,
) {
    assert_eq!(access::recheck(standard).await, Err(failure.clone()));
    assert_eq!(access::recheck(read).await, Err(failure));
}

async fn assert_fresh_denial(app: &Application, scope: &HouseholdScope, failure: OperationError) {
    let db = &app.context.db;
    let settings = app.context.config.settings.as_ref();
    assert_eq!(
        access::begin(db, scope, settings).await.err(),
        Some(failure.clone())
    );
    assert_eq!(
        access::begin_browser_read(db, scope, settings).await.err(),
        Some(failure)
    );
}

#[tokio::test]
async fn episode_page_database_read_authority_rechecks_live_changes() {
    let app = Application::new().await;
    let db = &app.context.db;
    let settings = app.context.config.settings.as_ref();
    let scope = app.fixture.scope();
    let missing = HouseholdScope {
        household_id: i64::MAX,
        ..scope.clone()
    };
    let standard = access::begin(db, &scope, settings).await.unwrap();
    let read = access::begin_browser_read(db, &scope, settings)
        .await
        .unwrap();
    assert_eq!(read.membership(), standard.membership());
    assert_fresh_denial(&app, &missing, OperationError::NotFound).await;
    assert_read_permissions(&app, &read).await;
    assert_account_changes(&app, &missing, &standard, &read).await;
    assert_membership_changes(&app, &scope, &standard, &read).await;

    read.rollback().await.unwrap();
    standard.rollback().await.unwrap();
    app.close().await;
}

async fn assert_read_permissions(app: &Application, read: &TenantTransaction) {
    let span = tracing::Span::none();
    let calls = med_tracker::telemetry::db::scope(&span, async {
        access::recheck(read).await.unwrap();
        med_tracker::telemetry::db::snapshot().unwrap().0
    })
    .await;
    assert_eq!(calls, 1);
    access::require_person_access(read, app.fixture.minor.id, PersonAccess::View)
        .await
        .unwrap();
    access::require_person_access(read, app.fixture.minor.id, PersonAccess::Record)
        .await
        .unwrap();
    assert_eq!(
        access::require_person_access(read, app.fixture.minor.id, PersonAccess::Manage).await,
        Err(OperationError::Forbidden)
    );
    access::require_person_access(read, app.fixture.adult.id, PersonAccess::Manage)
        .await
        .unwrap();
}

async fn assert_account_changes(
    app: &Application,
    missing: &HouseholdScope,
    standard: &TenantTransaction,
    read: &TenantTransaction,
) {
    let now = chrono::Utc::now().naive_utc();
    let expired = account_lockouts::ActiveModel {
        account_id: Set(app.fixture.account.id),
        deadline: Set(now - chrono::Duration::hours(1)),
        key: Set(uuid::Uuid::new_v4().to_string()),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    access::recheck(read).await.unwrap();
    let mut locked = expired.into_active_model();
    locked.deadline = Set(now + chrono::Duration::hours(1));
    locked.update(&app.fixture.admin).await.unwrap();
    assert_rechecks(standard, read, OperationError::Unauthenticated).await;
    assert_fresh_denial(app, missing, OperationError::Unauthenticated).await;
    account_lockouts::Entity::delete_by_id(app.fixture.account.id)
        .exec(&app.fixture.admin)
        .await
        .unwrap();

    let mut deactivated = app.fixture.account.clone().into_active_model();
    deactivated.active = Set(false);
    let mut restored = deactivated
        .update(&app.fixture.admin)
        .await
        .unwrap()
        .into_active_model();
    assert_rechecks(standard, read, OperationError::Unauthenticated).await;
    restored.active = Set(true);
    restored.status = Set(1);
    let mut activated = restored
        .update(&app.fixture.admin)
        .await
        .unwrap()
        .into_active_model();
    assert_rechecks(standard, read, OperationError::Unauthenticated).await;
    activated.status = Set(2);
    activated.update(&app.fixture.admin).await.unwrap();
    access::recheck(read).await.unwrap();
}

async fn assert_membership_changes(
    app: &Application,
    scope: &HouseholdScope,
    standard: &TenantTransaction,
    read: &TenantTransaction,
) {
    let mut archived = app.fixture.household.clone().into_active_model();
    archived.lifecycle_state = Set("archived".into());
    let mut restored = archived
        .update(&app.fixture.admin)
        .await
        .unwrap()
        .into_active_model();
    assert_rechecks(standard, read, OperationError::Forbidden).await;
    assert_fresh_denial(app, scope, OperationError::Forbidden).await;
    restored.lifecycle_state = Set("active".into());
    restored.update(&app.fixture.admin).await.unwrap();

    let mut demoted = app.fixture.membership.clone().into_active_model();
    demoted.role = Set("member".into());
    let mut changed = demoted
        .update(&app.fixture.admin)
        .await
        .unwrap()
        .into_active_model();
    assert_rechecks(standard, read, OperationError::Forbidden).await;
    changed.role = Set(app.fixture.membership.role.clone());
    changed.permissions_version = Set(app.fixture.membership.permissions_version + 1);
    let mut revoked = changed
        .update(&app.fixture.admin)
        .await
        .unwrap()
        .into_active_model();
    assert_rechecks(standard, read, OperationError::Forbidden).await;
    revoked.permissions_version = Set(app.fixture.membership.permissions_version);
    revoked.status = Set("revoked".into());
    let mut status_revoked = revoked
        .update(&app.fixture.admin)
        .await
        .unwrap()
        .into_active_model();
    assert_rechecks(standard, read, OperationError::Forbidden).await;
    assert_fresh_denial(app, scope, OperationError::Forbidden).await;

    status_revoked.status = Set("active".into());
    status_revoked.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
    status_revoked.update(&app.fixture.admin).await.unwrap();
    assert_rechecks(standard, read, OperationError::Forbidden).await;
    assert_fresh_denial(app, scope, OperationError::Forbidden).await;
}

#[tokio::test]
async fn episode_page_database_excludes_an_active_foreign_household() {
    let app = Application::new().await;
    let foreign = Application::new().await;
    let foreign_scope = HouseholdScope {
        household_id: foreign.fixture.household.id,
        ..app.fixture.scope()
    };
    assert_fresh_denial(&app, &foreign_scope, OperationError::Forbidden).await;

    let token = foreign.token().await;
    let episode = journal_episode(&foreign, foreign.fixture.adult.id, &token).await;
    let cookie = platform::fixture_session(&foreign, foreign.fixture.account.id).await;
    let allowed = foreign
        .client
        .get(format!("{}{}", foreign.origin, episode))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(allowed.status().as_u16(), 200);
    let expected = "Synthetic episode journal";
    assert!(allowed.text().await.unwrap().as_str().contains(expected));

    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let malformed = app
        .client
        .get(format!("{}{}?before_dose=invalid", app.origin, episode))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(malformed.status().as_u16(), 400);
    assert!(!malformed.text().await.unwrap().as_str().contains(expected));
    let denied = app
        .client
        .get(format!("{}{}", app.origin, episode))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status().as_u16(), 403);
    assert!(!denied.text().await.unwrap().as_str().contains(expected));

    foreign.close().await;
    app.close().await;
}

async fn boot_episode_server(app: &Application) -> (BootResult, TestServer) {
    let mut boot = med_tracker::app::App::boot(
        StartMode::ServerOnly,
        &Environment::Test,
        app.context.config.clone(),
    )
    .await
    .unwrap();
    let router = boot
        .router
        .take()
        .unwrap()
        .layer(axum::Extension(axum::extract::ConnectInfo(
            std::net::SocketAddr::from(([127, 0, 0, 1], 1234)),
        )));
    let server = TestServer::builder()
        .mock_transport()
        .build(router)
        .unwrap();
    (boot, server)
}

async fn close_episode_server(boot: BootResult, server: TestServer, app: Application) {
    drop(server);
    boot.app_context
        .queue_provider
        .as_ref()
        .unwrap()
        .shutdown()
        .unwrap();
    boot.app_context.db.close().await.unwrap();
    app.close().await;
}

#[tokio::test]
async fn episode_page_database_rechecks_lockout_after_waiting_for_session() {
    assert_episode_read_denied_after_session_wait(SessionWait::Lockout).await;
}

#[tokio::test]
async fn episode_page_database_rechecks_expiry_after_waiting_for_session() {
    assert_episode_read_denied_after_session_wait(SessionWait::Expiry).await;
}

#[tokio::test]
async fn episode_page_database_rechecks_deactivation_after_waiting_for_session() {
    assert_episode_read_denied_after_session_wait(SessionWait::Deactivation).await;
}

enum SessionWait {
    Lockout,
    Expiry,
    Deactivation,
}

async fn fixture_browser_session(app: &Application) -> identity_session::Model {
    identity_session::Entity::find()
        .filter(identity_session::Column::UserId.eq(app.fixture.account.id))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .expect("the fixture browser session exists")
}

async fn lock_session(admin: &DatabaseConnection, session_id: i64) -> DatabaseTransaction {
    let session_lock = admin.begin().await.unwrap();
    identity_session::Entity::find_by_id(session_id)
        .lock(LockType::Update)
        .one(&session_lock)
        .await
        .unwrap()
        .expect("the fixture browser session exists");
    session_lock
}

async fn wait_for_observation(
    admin: &DatabaseConnection,
    query: &SelectStatement,
    seconds: u64,
    failure: &str,
) {
    let statement = admin.get_database_backend().build(query);
    tokio::time::timeout(Duration::from_secs(seconds), async {
        while admin
            .query_one_raw(statement.clone())
            .await
            .unwrap()
            .is_none()
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect(failure);
}

async fn wait_for_session_reader(admin: &DatabaseConnection, session_lock: &DatabaseTransaction) {
    wait_for_share(admin, session_lock, "%identity_sessions%FOR SHARE%").await;
}

async fn wait_for_share(
    admin: &DatabaseConnection,
    held: &DatabaseTransaction,
    pattern: &'static str,
) {
    use sea_orm::sea_query::{ExprTrait, extension::postgres::PgExpr};

    let backend_pid = Query::select()
        .expr_as(Func::cust("pg_backend_pid"), "pid")
        .to_owned();
    let blocker: i32 = held
        .query_one_raw(held.get_database_backend().build(&backend_pid))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "pid")
        .unwrap();
    let waiting = Query::select()
        .column("pid")
        .from(("pg_catalog", "pg_stat_activity"))
        .and_where(Expr::col("datname").eq(Func::cust("current_database")))
        .and_where(Expr::col("wait_event_type").eq("Lock"))
        .and_where(Expr::col("query").ilike(pattern))
        .and_where(
            Expr::val(blocker)
                .eq(Func::cust("ANY").arg(Func::cust("pg_blocking_pids").arg(Expr::col("pid")))),
        )
        .limit(1)
        .to_owned();
    wait_for_observation(
        admin,
        &waiting,
        3,
        "episode read must wait for FOR SHARE on the held row",
    )
    .await;
}

async fn set_session_expiry(
    admin: &DatabaseConnection,
    session_id: i64,
) -> chrono::DateTime<chrono::Utc> {
    let clock = Query::select()
        .expr_as(Func::cust("clock_timestamp"), "now")
        .to_owned();
    let now: chrono::DateTime<chrono::Utc> = admin
        .query_one_raw(admin.get_database_backend().build(&clock))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "now")
        .unwrap();
    let expiry = now + chrono::Duration::seconds(4);
    identity_session::ActiveModel {
        id: Set(session_id),
        expires_at: Set(expiry),
        ..Default::default()
    }
    .update(admin)
    .await
    .unwrap();
    expiry
}

async fn assert_episode_read_denied_after_session_wait(change: SessionWait) {
    use sea_orm::sea_query::ExprTrait;

    let app = Application::new().await;
    let account = app.fixture.account.id;
    let token = app.token().await;
    let episode = journal_episode(&app, app.fixture.adult.id, &token).await;
    let (boot, server) = boot_episode_server(&app).await;
    let cookie = crate::session_fixture::browser_cookie(&boot.app_context, account, true).await;
    let initial = episode_html(&server, &episode, &cookie).await;
    assert!(initial.as_str().contains("Synthetic episode journal"));

    let admin = &app.fixture.admin;
    let session = fixture_browser_session(&app).await;
    let expiry = if matches!(change, SessionWait::Expiry) {
        Some(set_session_expiry(admin, session.id).await)
    } else {
        None
    };
    let session_lock = lock_session(admin, session.id).await;
    let invalidate = async {
        wait_for_session_reader(admin, &session_lock).await;
        match change {
            SessionWait::Expiry => {
                let elapsed = Query::select()
                    .expr(Expr::val(1))
                    .and_where(Expr::val(expiry.unwrap()).lte(Func::cust("clock_timestamp")))
                    .to_owned();
                wait_for_observation(
                    admin,
                    &elapsed,
                    5,
                    "the session must expire before releasing the lock",
                )
                .await;
            }
            SessionWait::Lockout => {
                account_lockouts::ActiveModel {
                    account_id: Set(account),
                    key: Set(uuid::Uuid::new_v4().to_string()),
                    deadline: Set(chrono::Utc::now().naive_utc() + chrono::Duration::hours(1)),
                    ..Default::default()
                }
                .insert(&session_lock)
                .await
                .unwrap();
            }
            SessionWait::Deactivation => {
                let mut account = app.fixture.account.clone().into_active_model();
                account.active = Set(false);
                account.update(&session_lock).await.unwrap();
            }
        }
        session_lock.commit().await.unwrap();
    };
    let request = server.get(&episode).add_header("cookie", cookie);
    let (denied, ()) = tokio::join!(request, invalidate);
    assert_eq!(denied.status_code(), StatusCode::SEE_OTHER);
    assert_eq!(denied.header(header::LOCATION), "/login");
    assert!(!denied.text().as_str().contains("Synthetic episode journal"));

    close_episode_server(boot, server, app).await;
}

#[tokio::test]
async fn episode_get_rechecks_the_session_after_actor_lookup() {
    assert_denied_after_actor_lookup(ActorChange::RevokeSession).await;
}

#[tokio::test]
async fn episode_get_denies_permission_version_drift_after_actor_lookup() {
    assert_denied_after_actor_lookup(ActorChange::ChangePermissions).await;
}

enum ActorChange {
    RevokeSession,
    ChangePermissions,
}

async fn assert_denied_after_actor_lookup(change: ActorChange) {
    let app = Application::new_single_connection(None).await;
    let token = app.token().await;
    let episode = journal_episode(&app, app.fixture.adult.id, &token).await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_episode_server(&app).await;
    let initial = server
        .get(&episode)
        .add_header("cookie", cookie.as_str())
        .await;
    assert_eq!(initial.status_code(), StatusCode::OK);
    assert!(
        initial
            .text()
            .as_str()
            .contains("Synthetic episode journal")
    );

    let admin = &app.fixture.admin;
    let session = fixture_browser_session(&app).await;
    let session_lock = lock_session(admin, session.id).await;
    let invalidate = async {
        wait_for_session_reader(admin, &session_lock).await;
        // Queue ahead of fresh tenant validation in this app's single-connection pool.
        let mut next_transaction = std::pin::pin!(boot.app_context.db.begin());
        assert!(futures_util::poll!(&mut next_transaction).is_pending());
        session_lock.rollback().await.unwrap();
        let gate = tokio::time::timeout(Duration::from_secs(3), next_transaction)
            .await
            .expect("actor lookup must release its connection before tenant validation")
            .unwrap();
        match change {
            ActorChange::RevokeSession => {
                let mut revoked = session.into_active_model();
                revoked.active = Set(false);
                revoked.update(admin).await.unwrap();
            }
            ActorChange::ChangePermissions => {
                let mut member = app.fixture.membership.clone().into_active_model();
                member.permissions_version = Set(app.fixture.membership.permissions_version + 1);
                let changed = member.update(admin).await.unwrap();
                assert_eq!(changed.status, "active");
                assert!(changed.revoked_at.is_none());
                assert_eq!(changed.role, app.fixture.membership.role);
            }
        }
        gate.rollback().await.unwrap();
    };

    let request = server.get(&episode).add_header("cookie", cookie);
    let (denied, ()) = tokio::join!(request, invalidate);
    match change {
        ActorChange::RevokeSession => {
            assert_eq!(denied.status_code(), StatusCode::SEE_OTHER);
            assert_eq!(denied.header(header::LOCATION), "/login");
        }
        ActorChange::ChangePermissions => assert_eq!(denied.status_code(), StatusCode::FORBIDDEN),
    }
    assert!(!denied.text().as_str().contains("Synthetic episode journal"));

    close_episode_server(boot, server, app).await;
}

#[tokio::test]
async fn episode_get_rejects_malformed_query_and_denies_missing_authority() {
    let app = Application::new().await;
    let token = app.token().await;
    let episode = journal_episode(&app, app.fixture.adult.id, &token).await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_episode_server(&app).await;

    let malformed = format!("{episode}?before_dose=not-an-integer");
    for response in [
        server
            .get(&malformed)
            .add_header("cookie", cookie.as_str())
            .await,
        server.get(&malformed).await,
    ] {
        assert_eq!(response.status_code(), StatusCode::BAD_REQUEST);
        assert!(
            !response
                .text()
                .as_str()
                .contains("Synthetic episode journal")
        );
    }

    let missing_slug = episode.replace(
        &app.fixture.household.slug,
        &uuid::Uuid::new_v4().to_string(),
    );
    let missing = server.get(&missing_slug).add_header("cookie", cookie).await;
    assert_eq!(missing.status_code(), StatusCode::FORBIDDEN);
    assert!(
        !missing
            .text()
            .as_str()
            .contains("Synthetic episode journal")
    );

    let anonymous = server.get(&episode).await;
    assert_eq!(anonymous.status_code(), StatusCode::SEE_OTHER);
    assert_eq!(anonymous.header(header::LOCATION), "/login");
    assert!(
        !anonymous
            .text()
            .as_str()
            .contains("Synthetic episode journal")
    );

    close_episode_server(boot, server, app).await;
}

#[tokio::test]
async fn episode_head_preserves_authenticated_and_anonymous_responses() {
    let app = Application::new().await;
    let token = app.token().await;
    let episode = journal_episode(&app, app.fixture.adult.id, &token).await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_episode_server(&app).await;

    let allowed = server
        .method(Method::HEAD, &episode)
        .add_header("cookie", cookie)
        .await;
    assert_eq!(allowed.status_code(), StatusCode::OK);
    assert!(allowed.as_bytes().is_empty());

    let denied = server.method(Method::HEAD, &episode).await;
    assert_eq!(denied.status_code(), StatusCode::SEE_OTHER);
    assert_eq!(denied.header(header::LOCATION), "/login");
    assert!(denied.as_bytes().is_empty());

    close_episode_server(boot, server, app).await;
}

struct EpisodeQueryBudget {
    dispatch: tracing::Dispatch,
    exporter: InMemorySpanExporter,
    provider: SdkTracerProvider,
}

impl EpisodeQueryBudget {
    fn new() -> Self {
        let exporter = InMemorySpanExporter::default();
        let provider = SdkTracerProvider::builder()
            .with_simple_exporter(exporter.clone())
            .with_sampler(Sampler::AlwaysOn)
            .build();
        let layer = tracing_opentelemetry::layer()
            .with_tracer(provider.tracer("episode-query-budget"))
            .with_filter(filter_fn(|metadata| {
                metadata.is_span()
                    && metadata.name() == "request"
                    && metadata.target() == "med_tracker::request_trace"
            }));
        let dispatch = tracing::Dispatch::new(tracing_subscriber::registry().with(layer));
        Self {
            dispatch,
            exporter,
            provider,
        }
    }

    async fn read(&self, server: &TestServer, episode: &str, cookie: &str) -> String {
        episode_html(server, episode, cookie)
            .with_subscriber(self.dispatch.clone())
            .await
    }

    fn calls(&self, expected_requests: usize) -> Vec<u64> {
        self.provider.force_flush().unwrap();
        let spans = self.exporter.get_finished_spans().unwrap();
        assert_eq!(
            spans.len(),
            expected_requests,
            "expected one span for each measured GET"
        );
        spans
            .iter()
            .map(|request| {
                let counter = |name| {
                    request
                        .attributes
                        .iter()
                        .find(|attribute| attribute.key.as_str() == name)
                        .expect("request database counter missing")
                        .value
                        .as_str()
                        .parse::<u64>()
                        .expect("request database counter must be numeric")
                };
                assert_eq!(counter("medtracker.db.failed_query_count"), 0);
                let calls = counter("medtracker.db.query_count");
                assert!(
                    calls > 0,
                    "expected database calls for an authenticated GET"
                );
                calls
            })
            .collect()
    }
}

async fn episode_html(server: &TestServer, episode: &str, cookie: &str) -> String {
    let response = server.get(episode).add_header("cookie", cookie).await;
    assert_eq!(response.status_code(), StatusCode::OK);
    response.text()
}

fn assert_episode_administration(html: &str, slug: &str, expected: Option<&str>) {
    let document = scraper::Html::parse_document(html);
    let body = scraper::Selector::parse("body[data-navigation-ready=true]").unwrap();
    assert_eq!(
        document
            .select(&body)
            .next()
            .unwrap()
            .attr("data-navigation-household"),
        Some(slug),
    );
    for selector in [
        "[data-sidebar-navigation] a[data-section=administration]",
        "[data-mobile-drawer] a[data-section=administration]",
        "[data-account-menu] a[data-account-section=administration]",
        "[data-mobile-shortcuts] a",
    ] {
        let links = document
            .select(&scraper::Selector::parse(selector).unwrap())
            .map(|link| link.attr("href").expect("administration link destination"))
            .collect::<Vec<_>>();
        assert_eq!(links.as_slice(), expected.as_slice(), "{selector}");
    }
}

#[tokio::test]
async fn episode_get_projects_household_and_platform_administration_separately() {
    use med_tracker::models::entities::platform_admin;

    let app = Application::new().await;
    let fixture = &app.fixture;
    let admin = &fixture.admin;
    let slug = &fixture.household.slug;
    let household_admin = format!("/households/{slug}/admin");
    let token = app.token().await;
    let episode = journal_episode(&app, fixture.adult.id, &token).await;
    let mut account = fixture.account.clone().into_active_model();
    account.preferences = Set(json!({"mobile_shortcuts": ["administration"]}));
    account.update(admin).await.unwrap();
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_episode_server(&app).await;
    let get = || episode_html(&server, &episode, &cookie);

    assert_episode_administration(&get().await, slug, Some(&household_admin));

    let now = chrono::Utc::now().naive_utc();
    let grant = platform_admin::ActiveModel {
        account_id: Set(fixture.account.id),
        status: Set("active".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(admin)
    .await
    .unwrap();
    assert_episode_administration(&get().await, slug, Some(&household_admin));

    let mut membership = fixture.membership.clone().into_active_model();
    membership.role = Set("member".into());
    membership.permissions_version = Set(fixture.membership.permissions_version + 1);
    membership.update(admin).await.unwrap();
    assert_episode_administration(&get().await, slug, Some("/administration"));

    let mut revoked = grant.into_active_model();
    revoked.status = Set("disabled".into());
    revoked.update(admin).await.unwrap();
    assert_episode_administration(&get().await, slug, None);

    close_episode_server(boot, server, app).await;
}

fn assert_episode_shell_identity(html: &str, name: &str, image: Option<&str>) {
    let document = scraper::Html::parse_document(html);
    let names = scraper::Selector::parse("[data-account-name], [data-sidebar-name]").unwrap();
    let actual = document
        .select(&names)
        .map(|label| label.text().collect::<String>())
        .collect::<Vec<_>>();
    assert_eq!(actual, [name, name]);

    for slot in ["data-profile-avatar", "data-sidebar-avatar"] {
        let artwork =
            scraper::Selector::parse(&format!("[{slot}] [data-avatar-key=rocket]")).unwrap();
        let avatar = document.select(&artwork).next().expect(slot);
        let images = scraper::Selector::parse("img[data-avatar-image]").unwrap();
        let sources = avatar
            .select(&images)
            .map(|img| img.attr("src").expect("avatar image URL"))
            .collect::<Vec<_>>();
        assert_eq!(sources.as_slice(), image.as_slice(), "{slot}");
    }
}

#[tokio::test]
async fn episode_get_projects_the_signed_in_actor_avatar_and_live_consent() {
    use sha2::Digest as _;

    const AUTOMATIC: i32 = 0;
    const BUILT_IN: i32 = 1;
    const PHOTO: i32 = 2;
    const GRAVATAR: i32 = 3;

    let app = Application::new().await;
    let fixture = &app.fixture;
    let admin = &fixture.admin;
    let account_id = fixture.account.id;
    let account_name = "Synthetic signed-in carer";
    let mut account = fixture.account.clone().into_active_model();
    account.name = Set(Some(account_name.into()));
    account.preferences = Set(json!({"gravatar_enabled": true}));
    let account = account.update(admin).await.unwrap();
    let mut actor = fixture.adult.clone().into_active_model();
    actor.avatar_key = Set(7);
    actor.update(admin).await.unwrap();
    let mut subject = fixture.minor.clone().into_active_model();
    subject.avatar_key = Set(2);
    subject.update(admin).await.unwrap();

    let token = app.token().await;
    let episode = journal_episode(&app, fixture.minor.id, &token).await;
    let cookie = platform::fixture_session(&app, account_id).await;
    let (boot, server) = boot_episode_server(&app).await;
    let get = || episode_html(&server, &episode, &cookie);
    let set_source = |source| {
        let mut actor = fixture.adult.clone().into_active_model();
        actor.avatar_source = Set(source);
        actor.update(admin)
    };
    let gravatar_digest = hex::encode(sha2::Sha256::digest(account.email.as_bytes()));
    let gravatar = format!("https://www.gravatar.com/avatar/{gravatar_digest}?s=128&d=404&r=g");
    let initial = get().await;
    assert_episode_shell_identity(&initial, account_name, Some(&gravatar));
    let document = scraper::Html::parse_document(&initial);
    let main = scraper::Selector::parse("#main").unwrap();
    let main = document.select(&main).next().unwrap();
    assert!(main.text().any(|text| text == fixture.minor.name.as_str()));
    let clinical_avatar = scraper::Selector::parse("[data-avatar-key=flower]").unwrap();
    let clinical_avatar = main.select(&clinical_avatar).next().unwrap();
    let images = scraper::Selector::parse("img[data-avatar-image]").unwrap();
    assert!(clinical_avatar.select(&images).next().is_none());

    set_source(PHOTO).await.unwrap();
    assert_episode_shell_identity(&get().await, account_name, None);

    avatar::insert_avatar(
        admin,
        account_id,
        &format!("avatars/{}", uuid::Uuid::new_v4()),
    )
    .await;
    for (source, image) in [
        (PHOTO, Some("/profile/avatar")),
        (AUTOMATIC, Some("/profile/avatar")),
        (BUILT_IN, None),
        (GRAVATAR, Some(gravatar.as_str())),
    ] {
        set_source(source).await.unwrap();
        assert_episode_shell_identity(&get().await, account_name, image);
    }

    let mut account = account.into_active_model();
    account.name = Set(None);
    account.preferences = Set(json!({"gravatar_enabled": false}));
    account.update(admin).await.unwrap();
    let opted_out = get().await;
    assert_episode_shell_identity(&opted_out, &fixture.adult.name, None);
    assert!(
        !opted_out.contains(gravatar_digest.as_str()),
        "episode HTML exposed the signed-in actor's Gravatar digest after opt-out"
    );

    avatar::remove_avatar(admin, account_id).await;
    close_episode_server(boot, server, app).await;
}

fn episode_collection(app: &Application) -> String {
    format!(
        "{}/api/v1/households/{}/health_events",
        app.origin, app.fixture.household.id
    )
}

fn episode_entries(app: &Application, episode: &str) -> String {
    let event = episode.rsplit('/').next().unwrap();
    format!("{}/{event}/entries", episode_collection(app))
}

async fn linked_episode(app: &Application, token: &str) -> String {
    let person = app.fixture.adult.id;
    let created = app
        .client
        .post(episode_collection(app))
        .bearer_auth(token)
        .json(&json!({"health_event": {
            "person_id": person.to_string(),
            "event_kind": "suspected_side_effect",
            "title": "Synthetic episode budget",
            "started_on": "2026-06-17",
            "medication_ids": [app.fixture.medication.id.to_string()]
        }}))
        .send()
        .await
        .unwrap();
    let data = Application::assert_status(created, 201).await;
    let event = data["data"]["id"].as_i64().unwrap();
    format!(
        "/households/{}/people/{person}/health_events/{event}",
        app.fixture.household.slug
    )
}

struct EpisodeUpdate {
    anchor: String,
    body: String,
    etag: String,
}

async fn add_episode_update(
    app: &Application,
    entries: &str,
    token: &str,
    index: usize,
) -> EpisodeUpdate {
    let day = 17 + index;
    let body = format!("Synthetic episode budget update {day}");
    let update = app
        .client
        .post(entries)
        .bearer_auth(token)
        .json(&json!({"health_event_entry": {
            "entry_kind": "note",
            "occurred_on": format!("2026-06-{day}"),
            "body": body
        }}))
        .send()
        .await
        .unwrap();
    assert_eq!(update.status().as_u16(), 201);
    let etag = update.headers()["etag"].to_str().unwrap().to_owned();
    let id = update.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();
    EpisodeUpdate {
        anchor: format!("entry-{id}"),
        body,
        etag,
    }
}

fn assert_episode_updates(html: &str, expected: &[EpisodeUpdate]) {
    let update_rows =
        scraper::Selector::parse("#episode-timeline [data-health-update][id^='entry-']").unwrap();
    let delete_etag = scraper::Selector::parse("form[action$='/delete'] input[name=etag]").unwrap();
    let edit_control = scraper::Selector::parse("a[href*='/edit?']").unwrap();
    let document = scraper::Html::parse_document(html);
    let rows = document.select(&update_rows).collect::<Vec<_>>();
    assert_eq!(rows.len(), expected.len());
    for (row, update) in rows.into_iter().zip(expected.iter().rev()) {
        assert_eq!(row.value().attr("id"), Some(update.anchor.as_str()));
        assert_eq!(
            row.text()
                .filter(|text| *text == update.body.as_str())
                .count(),
            1
        );
        assert!(row.select(&edit_control).next().is_some());
        let revision = row.select(&delete_etag).next().expect("update delete ETag");
        assert_eq!(revision.value().attr("value"), Some(update.etag.as_str()));
    }
}

#[tokio::test]
async fn episode_page_database_keeps_the_authenticated_detail_under_budget() {
    let app = Application::new().await;
    let token = app.token().await;
    let episode = journal_episode(&app, app.fixture.adult.id, &token).await;
    let entries = episode_entries(&app, &episode);
    let mut updates = Vec::new();
    for index in 0..10 {
        updates.push(add_episode_update(&app, &entries, &token, index).await);
    }

    let (boot, server) = boot_episode_server(&app).await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    episode_html(&server, &episode, &cookie).await;
    let budget = EpisodeQueryBudget::new();
    let html = budget.read(&server, &episode, &cookie).await;
    assert_episode_updates(&html, &updates);
    let calls = budget.calls(1)[0];

    close_episode_server(boot, server, app).await;
    assert!(
        calls <= 25,
        "journal episode used {calls} database calls (ceiling 25)"
    );
}

#[tokio::test]
async fn linked_episode_page_database_calls_stay_flat_as_updates_grow() {
    let app = Application::new().await;
    let token = app.token().await;
    let episode = linked_episode(&app, &token).await;
    let entries = episode_entries(&app, &episode);
    let (boot, server) = boot_episode_server(&app).await;
    let cookie = platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email).await;
    episode_html(&server, &episode, &cookie).await;

    let budget = EpisodeQueryBudget::new();
    let mut updates = Vec::new();
    for update_count in [0, 1, 5, 10] {
        for index in updates.len()..update_count {
            updates.push(add_episode_update(&app, &entries, &token, index).await);
        }

        let html = budget.read(&server, &episode, &cookie).await;
        assert!(
            html.as_str()
                .contains(app.fixture.medication.name.as_deref().unwrap())
        );
        assert_episode_updates(&html, &updates);
    }
    let calls = budget.calls(4);

    close_episode_server(boot, server, app).await;
    let [zero, one, five, ten] = calls.as_slice() else {
        panic!("expected database counts for 0/1/5/10 updates");
    };
    assert!(
        zero == one && one == five && five == ten,
        "episode database calls grew with update count (0/1/5/10): {calls:?}"
    );
    assert!(
        *ten <= 28,
        "episode exceeded the 28-call ceiling (0/1/5/10): {calls:?}"
    );
}
