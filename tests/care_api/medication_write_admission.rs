use super::*;
use crate::signed_in_page::{
    PageQueryBudget, boot_page_server, change_after_matching_query, change_after_query,
    close_page_server, fixture_browser_session,
};
use axum::http::{StatusCode, header};
use loco_rs::TestServer;
use std::sync::atomic::Ordering;

async fn medication_events(f: &Fixture) -> (u64, u64) {
    use med_tracker::models::_entities::api_change_events;
    let audits = versions::Entity::find()
        .filter(versions::Column::HouseholdId.eq(f.household.id))
        .filter(versions::Column::ItemType.eq("Medication"))
        .filter(versions::Column::ItemId.eq(f.medication.id))
        .count(&f.admin)
        .await
        .unwrap();
    let changes = api_change_events::Entity::find()
        .filter(api_change_events::Column::HouseholdId.eq(f.household.id))
        .filter(api_change_events::Column::RecordType.eq("Medication"))
        .filter(api_change_events::Column::RecordId.eq(f.medication.id))
        .count(&f.admin)
        .await
        .unwrap();
    (audits, changes)
}

struct Adjustment {
    path: String,
    cookie: String,
    csrf: String,
    etag: String,
    origin: String,
}

impl Adjustment {
    async fn open(app: &Application, server: &TestServer, cookie: &str) -> Self {
        let f = &app.fixture;
        let path = format!(
            "/households/{}/medications/{}/stock/adjust",
            f.household.slug, f.medication.id
        );
        let origin = app.context.config.server.full_url();
        let public = url::Url::parse(&origin).unwrap();
        let host = &public[url::Position::BeforeHost..url::Position::AfterPort];
        let page = server
            .get(&path)
            .add_header(header::HOST, host)
            .add_header(header::COOKIE, cookie)
            .await;
        assert_eq!(page.status_code(), StatusCode::OK);
        let cookie = format!(
            "{cookie}; medtracker_csrf={}",
            page.cookie("medtracker_csrf").value()
        );
        let html = scraper::Html::parse_document(&page.text());
        let field = |name: &str| {
            html.select(&scraper::Selector::parse(&format!("main input[name={name}]")).unwrap())
                .next()
                .unwrap()
                .attr("value")
                .unwrap()
                .to_owned()
        };
        let csrf = field("authenticity_token");
        let etag = field("etag");
        assert!(!csrf.is_empty() && !etag.is_empty());
        Self {
            path,
            cookie,
            csrf,
            etag,
            origin,
        }
    }

    async fn submit(&self, server: &TestServer, path: &str, csrf: &str) -> (StatusCode, bool) {
        let public = url::Url::parse(&self.origin).unwrap();
        let host = &public[url::Position::BeforeHost..url::Position::AfterPort];
        let response = server
            .post(path)
            .add_header("sec-fetch-site", "same-origin")
            .add_header(header::HOST, host)
            .add_header(header::ORIGIN, self.origin.trim_end_matches('/'))
            .add_header(header::COOKIE, self.cookie.as_str())
            .form(&[
                ("authenticity_token", csrf),
                ("etag", &self.etag),
                ("new_quantity", "8"),
                ("reason", ""),
                ("presentation", "stock"),
            ])
            .await;
        if response.status_code() == StatusCode::FORBIDDEN {
            assert!(!response.text().contains("Synthetic tablets"));
        }
        let login = response.status_code() == StatusCode::SEE_OTHER
            && response.header(header::LOCATION) == "/login";
        (response.status_code(), login)
    }
}

#[tokio::test]
async fn medication_write_admission_rejects_foreign_household_and_invalid_csrf() {
    let app = Application::new().await;
    let f = &app.fixture;
    let other = f.foreign_household().await;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let budget = PageQueryBudget::new();
    let form = budget
        .measure(Adjustment::open(&app, &server, &cookie))
        .await;
    let before = (f.effect().await, medication_events(f).await);
    let id = f.medication.id;
    for suffix in [
        format!("dashboard/doses/{id}"),
        format!("medications/{id}/doses"),
        format!("medications/{id}/stock/adjust"),
    ] {
        let ours = format!("/households/{}/{suffix}", f.household.slug);
        let foreign = format!("/households/{}/{suffix}", other.household.slug);
        assert_eq!(
            form.submit(&server, &ours, "invalid").await,
            (StatusCode::FORBIDDEN, false)
        );
        let denied = budget
            .measure(form.submit(&server, &foreign, &form.csrf))
            .await;
        assert_eq!(denied, (StatusCode::FORBIDDEN, false));
    }
    assert_eq!((f.effect().await, medication_events(f).await), before);
    let accepted = budget
        .measure(form.submit(&server, &form.path, &form.csrf))
        .await;
    assert_eq!(accepted, (StatusCode::SEE_OTHER, false));
    assert_eq!(f.effect().await.1, "8.00");
    let counts = budget.calls(5);
    println!("form, three rejected writes, accepted stock {counts:?}");
    other.close().await;
    close_page_server(boot, server, app).await;
    for (count, ceiling) in counts[1..].iter().zip([13, 29, 29, 108]) {
        assert!(*count <= ceiling, "{counts:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn medication_write_admission_rechecks_session_after_household_lookup() {
    let app = Application::new().await;
    let f = &app.fixture;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let session = fixture_browser_session(&app).await;
    let admin = f.admin.clone();
    let (server, armed) = change_after_query(
        &app,
        "set_config('med_tracker.current_membership_id', $2",
        async move || {
            let mut row = session.clone().into_active_model();
            row.active = Set(false);
            row.update(&admin).await.unwrap();
        },
    )
    .await;
    let form = Adjustment::open(&app, &server, &cookie).await;
    let before = (f.effect().await, medication_events(f).await);
    armed.store(true, Ordering::SeqCst);
    let path = format!(
        "/households/{}/dashboard/doses/{}",
        f.household.slug, f.medication.id
    );
    let denied = form.submit(&server, &path, &form.csrf).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied, (StatusCode::SEE_OTHER, true));
    assert_eq!((f.effect().await, medication_events(f).await), before);
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn medication_write_admission_rechecks_permissions_after_lock() {
    let app = Application::new().await;
    let f = &app.fixture;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let member = f.membership.clone();
    let admin = f.admin.clone();
    let (server, armed) = change_after_matching_query(
        &app,
        |sql| sql.contains("FROM \"households\"") && sql.contains("FOR UPDATE"),
        async move || {
            let mut row = member.clone().into_active_model();
            row.status = Set("revoked".into());
            row.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
            row.permissions_version = Set(member.permissions_version + 1);
            row.update(&admin).await.unwrap();
        },
    )
    .await;
    let form = Adjustment::open(&app, &server, &cookie).await;
    let before = (f.effect().await, medication_events(f).await);
    armed.store(true, Ordering::SeqCst);
    let denied = form.submit(&server, &form.path, &form.csrf).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied, (StatusCode::FORBIDDEN, false));
    assert_eq!((f.effect().await, medication_events(f).await), before);
    drop(server);
    app.close().await;
}
