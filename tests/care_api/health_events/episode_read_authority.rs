use super::*;
use med_tracker::models::{
    _entities::account_lockouts,
    access::{self, HouseholdScope, PersonAccess, TenantTransaction},
    errors::OperationError,
};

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

    let span = tracing::Span::none();
    let calls = med_tracker::telemetry::db::scope(&span, async {
        access::recheck(&read).await.unwrap();
        med_tracker::telemetry::db::snapshot().unwrap().0
    })
    .await;
    assert_eq!(calls, 1);
    access::require_person_access(&read, app.fixture.minor.id, PersonAccess::View)
        .await
        .unwrap();
    access::require_person_access(&read, app.fixture.minor.id, PersonAccess::Record)
        .await
        .unwrap();
    assert_eq!(
        access::require_person_access(&read, app.fixture.minor.id, PersonAccess::Manage).await,
        Err(OperationError::Forbidden)
    );
    access::require_person_access(&read, app.fixture.adult.id, PersonAccess::Manage)
        .await
        .unwrap();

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
    access::recheck(&read).await.unwrap();
    let mut locked = expired.into_active_model();
    locked.deadline = Set(now + chrono::Duration::hours(1));
    locked.update(&app.fixture.admin).await.unwrap();
    assert_rechecks(&standard, &read, OperationError::Unauthenticated).await;
    assert_fresh_denial(&app, &missing, OperationError::Unauthenticated).await;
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
    assert_rechecks(&standard, &read, OperationError::Unauthenticated).await;
    restored.active = Set(true);
    restored.status = Set(1);
    let mut activated = restored
        .update(&app.fixture.admin)
        .await
        .unwrap()
        .into_active_model();
    assert_rechecks(&standard, &read, OperationError::Unauthenticated).await;
    activated.status = Set(2);
    activated.update(&app.fixture.admin).await.unwrap();
    access::recheck(&read).await.unwrap();

    let mut archived = app.fixture.household.clone().into_active_model();
    archived.lifecycle_state = Set("archived".into());
    let mut restored = archived
        .update(&app.fixture.admin)
        .await
        .unwrap()
        .into_active_model();
    assert_rechecks(&standard, &read, OperationError::Forbidden).await;
    assert_fresh_denial(&app, &scope, OperationError::Forbidden).await;
    restored.lifecycle_state = Set("active".into());
    restored.update(&app.fixture.admin).await.unwrap();

    let mut demoted = app.fixture.membership.clone().into_active_model();
    demoted.role = Set("member".into());
    let mut changed = demoted
        .update(&app.fixture.admin)
        .await
        .unwrap()
        .into_active_model();
    assert_rechecks(&standard, &read, OperationError::Forbidden).await;
    changed.role = Set(app.fixture.membership.role.clone());
    changed.permissions_version = Set(app.fixture.membership.permissions_version + 1);
    let mut revoked = changed
        .update(&app.fixture.admin)
        .await
        .unwrap()
        .into_active_model();
    assert_rechecks(&standard, &read, OperationError::Forbidden).await;
    revoked.permissions_version = Set(app.fixture.membership.permissions_version);
    revoked.status = Set("revoked".into());
    let mut status_revoked = revoked
        .update(&app.fixture.admin)
        .await
        .unwrap()
        .into_active_model();
    assert_rechecks(&standard, &read, OperationError::Forbidden).await;
    assert_fresh_denial(&app, &scope, OperationError::Forbidden).await;

    status_revoked.status = Set("active".into());
    status_revoked.revoked_at = Set(Some(now));
    status_revoked.update(&app.fixture.admin).await.unwrap();
    assert_rechecks(&standard, &read, OperationError::Forbidden).await;
    assert_fresh_denial(&app, &scope, OperationError::Forbidden).await;

    read.rollback().await.unwrap();
    standard.rollback().await.unwrap();
    app.close().await;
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
    assert!(allowed.text().await.unwrap().contains(expected));

    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let denied = app
        .client
        .get(format!("{}{}", app.origin, episode))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status().as_u16(), 403);
    assert!(!denied.text().await.unwrap().contains(expected));

    foreign.close().await;
    app.close().await;
}

#[tokio::test]
async fn episode_page_database_keeps_the_authenticated_detail_under_budget() {
    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_sdk::trace::{InMemorySpanExporter, Sampler, SdkTracerProvider};
    use tracing::instrument::WithSubscriber;
    use tracing_subscriber::{filter::filter_fn, prelude::*};

    let app = Application::new().await;
    let token = app.token().await;
    let episode = journal_episode(&app, app.fixture.adult.id, &token).await;
    let event = episode.rsplit('/').next().unwrap();
    let entries = format!(
        "{}/api/v1/households/{}/health_events/{event}/entries",
        app.origin, app.fixture.household.id
    );
    for day in 17..27 {
        let update = app
            .client
            .post(&entries)
            .bearer_auth(&token)
            .json(&json!({"health_event_entry": {
                "entry_kind": "note",
                "occurred_on": format!("2026-06-{day}"),
                "body": format!("Synthetic episode budget update {day}")
            }}))
            .send()
            .await
            .unwrap();
        assert_eq!(update.status().as_u16(), 201);
    }

    let boot = med_tracker::app::App::boot(
        StartMode::ServerOnly,
        &Environment::Test,
        app.context.config.clone(),
    )
    .await
    .unwrap();
    let server = loco_rs::TestServer::builder()
        .mock_transport()
        .build(
            boot.router
                .unwrap()
                .layer(axum::Extension(axum::extract::ConnectInfo(
                    std::net::SocketAddr::from(([127, 0, 0, 1], 1234)),
                ))),
        )
        .unwrap();
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let warm = server
        .get(&episode)
        .add_header("cookie", cookie.as_str())
        .await;
    assert_eq!(warm.status_code().as_u16(), 200);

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
    let response = async { server.get(&episode).add_header("cookie", cookie).await }
        .with_subscriber(tracing_subscriber::registry().with(layer))
        .await;
    assert_eq!(response.status_code().as_u16(), 200);
    assert!(
        response
            .text()
            .contains("Synthetic episode budget update 26")
    );

    provider.force_flush().unwrap();
    let spans = exporter.get_finished_spans().unwrap();
    let [request] = spans.as_slice() else {
        panic!("expected one episode request span");
    };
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
    let calls = counter("medtracker.db.query_count");
    assert!(
        (1..=118).contains(&calls),
        "episode request used {calls} database calls"
    );
    assert_eq!(counter("medtracker.db.failed_query_count"), 0);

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
