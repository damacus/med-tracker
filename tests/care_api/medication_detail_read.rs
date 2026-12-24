use super::*;
use crate::signed_in_page::{
    ActorChange, PageQueryBudget, SessionWait, assert_actor_change_denied,
    assert_session_change_denied, boot_page_server, change_after_query, close_page_server,
    page_html,
};
use axum::http::{Method, StatusCode, header};
use med_tracker::models::_entities::dosages as option;
use scraper::{Html, Selector};
use sea_orm::prelude::Decimal;
use std::sync::atomic::Ordering;

const ACTIVE_ASSIGNMENTS: &str = r#"ORDER BY "person_medications"."position" ASC"#;

fn path(fixture: &Fixture, id: i64) -> String {
    format!("/households/{}/medications/{id}", fixture.household.slug)
}

fn selected(fixture: &Fixture, person: i64) -> String {
    format!(
        "{}?record_source_type=person_medication&record_source_id={}&record_person_id={person}",
        path(fixture, fixture.medication.id),
        fixture.assignment.id
    )
}

async fn add_history(fixture: &Fixture, start: i64, end: i64) {
    let now = chrono::Utc::now().naive_utc();
    for index in start..end {
        medication_takes::ActiveModel {
            household_id: Set(fixture.household.id),
            person_medication_id: Set(Some(fixture.assignment.id)),
            taken_from_location_id: Set(Some(fixture.location.id)),
            taken_from_medication_id: Set(Some(fixture.medication.id)),
            dose_amount: Set(Some(Decimal::new(index + 1, 0))),
            dose_unit: Set(Some("tablet".into())),
            taken_at: Set(Some(now - chrono::Duration::hours(12 - index))),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(&fixture.admin)
        .await
        .unwrap();
    }
}

fn assert_detail(body: &str, fixture: &Fixture, manager: bool, open: bool, count: usize) {
    let document = Html::parse_document(body);
    let url = path(fixture, fixture.medication.id);
    let find = |selector: &str| {
        document
            .select(&Selector::parse(selector).unwrap())
            .next()
            .is_some()
    };
    assert!(body.contains("Synthetic tablets"));
    assert!(body.contains(&fixture.location.name));
    for suffix in ["edit", "move", "dosage_options"] {
        assert_eq!(find(&format!("#main a[href='{url}/{suffix}']")), manager);
    }
    assert_eq!(find(&format!("form[action='{url}/refill']")), manager);
    assert_eq!(find("#record-dose-dialog[data-dialog-auto-open]"), open);
    assert!(find(&format!(
        "#record-dose-dialog form[action='{url}/doses'] input[name=source_id][value='{}']",
        fixture.assignment.id
    )));
    assert!(find(
        "#record-dose-dialog input[name=authenticity_token]:not([value=''])"
    ));
    let history = Selector::parse("section[aria-labelledby=dose-history-heading] li").unwrap();
    let entries = document.select(&history).collect::<Vec<_>>();
    assert_eq!(entries.len(), count.min(5));
    for (index, entry) in entries.iter().enumerate() {
        let text = entry.text().collect::<String>();
        assert!(text.contains(&fixture.adult.name));
        assert!(text.contains(&fixture.location.name));
        assert!(text.contains(&format!("{} tablet", count - index)));
    }
}

#[tokio::test]
async fn detail_and_selected_dose_keep_flat_request_budgets_as_history_grows() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let url = path(fixture, fixture.medication.id);
    let record = selected(fixture, fixture.adult.id);
    let mut calls = Vec::new();
    let mut previous = 0;
    for (count, manager) in [(0, true), (1, true), (10, true), (10, false)] {
        if !manager {
            fixture.member().await;
        }
        add_history(fixture, previous, count).await;
        previous = count;
        let effects = fixture.effect().await;
        page_html(&server, &url, &cookie).await;
        page_html(&server, &record, &cookie).await;
        let budget = PageQueryBudget::new();
        for (route, open) in [(&url, false), (&record, true)] {
            let body = budget.read(&server, route, &cookie).await;
            assert_detail(
                &body,
                fixture,
                manager,
                open,
                usize::try_from(count).unwrap(),
            );
        }
        calls.push(budget.calls(2));
        assert_eq!(fixture.effect().await, effects);
    }
    close_page_server(boot, server, app).await;
    println!(
        "Medication detail and selected dose callbacks for manager 0/1/10 takes, member 10 takes: {calls:?}"
    );
    assert_eq!(calls[1], calls[2]);
    assert!(calls.iter().flatten().all(|n| *n <= 25), "{calls:?}");
}

