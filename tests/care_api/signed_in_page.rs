use super::*;
use axum::http::{StatusCode, header};
use loco_rs::{TestServer, boot::BootResult};
use med_tracker::models::{_entities::account_lockouts, entities::identity_session};
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_sdk::trace::{InMemorySpanExporter, Sampler, SdkTracerProvider};
use sea_orm::sea_query::{Expr, Func, LockType, Query, SelectStatement};
use sea_orm::{DatabaseConnection, DatabaseTransaction, QuerySelect, TransactionTrait};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tracing::instrument::WithSubscriber;
use tracing_subscriber::{filter::filter_fn, prelude::*};

pub(crate) async fn boot_page_server(app: &Application) -> (BootResult, TestServer) {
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

pub(crate) async fn close_page_server(boot: BootResult, server: TestServer, app: Application) {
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

pub(crate) enum SessionWait {
    Lockout,
    Expiry,
    Deactivation,
}

pub(crate) async fn fixture_browser_session(app: &Application) -> identity_session::Model {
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

pub(crate) async fn wait_for_share(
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
        "page read must wait for FOR SHARE on the held row",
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

pub(crate) async fn assert_session_change_denied(
    app: Application,
    path: &str,
    expected: &str,
    change: SessionWait,
) {
    use sea_orm::sea_query::ExprTrait;

    let account = app.fixture.account.id;
    let (boot, server) = boot_page_server(&app).await;
    let cookie = crate::session_fixture::browser_cookie(&boot.app_context, account, true).await;
    let initial = page_html(&server, path, &cookie).await;
    assert!(initial.as_str().contains(expected));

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
    let request = server.get(path).add_header("cookie", cookie);
    let (denied, ()) = tokio::join!(request, invalidate);
    assert_eq!(denied.status_code(), StatusCode::SEE_OTHER);
    assert_eq!(denied.header(header::LOCATION), "/login");
    assert!(!denied.text().as_str().contains(expected));

    close_page_server(boot, server, app).await;
}

pub(crate) enum ActorChange {
    RevokeSession,
    ChangePermissions,
}

pub(crate) async fn assert_actor_change_denied(
    app: Application,
    path: &str,
    expected: &str,
    change: ActorChange,
) {
    assert_eq!(
        app.context.config.database.max_connections, 1,
        "the actor change must gate tenant validation on a single connection"
    );
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let initial = page_html(&server, path, &cookie).await;
    assert!(initial.as_str().contains(expected));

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

    let request = server.get(path).add_header("cookie", cookie);
    let (denied, ()) = tokio::join!(request, invalidate);
    match change {
        ActorChange::RevokeSession => {
            assert_eq!(denied.status_code(), StatusCode::SEE_OTHER);
            assert_eq!(denied.header(header::LOCATION), "/login");
        }
        ActorChange::ChangePermissions => assert_eq!(denied.status_code(), StatusCode::FORBIDDEN),
    }
    assert!(!denied.text().as_str().contains(expected));

    close_page_server(boot, server, app).await;
}

pub(crate) struct PageQueryBudget {
    dispatch: tracing::Dispatch,
    exporter: InMemorySpanExporter,
    provider: SdkTracerProvider,
}

impl PageQueryBudget {
    pub(crate) fn new() -> Self {
        let exporter = InMemorySpanExporter::default();
        let provider = SdkTracerProvider::builder()
            .with_simple_exporter(exporter.clone())
            .with_sampler(Sampler::AlwaysOn)
            .build();
        let layer = tracing_opentelemetry::layer()
            .with_tracer(provider.tracer("signed-in-page-query-budget"))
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

    pub(crate) async fn measure<T>(&self, request: impl Future<Output = T>) -> T {
        request.with_subscriber(self.dispatch.clone()).await
    }

    pub(crate) async fn read(&self, server: &TestServer, path: &str, cookie: &str) -> String {
        self.measure(page_html(server, path, cookie)).await
    }

    pub(crate) fn calls(&self, expected_requests: usize) -> Vec<u64> {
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

pub(crate) async fn page_html(server: &TestServer, path: &str, cookie: &str) -> String {
    let response = server.get(path).add_header("cookie", cookie).await;
    assert_eq!(response.status_code(), StatusCode::OK);
    response.text()
}

pub(crate) async fn change_after_query(
    app: &Application,
    query: &'static str,
    change: impl AsyncFn() + Send + Sync + 'static,
) -> (TestServer, Arc<AtomicBool>) {
    change_after_matching_query(app, move |sql| sql.contains(query), change).await
}

pub(crate) async fn change_after_matching_query(
    app: &Application,
    matches: impl Fn(&str) -> bool + Send + Sync + 'static,
    change: impl AsyncFn() + Send + Sync + 'static,
) -> (TestServer, Arc<AtomicBool>) {
    let armed = Arc::new(AtomicBool::new(false));
    let pending = Arc::clone(&armed);
    let mut context = app.context.clone();
    context.db.set_metric_callback(move |info| {
        if !matches(&info.statement.sql) || !pending.swap(false, Ordering::SeqCst) {
            return;
        }
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                tokio::time::timeout(Duration::from_secs(3), change())
                    .await
                    .expect(
                        "the concurrent change must complete before the final disclosure check",
                    );
            })
        });
    });
    let boot = loco_rs::boot::run_app::<med_tracker::app::App>(&StartMode::ServerOnly, context)
        .await
        .unwrap();
    let router = boot
        .router
        .unwrap()
        .layer(axum::Extension(axum::extract::ConnectInfo(
            std::net::SocketAddr::from(([127, 0, 0, 1], 1234)),
        )));
    let server = TestServer::builder()
        .mock_transport()
        .build(router)
        .unwrap();
    (server, armed)
}
