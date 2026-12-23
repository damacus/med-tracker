use super::*;
use crate::signed_in_page::{
    PageQueryBudget, boot_page_server, change_after_query, close_page_server, page_html,
};
use axum::http::{StatusCode, header};
use loco_rs::TestServer;
use scraper::{Html, Selector};
use std::sync::atomic::Ordering;

const FRAGMENT: &str = "x-medtracker-dashboard-fragment";

async fn measured(
    budget: &PageQueryBudget,
    server: &TestServer,
    path: &str,
    cookie: &str,
    panel: bool,
) -> String {
    let mut request = server.get(path).add_header(header::COOKIE, cookie);
    if panel {
        request = request.add_header(FRAGMENT, "1");
    }
    let response = budget.measure(async { request.await }).await;
    assert_eq!(response.status_code(), StatusCode::OK);
    assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
    response.text()
}

fn dose_link(body: &str) -> String {
    Html::parse_fragment(body)
        .select(&Selector::parse("[data-dashboard-action][data-dose-form-url]").unwrap())
        .next()
        .unwrap()
        .attr("data-dose-form-url")
        .unwrap()
        .to_owned()
}

fn person_form(body: &str, action: &str, editing: bool) {
    let html = Html::parse_document(body);
    let exists = |selector: &str| {
        html.select(&Selector::parse(selector).unwrap())
            .next()
            .is_some()
    };
    assert!(exists(&format!(
        "form#person-form[method=post][action='{action}']"
    )));
    assert!(exists(
        "#person-form input[name=authenticity_token][value]:not([value=''])"
    ));
    assert_eq!(
        exists("#initial_guardian_declaration[required]:not([checked])"),
        !editing
    );
    assert_eq!(exists("#has_capacity[disabled]"), !editing);
    assert_eq!(exists("#has_capacity[checked]"), editing);
    assert_eq!(exists("#person_type option[value=adult]"), editing);
}

async fn people_state(f: &Fixture) -> (u64, u64, med_tracker::models::_entities::people::Model) {
    let rows = household_memberships::Entity::find()
        .filter(household_memberships::Column::HouseholdId.eq(f.household.id))
        .count(&f.admin)
        .await
        .unwrap();
    let audits = security_audit_events::Entity::find()
        .filter(security_audit_events::Column::HouseholdId.eq(f.household.id))
        .count(&f.admin)
        .await
        .unwrap();
    let person = med_tracker::models::_entities::people::Entity::find_by_id(f.adult.id)
        .one(&f.admin)
        .await
        .unwrap()
        .unwrap();
    (rows, audits, person)
}

#[tokio::test]
async fn people_forms_separate_creation_management_and_guardian_authority() {
    let app = Application::new().await;
    let f = &app.fixture;
    let other = f.foreign_household().await;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let base = format!("/households/{}/people", f.household.slug);
    let new = format!("{base}/new");
    let person = format!("{base}/{}", f.adult.id);
    let edit = format!("{person}/edit");
    let before = people_state(f).await;
    let budget = PageQueryBudget::new();
    let create = measured(&budget, &server, &new, &cookie, false).await;
    let update = measured(&budget, &server, &edit, &cookie, false).await;
    let calls = budget.calls(2);
    println!("Person new, self edit {calls:?}");
    person_form(&create, &base, false);
    person_form(&update, &person, true);
    assert!(update.contains(&format!("value=\"{}\"", f.adult.name)));
    assert_eq!(before, people_state(f).await);
    for id in [f.minor.id, other.account.person_id] {
        let denied = server
            .get(&format!("{base}/{id}/edit"))
            .add_header(header::COOKIE, cookie.as_str())
            .await;
        assert!(matches!(
            denied.status_code(),
            StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
        ));
        assert!(!denied.text().contains("id=\"person-form\""));
        assert!(!denied.text().contains(&f.minor.name));
    }
    f.member().await;
    let denied = server
        .get(&new)
        .add_header(header::COOKIE, cookie.as_str())
        .await;
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains("initial_guardian_declaration"));
    f.revoke().await;
    let denied = server.get(&edit).add_header(header::COOKIE, cookie).await;
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains("id=\"person-form\""));
    other.close().await;
    close_page_server(boot, server, app).await;
    assert!(calls.iter().all(|&n| n <= 25));
}

