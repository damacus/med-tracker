use super::*;
use crate::signed_in_page::{
    PageQueryBudget, SessionWait, assert_session_change_denied, boot_page_server,
    close_page_server, page_html,
};
use axum::http::StatusCode;
use sea_orm::prelude::Decimal;

#[path = "treatment_page_read/stock.rs"]
mod stock;

fn person_path(fixture: &Fixture) -> String {
    format!(
        "/households/{}/people/{}",
        fixture.household.slug, fixture.adult.id
    )
}

fn assert_form(html: &str, action: &str, editing: bool, count: usize) {
    assert!(html.contains(&format!("action=\"{action}\"")));
    assert!(!platform::hidden_field(html, "authenticity_token").is_empty());
    assert_eq!(!platform::hidden_field(html, "etag").is_empty(), editing);
    assert!(html.contains("Synthetic tablets"));
    for index in 1..count {
        assert!(html.contains(&format!("Synthetic medicine {index}")));
    }
}

#[tokio::test]
async fn treatment_pages_stay_flat_with_one_and_ten_assignments_and_local_schedule() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let schedule = schedule_lifecycle::create_schedule(&app, &app.token().await).await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let person = person_path(fixture);
    let list = format!("{person}/treatments");
    let slots = format!("{person}/dose-slots");
    let sources = [
        ("assignments", fixture.assignment.id),
        ("schedules", schedule),
    ];
    page_html(&server, &list, &cookie).await;
    let mut ids = vec![fixture.assignment.id];
    let mut samples = Vec::new();
    for count in [1, 10] {
        for position in 1..count {
            let medicine = fixture
                .medication(
                    &format!("Synthetic medicine {position}"),
                    Decimal::new(20, 0),
                )
                .await;
            ids.push(fixture.personal_assignment(medicine.id, position).await.id);
        }
        let budget = PageQueryBudget::new();
        let settings = budget.read(&server, &slots, &cookie).await;
        assert_eq!(platform::hidden_field(&settings, "revision"), "0");
        assert!(settings.contains("name=\"breakfast\""));
        let html = budget.read(&server, &list, &cookie).await;
        assert!(html.contains(&format!("href=\"{slots}\"")));
        for id in &ids {
            let source = format!("{list}/assignments/{id}");
            assert!(html.contains(&format!("href=\"{source}/edit\"")));
            assert!(html.contains(&format!("href=\"{source}/doses\"")));
        }
        for (kind, id) in sources {
            let collection = format!("{list}/{kind}");
            let source = format!("{collection}/{id}");
            let new = format!("{collection}/new");
            let edit = format!("{source}/edit");
            let doses = format!("{source}/doses");
            for target in [&new, &edit, &doses] {
                assert!(html.contains(&format!("href=\"{target}\"")));
            }
            let create = budget.read(&server, &new, &cookie).await;
            assert_form(&create, &collection, false, ids.len());
            let update = budget.read(&server, &edit, &cookie).await;
            assert_form(&update, &source, true, ids.len());
            let history = budget.read(&server, &doses, &cookie).await;
            assert!(history.contains("Synthetic tablets"));
            assert!(history.contains(&format!("action=\"{doses}\"")));
            assert!(history.contains(&format!("href=\"{list}\"")));
        }
        let calls = budget.calls(8);
        println!(
            "{count} assignments, slots/list/assignment new-edit-doses/schedule new-edit-doses {calls:?}"
        );
        samples.push(calls);
    }
    close_page_server(boot, server, app).await;
    assert_eq!(samples[0], samples[1]);
    let ceilings = [
        ("slots", 18),
        ("list", 22),
        ("new assignment", 20),
        ("edit assignment", 25),
        ("assignment doses", 28),
        ("new schedule", 20),
        ("edit schedule", 38),
        ("schedule doses", 46),
    ];
    for (calls, (route, limit)) in samples[0].iter().zip(ceilings) {
        assert!(
            *calls <= limit,
            "{route} exceeded {limit} database calls: {samples:?}"
        );
    }
}

#[tokio::test]
async fn assignment_edit_rechecks_account_after_waiting_for_session_lock() {
    let app = Application::new().await;
    let path = format!(
        "{}/treatments/assignments/{}/edit",
        person_path(&app.fixture),
        app.fixture.assignment.id
    );
    assert_session_change_denied(app, &path, "Synthetic tablets", SessionWait::Deactivation).await;
}

