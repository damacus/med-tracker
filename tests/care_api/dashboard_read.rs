use super::*;
use crate::signed_in_page::{
    ActorChange, PageQueryBudget, SessionWait, assert_actor_change_denied,
    assert_session_change_denied, boot_page_server, change_after_query, close_page_server,
    page_html,
};
use axum::http::{Method, StatusCode, header};
use med_tracker::models::_entities::person_medications;
use std::sync::atomic::Ordering;

fn dashboard_path(app: &Application) -> String {
    format!("/households/{}/dashboard", app.fixture.household.slug)
}

#[tokio::test]
async fn dashboard_page_database_keeps_populated_and_empty_signed_in_reads_under_budget() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let path = dashboard_path(&app);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let mut calls = Vec::new();
    for populated in [true, false] {
        if !populated {
            let deleted = person_medications::Entity::delete_by_id(fixture.assignment.id)
                .exec(&fixture.admin)
                .await
                .unwrap();
            assert_eq!(deleted.rows_affected, 1);
        }
        page_html(&server, &path, &cookie).await;
        let budget = PageQueryBudget::new();
        let html = budget.read(&server, &path, &cookie).await;
        calls.push(budget.calls(1)[0]);
        let document = scraper::Html::parse_document(&html);
        let navigation = scraper::Selector::parse("body[data-navigation-ready=true]").unwrap();
        assert_eq!(
            document
                .select(&navigation)
                .next()
                .unwrap()
                .attr("data-navigation-household"),
            Some(fixture.household.slug.as_str())
        );
        let selected = scraper::Selector::parse("#dashboard [data-dashboard-selector]").unwrap();
        assert_eq!(
            document
                .select(&selected)
                .next()
                .unwrap()
                .attr("data-selected-person"),
            Some(fixture.adult.id.to_string().as_str())
        );
        let actions = scraper::Selector::parse("#dashboard [data-dashboard-action]").unwrap();
        if populated {
            assert!(html.contains(fixture.medication.name.as_deref().unwrap()));
            let url = document
                .select(&actions)
                .next()
                .unwrap()
                .attr("data-dose-form-url")
                .unwrap();
            assert!(url.starts_with(&format!("{path}/dose-form?")));
            assert!(url.contains(&format!("record_source_id={}&", fixture.assignment.id)));
            assert!(url.contains(&format!("record_person_id={}&", fixture.adult.id)));
        } else {
            assert!(document.select(&actions).next().is_none());
            assert!(html.contains("No medications scheduled for today."));
            assert!(html.contains("No as-needed medicines available."));
        }
    }
    close_page_server(boot, server, app).await;
    assert!(
        calls.iter().all(|calls| *calls <= 25),
        "dashboard exceeded the 25-call ceiling (populated/empty): {calls:?}"
    );
}

#[tokio::test]
async fn dashboard_get_rechecks_session_revocation_after_actor_lookup() {
    assert_dashboard_change_denied(ActorChange::RevokeSession).await;
}

#[tokio::test]
async fn dashboard_get_rechecks_permission_version_after_actor_lookup() {
    assert_dashboard_change_denied(ActorChange::ChangePermissions).await;
}

async fn assert_dashboard_change_denied(change: ActorChange) {
    let app = Application::new_single_connection(None).await;
    let path = dashboard_path(&app);
    assert_actor_change_denied(app, &path, "Synthetic tablets", change).await;
}

#[tokio::test]
async fn dashboard_get_rechecks_lockout_after_waiting_for_session() {
    let app = Application::new().await;
    let path = dashboard_path(&app);
    assert_session_change_denied(app, &path, "Synthetic tablets", SessionWait::Lockout).await;
}

#[tokio::test]
async fn dashboard_get_rechecks_expiry_after_waiting_for_session() {
    let app = Application::new().await;
    let path = dashboard_path(&app);
    assert_session_change_denied(app, &path, "Synthetic tablets", SessionWait::Expiry).await;
}