#[tokio::test]
async fn panel_opens_only_the_selected_dose_without_recording_it() {
    let app = Application::new().await;
    let f = &app.fixture;
    let path = format!("/households/{}/dashboard", f.household.slug);
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let before = f.effect().await;
    let budget = PageQueryBudget::new();
    let panel = measured(&budget, &server, &path, &cookie, true).await;
    assert!(panel.contains("data-dashboard-viewer"));
    assert!(!panel.contains("data-navigation-ready"));
    let url = dose_link(&panel);
    let dialog = measured(&budget, &server, &url, &cookie, false).await;
    let calls = budget.calls(2);
    println!("Dashboard panel, linked dose form {calls:?}");
    assert!(dialog.trim_start().starts_with("<dialog"));
    assert!(!dialog.contains("data-navigation-ready"));
    assert!(dialog.contains(&f.adult.name));
    assert!(dialog.contains("Synthetic tablets"));
    assert!(dialog.contains(&format!("action=\"{path}/doses/{}\"", f.medication.id)));
    assert_eq!(
        platform::hidden_field(&dialog, "source_id"),
        f.assignment.id.to_string()
    );
    assert_eq!(
        platform::hidden_field(&dialog, "dashboard_person_id"),
        f.adult.id.to_string()
    );
    assert!(!platform::hidden_field(&dialog, "authenticity_token").is_empty());
    assert!(!platform::hidden_field(&dialog, "expected_dose_amount").is_empty());
    uuid::Uuid::parse_str(&platform::hidden_field(&dialog, "client_uuid")).unwrap();
    let wrong_person = url.replace(
        &format!("record_person_id={}", f.adult.id),
        &format!("record_person_id={}", f.minor.id),
    );
    assert_ne!(wrong_person, url);
    let mismatch = server
        .get(&wrong_person)
        .add_header(header::COOKIE, cookie.as_str())
        .await;
    assert_eq!(mismatch.status_code(), StatusCode::NOT_FOUND);
    assert!(!mismatch.text().contains("Synthetic tablets"));
    assert_eq!(before, f.effect().await);
    f.revoke().await;
    let denied = server.get(&url).add_header(header::COOKIE, cookie).await;
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains("Synthetic tablets"));
    close_page_server(boot, server, app).await;
    assert!(calls.iter().all(|&n| n <= 25));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn panel_rechecks_selected_minor_after_loading_assignments() {
    let app = Application::new().await;
    let f = &app.fixture;
    let path = format!(
        "/households/{}/dashboard?dashboard_person_id={}",
        f.household.slug, f.minor.id
    );
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let mut assignment = f.assignment.clone().into_active_model();
    assignment.person_id = Set(f.minor.id);
    assignment.update(&f.admin).await.unwrap();
    let admin = f.admin.clone();
    let member = f.minor_membership.clone();
    let (server, armed) =
        change_after_query(&app, "FROM \"person_medications\"", async move || {
            let mut suspended = member.clone().into_active_model();
            suspended.status = Set("suspended".into());
            suspended.update(&admin).await.unwrap();
        })
        .await;
    let request = || {
        server
            .get(&path)
            .add_header(header::COOKIE, cookie.as_str())
            .add_header(FRAGMENT, "1")
    };
    let initial = request().await;
    assert_eq!(initial.status_code(), StatusCode::OK);
    assert!(initial.text().contains(&f.minor.name));
    assert!(initial.text().contains("Synthetic tablets"));
    armed.store(true, Ordering::SeqCst);
    let denied = request().await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains(&f.minor.name));
    assert!(!denied.text().contains("Synthetic tablets"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dose_form_rechecks_permissions_after_loading_stock_choices() {
    let app = Application::new().await;
    let f = &app.fixture;
    let path = format!("/households/{}/dashboard", f.household.slug);
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let admin = f.admin.clone();
    let member = f.membership.clone();
    let (server, armed) = change_after_query(&app, "FROM \"locations\"", async move || {
        let mut changed = member.clone().into_active_model();
        changed.permissions_version = Set(member.permissions_version + 1);
        changed.update(&admin).await.unwrap();
    })
    .await;
    let url = dose_link(&page_html(&server, &path, &cookie).await);
    assert!(
        page_html(&server, &url, &cookie)
            .await
            .contains("Synthetic tablets")
    );
    let before = f.effect().await;
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(&url).add_header(header::COOKIE, cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains("Synthetic tablets"));
    assert_eq!(before, f.effect().await);
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn person_edit_requires_declared_guardian_link_through_disclosure() {
    use med_tracker::models::_entities::carer_relationships;
    let app = Application::new().await;
    let f = &app.fixture;
    let created = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/people",
            app.origin, f.household.id
        ))
        .bearer_auth(app.token().await)
        .json(&json!({"person":{
            "name":"Declared child", "person_type":"minor",
            "date_of_birth":"2020-01-01", "has_capacity":false, "initial_guardian_declaration":true
        }}))
        .send()
        .await
        .unwrap();
    let child = Application::assert_status(created, 201).await["data"]["id"]
        .as_i64()
        .unwrap();
    let person = format!("/households/{}/people/{child}", f.household.slug);
    let path = format!("{person}/edit");
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let admin = f.admin.clone();
    let link = carer_relationships::Entity::find()
        .filter(carer_relationships::Column::HouseholdId.eq(f.household.id))
        .filter(carer_relationships::Column::PatientId.eq(child))
        .filter(carer_relationships::Column::CarerId.eq(f.adult.id))
        .filter(carer_relationships::Column::Active.eq(true))
        .one(&admin)
        .await
        .unwrap()
        .unwrap();
    let (server, armed) = change_after_query(&app, "account_avatars", async move || {
        let mut changed = link.clone().into_active_model();
        changed.active = Set(false);
        changed.update(&admin).await.unwrap();
    })
    .await;
    let initial = page_html(&server, &path, &cookie).await;
    assert!(initial.contains(&format!("action=\"{person}\"")));
    assert!(initial.contains("value=\"Declared child\""));
    assert!(!platform::hidden_field(&initial, "authenticity_token").is_empty());
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(&path).add_header(header::COOKIE, cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains("Declared child"));
    assert!(!denied.text().contains("id=\"person-form\""));
    drop(server);
    app.close().await;
}

#[derive(Clone, Copy)]
enum StockChange {
    Strength,
    Depleted,
    Moved,
}

async fn changed_choice(change: StockChange) {
    use sea_orm::prelude::Decimal;
    let app = Application::new().await;
    let f = &app.fixture;
    f.member().await;
    let mut original = f.medication.clone().into_active_model();
    original.dmd_system = Set(Some("https://dmd.nhs.uk".into()));
    original.dmd_concept_class = Set(Some("VMP".into()));
    original.dmd_code = Set(Some("123456".into()));
    let original = original.update(&f.admin).await.unwrap();
    let path = format!("/households/{}/dashboard", f.household.slug);
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let mut other = f
        .medication("Alternate tablets", Decimal::TEN)
        .await
        .into_active_model();
    other.dmd_system = Set(original.dmd_system);
    other.dmd_concept_class = Set(original.dmd_concept_class);
    other.dmd_code = Set(original.dmd_code);
    let other = other.update(&f.admin).await.unwrap();
    let minor = f.minor.id;
    let admin = f.admin.clone();
    let other_id = other.id;
    let (server, armed) = change_after_query(&app, r#"LEFT JOIN "locations""#, async move || {
        if matches!(change, StockChange::Moved) {
            use med_tracker::models::_entities::person_medications;
            let mut assignment = person_medications::Entity::find()
                .filter(person_medications::Column::HouseholdId.eq(other.household_id))
                .filter(person_medications::Column::MedicationId.eq(other.id))
                .one(&admin)
                .await
                .unwrap()
                .unwrap()
                .into_active_model();
            assignment.person_id = Set(minor);
            assignment.update(&admin).await.unwrap();
        } else {
            let mut changed = other.clone().into_active_model();
            if matches!(change, StockChange::Strength) {
                changed.dose_amount = Set(Some(4.0));
            } else {
                changed.current_supply = Set(Some(Decimal::ZERO));
            }
            changed.update(&admin).await.unwrap();
        }
    })
    .await;
    let url = dose_link(&page_html(&server, &path, &cookie).await);
    f.personal_assignment(other_id, 1).await;
    let choice = |id: i64| {
        Selector::parse(&format!(
            "select[name=taken_from_medication_id] option[value='{id}']"
        ))
        .unwrap()
    };
    let original_choice = choice(f.medication.id);
    let other_choice = choice(other_id);
    let initial = Html::parse_fragment(&page_html(&server, &url, &cookie).await);
    assert!(initial.select(&original_choice).next().is_some());
    assert!(initial.select(&other_choice).next().is_some());
    armed.store(true, Ordering::SeqCst);
    let denied = server
        .get(&url)
        .add_header(header::COOKIE, cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(
        Html::parse_fragment(&denied.text())
            .select(&other_choice)
            .next()
            .is_none()
    );
    let refreshed = Html::parse_fragment(&page_html(&server, &url, &cookie).await);
    assert!(refreshed.select(&original_choice).next().is_some());
    assert!(refreshed.select(&other_choice).next().is_none());
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dose_dialog_rechecks_strength_after_eligibility() {
    changed_choice(StockChange::Strength).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dose_dialog_rechecks_depletion_after_eligibility() {
    changed_choice(StockChange::Depleted).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dose_dialog_rechecks_subject_link_after_eligibility() {
    changed_choice(StockChange::Moved).await;
}