#[tokio::test]
async fn treatment_links_cannot_be_reused_for_a_different_person() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let minor = format!(
        "/households/{}/people/{}",
        fixture.household.slug, fixture.minor.id
    );
    let source = format!("{minor}/treatments/assignments/{}", fixture.assignment.id);
    for path in [
        format!("{minor}/dose-slots"),
        format!("{minor}/treatments/assignments/new"),
        format!("{source}/edit"),
        format!("{source}/doses"),
    ] {
        let denied = server
            .get(&path)
            .add_header("cookie", cookie.as_str())
            .await;
        assert!(matches!(
            denied.status_code(),
            StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
        ));
        assert!(!denied.text().as_str().contains("Synthetic tablets"));
    }
    close_page_server(boot, server, app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn retirement_while_reading_doses_blocks_the_selected_assignment() {
    use std::sync::atomic::Ordering;
    let app = Application::new().await;
    let fixture = &app.fixture;
    let path = format!(
        "{}/treatments/assignments/{}/doses",
        person_path(fixture),
        fixture.assignment.id
    );
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let assignment = fixture.assignment.clone();
    let (server, armed) =
        crate::signed_in_page::change_after_query(&app, "medication_takes", async move || {
            let now = chrono::Utc::now().naive_utc();
            let mut row = assignment.clone().into_active_model();
            row.active = Set(false);
            row.retired_at = Set(Some(now));
            row.updated_at = Set(now);
            row.update(&admin).await.unwrap();
        })
        .await;
    assert!(
        page_html(&server, &path, &cookie)
            .await
            .contains("Synthetic tablets")
    );
    armed.store(true, Ordering::SeqCst);
    let response = server.get(&path).add_header("cookie", cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
    assert!(!response.text().as_str().contains("Synthetic tablets"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stock_change_while_reading_treatments_preserves_the_source_links() {
    use std::sync::atomic::Ordering;
    let app = Application::new().await;
    let fixture = &app.fixture;
    let path = format!("{}/treatments", person_path(fixture));
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let medicine = fixture.medication.clone();
    let (server, armed) = crate::signed_in_page::change_after_query(
        &app,
        "medication_pause_periods",
        async move || {
            let mut stock = medicine.clone().into_active_model();
            stock.current_supply = Set(Some(Decimal::new(8, 0)));
            stock.update(&admin).await.unwrap();
        },
    )
    .await;
    armed.store(true, Ordering::SeqCst);
    let html = page_html(&server, &path, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(html.contains(&format!(
        "{path}/assignments/{}/doses",
        fixture.assignment.id
    )));
    drop(server);
    app.close().await;
}

#[tokio::test]
async fn twenty_one_assignments_keep_stable_links_on_both_pages() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let mut ids = vec![fixture.assignment.id];
    for position in 1..=20 {
        let medicine = fixture
            .medication(&format!("Page medicine {position}"), Decimal::TEN)
            .await;
        ids.push(fixture.personal_assignment(medicine.id, position).await.id);
    }
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let path = format!("{}/treatments", person_path(fixture));
    let budget = PageQueryBudget::new();
    for (page, expected) in [(1, &ids[..20]), (2, &ids[20..])] {
        let html = budget
            .read(&server, &format!("{path}?page={page}"), &cookie)
            .await;
        let document = scraper::Html::parse_document(&html);
        let selector = scraper::Selector::parse("#main article a[href$='/doses']").unwrap();
        let links = document
            .select(&selector)
            .map(|a| a.attr("href").unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            links,
            expected
                .iter()
                .map(|id| format!("{path}/assignments/{id}/doses"))
                .collect::<Vec<_>>()
        );
        assert_eq!(html.contains("href=\"?page=2\""), page == 1);
        assert_eq!(html.contains("href=\"?page=1\""), page == 2);
    }
    let calls = budget.calls(2);
    println!("Twenty-one assignments first and second pages {calls:?}");
    close_page_server(boot, server, app).await;
    assert_eq!(calls[0], calls[1]);
    assert!(calls[0] <= 25, "{calls:?}");
}

#[tokio::test]
async fn treatment_edit_preconditions_match_the_canonical_api_responses() {
    let app = Application::new().await;
    let token = app.token().await;
    let fixture = &app.fixture;
    let schedule = schedule_lifecycle::create_schedule(&app, &token).await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for (browser, api, id) in [
        ("assignments", "person_medications", fixture.assignment.id),
        ("schedules", "schedules", schedule),
    ] {
        let form = page_html(
            &server,
            &format!("{}/treatments/{browser}/{id}/edit", person_path(fixture)),
            &cookie,
        )
        .await;
        let response = app
            .client
            .get(format!(
                "{}/api/v1/households/{}/{api}/{id}",
                app.origin, fixture.household.id
            ))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        let document = scraper::Html::parse_document(&form);
        let input = scraper::Selector::parse("#main input[name=etag]").unwrap();
        assert_eq!(
            document.select(&input).next().unwrap().attr("value"),
            Some(response.headers()["etag"].to_str().unwrap())
        );
    }
    close_page_server(boot, server, app).await;
}