#[tokio::test]
async fn selected_source_and_household_boundaries_survive_detail_reads() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let url = path(fixture, fixture.medication.id);
    let other = fixture.foreign_household().await;
    let foreign = other.medication("Foreign medication", Decimal::TEN).await;
    let hidden = fixture
        .medication("Unlinked private stock", Decimal::TEN)
        .await;
    let mut hidden = hidden.into_active_model();
    hidden.created_by_membership_id = Set(None);
    let hidden = hidden.update(&fixture.admin).await.unwrap();
    fixture.member().await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for method in [Method::GET, Method::HEAD] {
        let response = server
            .method(method.clone(), &url)
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(response.status_code(), StatusCode::OK);
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
        assert_eq!(response.as_bytes().is_empty(), method == Method::HEAD);
        let anonymous = server.method(method, &url).await;
        assert_eq!(anonymous.status_code(), StatusCode::SEE_OTHER);
        assert_eq!(anonymous.header(header::LOCATION), "/login");
    }
    for target in [
        path(fixture, foreign.id),
        path(fixture, hidden.id),
        selected(fixture, fixture.minor.id),
        format!("{url}?record_source_id={}", fixture.assignment.id),
    ] {
        let denied = server
            .get(&target)
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(denied.status_code(), StatusCode::NOT_FOUND);
        for marker in [
            "Foreign medication",
            "Unlinked private stock",
            "Synthetic tablets",
            "record-dose-dialog",
        ] {
            assert!(!denied.text().contains(marker));
        }
    }
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn session_and_permission_changes_deny_pending_detail() {
    let app = Application::new_single_connection(None).await;
    let url = path(&app.fixture, app.fixture.medication.id);
    assert_actor_change_denied(
        app,
        &url,
        "Synthetic tablets",
        ActorChange::ChangePermissions,
    )
    .await;
    let app = Application::new().await;
    let url = path(&app.fixture, app.fixture.medication.id);
    assert_session_change_denied(app, &url, "Synthetic tablets", SessionWait::Expiry).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relink_after_assignment_lookup_denies_selected_dose_and_history() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    add_history(fixture, 0, 1).await;
    let replacement = fixture.medication("Replacement", Decimal::TEN).await;
    let route = selected(fixture, fixture.adult.id);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let assignment = fixture.assignment.clone();
    let (server, armed) = change_after_query(&app, ACTIVE_ASSIGNMENTS, async move || {
        let mut changed = assignment.clone().into_active_model();
        changed.medication_id = Set(replacement.id);
        changed.update(&admin).await.unwrap();
    })
    .await;
    assert_detail(
        &page_html(&server, &route, &cookie).await,
        fixture,
        true,
        true,
        1,
    );
    armed.store(true, Ordering::SeqCst);
    let denied = server
        .get(&route)
        .add_header("cookie", cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains("Synthetic tablets"));
    assert_eq!(
        server
            .get(&route)
            .add_header("cookie", cookie.as_str())
            .await
            .status_code(),
        StatusCode::NOT_FOUND
    );
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relinking_a_retired_source_denies_pending_history_without_active_assignments() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    add_history(fixture, 0, 1).await;
    let mut retired = fixture.assignment.clone().into_active_model();
    retired.active = Set(false);
    retired.retired_at = Set(Some(chrono::Utc::now().naive_utc()));
    let assignment = retired.update(&fixture.admin).await.unwrap();
    let replacement = fixture.medication("Replacement", Decimal::TEN).await;
    let route = path(fixture, fixture.medication.id);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let (server, armed) = change_after_query(&app, ACTIVE_ASSIGNMENTS, async move || {
        let mut changed = assignment.clone().into_active_model();
        changed.medication_id = Set(replacement.id);
        changed.update(&admin).await.unwrap();
    })
    .await;
    let initial = page_html(&server, &route, &cookie).await;
    assert!(initial.contains("dose-history-heading"));
    assert!(!initial.contains("data-dose-form"));
    armed.store(true, Ordering::SeqCst);
    let denied = server
        .get(&route)
        .add_header("cookie", cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains("dose-history-heading"));
    let refreshed = page_html(&server, &route, &cookie).await;
    assert!(refreshed.contains("Synthetic tablets"));
    assert!(!refreshed.contains("dose-history-heading"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quantity_adjustment_does_not_revoke_detail_access() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let route = path(fixture, fixture.medication.id);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let medication = fixture.medication.clone();
    let (server, armed) = change_after_query(&app, ACTIVE_ASSIGNMENTS, async move || {
        let mut changed = medication.clone().into_active_model();
        changed.current_supply = Set(Some(Decimal::new(9, 0)));
        changed.updated_at = Set(medication.updated_at + chrono::Duration::seconds(1));
        changed.update(&admin).await.unwrap();
    })
    .await;
    armed.store(true, Ordering::SeqCst);
    assert_detail(
        &page_html(&server, &route, &cookie).await,
        fixture,
        true,
        false,
        0,
    );
    assert!(!armed.load(Ordering::SeqCst));
    let changed = page_html(&server, &route, &cookie).await;
    assert!(changed.contains("9 tablets"));
    drop(server);
    app.close().await;
}

async fn seed(f: &Fixture, amount: i32) -> option::Model {
    let now = chrono::Utc::now().naive_utc();
    option::ActiveModel {
        household_id: Set(f.household.id),
        medication_id: Set(f.medication.id),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        amount: Set(Decimal::from(amount)),
        current_supply: Set(Some(Decimal::TEN)),
        default_dose_cycle: Set(0),
        default_for_adults: Set(false),
        default_for_children: Set(false),
        default_max_daily_doses: Set(3),
        default_min_hours_between_doses: Set(Decimal::from(4)),
        description: Set(Some(format!("Measured option {amount}"))),
        frequency: Set("daily".into()),
        unit: Set("tablet".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&f.admin)
    .await
    .unwrap()
}

#[tokio::test]
async fn multiple_options_stay_with_the_visible_medicine_in_id_order() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    seed(fixture, 7).await;
    seed(fixture, 3).await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let url = path(fixture, fixture.medication.id);
    page_html(&server, &url, &cookie).await;
    let budget = PageQueryBudget::new();
    let html = budget.read(&server, &url, &cookie).await;
    let document = Html::parse_document(&html);
    let headings = Selector::parse("[data-dose-options-summary] h3").unwrap();
    let labels = document
        .select(&headings)
        .map(|heading| heading.text().collect::<String>())
        .collect::<Vec<_>>();
    assert_eq!(labels, ["Measured option 7", "Measured option 3"]);
    assert!(budget.calls(1)[0] <= 25);
    close_page_server(boot, server, app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reparented_dosage_is_withheld_from_medication_detail() {
    let app = Application::new().await;
    let f = &app.fixture;
    let option = seed(f, 1).await;
    let replacement = f.medication("Replacement", Decimal::TEN).await;
    let url = path(f, f.medication.id);
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let admin = f.admin.clone();
    let (server, armed) = change_after_query(&app, ACTIVE_ASSIGNMENTS, async move || {
        let mut row = option.clone().into_active_model();
        row.medication_id = Set(replacement.id);
        row.update(&admin).await.unwrap();
    })
    .await;
    let first = page_html(&server, &url, &cookie).await;
    assert!(first.contains("Measured option 1"));
    armed.store(true, Ordering::SeqCst);
    let response = server.get(&url).add_header("cookie", cookie.as_str()).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
    assert!(!response.text().contains("Measured option 1"));
    drop(server);
    app.close().await;
}

#[tokio::test]
async fn option_refresh_keeps_localised_record_dialog_and_token() {
    let app = Application::new().await;
    let f = &app.fixture;
    seed(f, 3).await;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let url = format!("{}?manage_options=true", path(f, f.medication.id));
    let title = Selector::parse("#record-dose-dialog-title").unwrap();
    for (locale, text) in [
        ("en", "Record dose"),
        ("cy", "Cofnodi dos"),
        ("ga", "Taifead dáileog"),
        ("pt", "Registar dose"),
        ("es", "Registrar dosis"),
    ] {
        let response = server
            .get(&url)
            .add_header(header::COOKIE, &cookie)
            .add_header(header::ACCEPT_LANGUAGE, locale)
            .await;
        assert_eq!(response.status_code(), StatusCode::OK);
        let body = response.text();
        assert_detail(&body, f, true, false, 0);
        let document = Html::parse_document(&body);
        let options =
            Selector::parse("[data-medication-options] [data-dose-options-list]").unwrap();
        assert!(
            document
                .select(&options)
                .next()
                .unwrap()
                .text()
                .any(|value| value == "Measured option 3")
        );
        let heading = document.select(&title).next().unwrap();
        assert_eq!(heading.text().collect::<String>(), text);
    }
    close_page_server(boot, server, app).await;
}
