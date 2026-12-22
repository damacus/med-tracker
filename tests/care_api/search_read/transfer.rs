use super::*;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};
use tracing::{
    Event, Subscriber,
    field::{Field, Visit},
    instrument::WithSubscriber,
};
use tracing_subscriber::{Layer, layer::Context, prelude::*};

#[derive(Clone, Default)]
struct SearchMetrics {
    rows: Arc<AtomicU64>,
    database_seconds: Arc<Mutex<f64>>,
}

impl Visit for SearchMetrics {
    fn record_f64(&mut self, field: &Field, value: f64) {
        if field.name() == "elapsed_secs" {
            *self.database_seconds.lock().unwrap() += value;
        }
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        if field.name() == "rows_returned" {
            self.rows.fetch_add(value, Ordering::Relaxed);
        }
    }

    fn record_debug(&mut self, _: &Field, _: &dyn std::fmt::Debug) {}
}

impl<S: Subscriber> Layer<S> for SearchMetrics {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        if event.metadata().target() == "sqlx::query" {
            event.record(&mut self.clone());
        }
    }
}

#[tokio::test]
async fn search_transfer_stops_growing_after_twelve_matching_assignments() {
    let mut app = Application::new().await;
    app.context.config.database.enable_logging = true;
    let fixture = &app.fixture;
    let [html, json, _] = routes(fixture);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let mut totals = Vec::new();
    for range in [0..12, 12..100] {
        for index in range {
            let item = fixture
                .medication(&format!("Bergamot {index:03}"), Decimal::TEN)
                .await;
            fixture.personal_assignment(item.id, index + 1).await;
        }
        for route in [&html, &json] {
            let path = format!("{route}?q=bergamot");
            page_html(&server, &path, &cookie).await;
            let metrics = SearchMetrics::default();
            let subscriber = tracing_subscriber::registry().with(metrics.clone());
            let start = std::time::Instant::now();
            page_html(&server, &path, &cookie)
                .with_subscriber(subscriber)
                .await;
            let elapsed = start.elapsed();
            let rows = metrics.rows.load(Ordering::Relaxed);
            let database_ms = *metrics.database_seconds.lock().unwrap() * 1000.0;
            println!("Search rows={rows} sqlx_ms={database_ms:.3} request={elapsed:?}");
            totals.push(rows);
        }
    }
    close_page_server(boot, server, app).await;
    println!("Search rows returned for HTML/JSON at 12 and 100 {totals:?}");
    assert!(totals.iter().all(|total| *total >= 24));
    assert_eq!(totals[..2], totals[2..]);
}