#[tokio::test]
async fn dashboard_get_rechecks_deactivation_after_waiting_for_session() {
    let app = Application::new().await;
    let path = dashboard_path(&app);
    assert_session_change_denied(app, &path, "Synthetic tablets", SessionWait::Deactivation).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dashboard_get_denies_revoked_viewer_after_loading_assignments() {
    let app = Application::new().await;
    let path = dashboard_path(&app);
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let admin = app.fixture.admin.clone();
    let viewer = app.fixture.membership.clone();
    let (server, armed) =
        change_after_query(&app, "FROM \"person_medications\"", async move || {
            let mut revoked = viewer.clone().into_active_model();
            revoked.status = Set("revoked".into());
            revoked.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
            revoked.update(&admin).await.unwrap();
        })
        .await;
    let initial = page_html(&server, &path, &cookie).await;
    assert!(initial.contains("Synthetic tablets"));
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(&path).add_header("cookie", cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().as_str().contains("Synthetic tablets"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dashboard_get_denies_suspended_participant_after_loading_assignments() {
    assert_participant_suspension(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dashboard_get_with_dose_header_still_checks_participant_suspension() {
    assert_participant_suspension(true).await;
}

async fn assert_participant_suspension(dose_header: bool) {
    let app = Application::new().await;
    let path = format!(
        "{}?dashboard_person_id={}",
        dashboard_path(&app),
        app.fixture.minor.id
    );
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let admin = app.fixture.admin.clone();
    let subject = app.fixture.minor_membership.clone();
    let mut assignment = app.fixture.assignment.clone().into_active_model();
    assignment.person_id = Set(subject.person_id);
    assignment.update(&admin).await.unwrap();
    let (server, armed) =
        change_after_query(&app, "FROM \"person_medications\"", async move || {
            let mut suspended = subject.clone().into_active_model();
            suspended.status = Set("suspended".into());
            suspended.update(&admin).await.unwrap();
        })
        .await;
    let initial = page_html(&server, &path, &cookie).await;
    assert!(initial.contains(&app.fixture.minor.name));
    assert!(initial.contains("Synthetic tablets"));
    armed.store(true, Ordering::SeqCst);
    let request = server.get(&path).add_header("cookie", cookie);
    let denied = if dose_header {
        request.add_header("x-medtracker-dashboard-dose", "1")
    } else {
        request
    }
    .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        denied.status_code(),
        StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
    ));
    assert!(!denied.text().as_str().contains(&app.fixture.minor.name));
    assert!(!denied.text().as_str().contains("Synthetic tablets"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dashboard_get_rechecks_another_participants_gravatar_consent_before_disclosure() {
    use sha2::{Digest, Sha256};

    let app = Application::new().await;
    let path = dashboard_path(&app);
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let subject = app.fixture.foreign_household().await;
    let admin = app.fixture.admin.clone();
    let now = chrono::Utc::now().naive_utc();
    household_memberships::ActiveModel {
        household_id: Set(app.fixture.household.id),
        person_id: Set(subject.account.person_id),
        role: Set("member".into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&admin)
    .await
    .unwrap();
    let digest = hex::encode(Sha256::digest(subject.account.email.as_bytes()));
    let mut depicted = subject.account.clone().into_active_model();
    depicted.preferences = Set(json!({"gravatar_enabled": true}));
    let opted_in = depicted.update(&admin).await.unwrap();
    let (server, armed) =
        change_after_query(&app, "FROM \"person_medications\"", async move || {
            let mut account = opted_in.clone().into_active_model();
            account.preferences = Set(json!({"gravatar_enabled": false}));
            account.update(&admin).await.unwrap();
        })
        .await;
    let initial = page_html(&server, &path, &cookie).await;
    assert!(initial.as_str().contains(&digest));
    armed.store(true, Ordering::SeqCst);
    let changed = page_html(&server, &path, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(changed.contains("Synthetic tablets"));
    assert!(changed.contains(&format!("data-person-id=\"{}\"", subject.account.person_id)));
    assert!(!changed.as_str().contains(&digest));
    drop(server);
    subject.close().await;
    app.close().await;
}

#[tokio::test]
async fn dashboard_head_and_fragment_keep_their_response_and_access_contracts() {
    let app = Application::new().await;
    let path = dashboard_path(&app);
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let head = server
        .method(Method::HEAD, &path)
        .add_header("cookie", cookie.as_str())
        .await;
    assert_eq!(head.status_code(), StatusCode::OK);
    assert!(head.as_bytes().is_empty());
    assert_eq!(head.header(header::CACHE_CONTROL), "no-store");
    let anonymous = server.method(Method::HEAD, &path).await;
    assert_eq!(anonymous.status_code(), StatusCode::SEE_OTHER);
    assert_eq!(anonymous.header(header::LOCATION), "/login");
    assert!(anonymous.as_bytes().is_empty());

    let fragment = || {
        server
            .get(&path)
            .add_header("cookie", cookie.as_str())
            .add_header("x-medtracker-dashboard-fragment", "1")
    };
    let allowed = fragment().await;
    assert_eq!(allowed.status_code(), StatusCode::OK);
    assert_eq!(allowed.header(header::CACHE_CONTROL), "no-store");
    let html = allowed.text();
    assert!(html.contains("data-dashboard-viewer"));
    assert!(html.contains("Synthetic tablets"));
    assert!(!html.contains("data-navigation-ready"));
    for (locale, title) in [
        ("en", "Today"),
        ("cy", "Heddiw"),
        ("ga", "Inniu"),
        ("pt", "Hoje"),
        ("es", "Hoy"),
    ] {
        let response = fragment().add_header(header::ACCEPT_LANGUAGE, locale).await;
        assert_eq!(response.status_code(), StatusCode::OK);
        let panel = response.text();
        assert!(panel.contains(&format!(">{title}</h1>")), "{locale}");
        assert!(panel.contains("Synthetic tablets"));
    }
    app.fixture.revoke().await;
    let denied = fragment().await;
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().as_str().contains("Synthetic tablets"));
    close_page_server(boot, server, app).await;
}
