use super::*;
use crate::signed_in_page::{
    PageQueryBudget, boot_page_server, change_after_query, close_page_server, page_html,
};
use axum::http::{StatusCode, header};
use med_tracker::models::_entities::{conditions, health_event_conditions, health_events};
use std::sync::atomic::Ordering;

async fn condition(fixture: &Fixture, person: i64, title: &str) -> i64 {
    let now = chrono::Utc::now().naive_utc();
    conditions::ActiveModel {
        household_id: Set(fixture.household.id),
        person_id: Set(person),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        title: Set(title.into()),
        activity_status: Set(0),
        certainty: Set(0),
        provenance: Set(0),
        notes: Set(Some(format!("Notes for {title}"))),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await
    .unwrap()
    .id
}

async fn link(fixture: &Fixture, id: i64, position: usize) -> i64 {
    let now = chrono::Utc::now().naive_utc();
    let event = health_events::ActiveModel {
        household_id: Set(fixture.household.id),
        person_id: Set(fixture.adult.id),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        event_kind: Set(0),
        title: Set(format!("Review visit {position}")),
        started_on: Set(now.date()),
        tags: Set(json!([])),
        medical_help_sought: Set(false),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await
    .unwrap();
    health_event_conditions::ActiveModel {
        household_id: Set(fixture.household.id),
        person_id: Set(fixture.adult.id),
        health_event_id: Set(event.id),
        condition_id: Set(id),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await
    .unwrap();
    event.id
}

#[tokio::test]
async fn condition_pages_stay_flat_for_one_and_ten_conditions_and_linked_episodes() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let adult = fixture.adult.id;
    let person = format!("/households/{}/people/{adult}", fixture.household.slug);
    let base = format!("{person}/conditions");
    let id = condition(fixture, adult, "Migraine").await;
    condition(fixture, fixture.minor.id, "Other history").await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    page_html(&server, &base, &cookie).await;
    let overview = page_html(&server, &format!("{person}/health"), &cookie).await;
    assert!(overview.contains("Migraine"));
    assert!(overview.contains("Suspected · Active"));
    assert!(!overview.contains("Notes for Migraine"));
    assert!(!overview.contains("Other history"));
    let budget = PageQueryBudget::new();
    let mut ids = vec![id];
    let mut events = Vec::new();
    for size in [1, 10] {
        while events.len() < size {
            let position = events.len();
            events.push(link(fixture, id, position).await);
            if position > 0 {
                ids.push(condition(fixture, adult, &format!("History {position}")).await);
            }
        }
        let dashboard = budget
            .read(&server, &format!("{person}/health"), &cookie)
            .await;
        assert!(dashboard.contains(&format!("{size} active")));
        assert!(!dashboard.contains("History 9"));
        let index = budget.read(&server, &base, &cookie).await;
        assert!(index.contains(&fixture.adult.name));
        assert!(!index.contains("Other history"));
        assert!(index.contains(&format!("{base}/new?locale=en")));
        for record in &ids {
            assert!(index.contains(&format!("{base}/{record}?locale=en")));
        }
        let show = budget
            .read(&server, &format!("{base}/{id}?locale=en"), &cookie)
            .await;
        assert!(show.contains("Notes for Migraine"));
        assert!(show.contains(&format!("{base}/{id}/edit?locale=en")));
        assert!(show.contains(&format!("{base}/{id}/delete")));
        for (position, event) in events.iter().enumerate() {
            assert!(show.contains(&format!("Review visit {position}")));
            assert!(show.contains(&format!("{person}/health_events/{event}?locale=en")));
        }
        let new = budget
            .read(&server, &format!("{base}/new?locale=en"), &cookie)
            .await;
        assert!(new.contains("id=\"condition-title\""));
        assert!(!new.contains("Notes for Migraine"));
        let edit = budget
            .read(&server, &format!("{base}/{id}/edit?locale=en"), &cookie)
            .await;
        assert!(edit.contains("Notes for Migraine"));
        assert!(edit.contains("name=\"etag\""));
        assert!(!edit.contains("name=\"etag\" value=\"\""));
    }
    let calls = budget.calls(10);
    println!("Condition dashboard/index/show/new/edit database calls for one then ten: {calls:?}");
    let target = format!("{person}/health_events/{}?locale=en", events[0]);
    assert!(
        page_html(&server, &target, &cookie)
            .await
            .contains("Review visit 0")
    );
    close_page_server(boot, server, app).await;
    assert_eq!(calls[..5], calls[5..]);
    assert!(calls.iter().all(|&count| count <= 25), "{calls:?}");
}

#[tokio::test]
async fn condition_pages_separate_view_from_manage_and_check_the_person() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let people = format!("/households/{}/people", fixture.household.slug);
    let base = format!("{people}/{}/conditions", fixture.minor.id);
    let id = condition(fixture, fixture.minor.id, "Minor history").await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for path in [base.clone(), format!("{base}/{id}")] {
        let html = page_html(&server, &path, &cookie).await;
        assert!(html.contains("Minor history"));
        assert!(!html.contains(&format!("{base}/new")));
        assert!(!html.contains(&format!("{base}/{id}/edit")));
        assert!(!html.contains(&format!("{base}/{id}/delete")));
    }
    for path in [format!("{base}/new"), format!("{base}/{id}/edit")] {
        let response = server
            .get(&path)
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
        assert!(!response.text().contains("Minor history"));
    }
    for suffix in ["", "/edit"] {
        let path = format!("{people}/{}/conditions/{id}{suffix}", fixture.adult.id);
        let response = server
            .get(&path)
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(response.status_code(), StatusCode::NOT_FOUND);
        assert!(!response.text().contains("Minor history"));
        let anonymous = server.get(&path).await;
        assert_eq!(anonymous.status_code(), StatusCode::SEE_OTHER);
        assert_eq!(anonymous.header(header::LOCATION), "/login");
    }
    close_page_server(boot, server, app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn condition_show_denies_subject_suspension_after_reading_links() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let id = condition(fixture, fixture.minor.id, "Minor history").await;
    let path = format!(
        "/households/{}/people/{}/conditions/{id}",
        fixture.household.slug, fixture.minor.id
    );
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let participant = fixture.minor_membership.clone();
    let (server, armed) = change_after_query(&app, "health_event_conditions", async move || {
        let mut suspended = participant.clone().into_active_model();
        suspended.status = Set("suspended".into());
        suspended.update(&admin).await.unwrap();
    })
    .await;
    let initial = page_html(&server, &path, &cookie).await;
    assert!(initial.contains("Notes for Minor history"));
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(&path).add_header("cookie", cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        denied.status_code(),
        StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
    ));
    assert!(!denied.text().contains("Minor history"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn condition_edit_matches_api_revision_and_show_withholds_a_removed_link() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let adult = fixture.adult.id;
    let household = fixture.household.id;
    let id = condition(fixture, adult, "Migraine").await;
    let event = link(fixture, id, 0).await;
    link(fixture, id, 1).await;
    let api = app
        .client
        .get(format!(
            "{}/api/v1/households/{household}/conditions/{id}",
            app.origin
        ))
        .bearer_auth(app.token().await)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let revision = api.headers()["etag"].to_str().unwrap();
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let path = format!(
        "/households/{}/people/{adult}/conditions/{id}",
        fixture.household.slug
    );
    let admin = fixture.admin.clone();
    let (server, armed) = change_after_query(&app, "health_event_conditions", async move || {
        let removed = health_event_conditions::Entity::delete_many()
            .filter(health_event_conditions::Column::HouseholdId.eq(household))
            .filter(health_event_conditions::Column::ConditionId.eq(id))
            .filter(health_event_conditions::Column::HealthEventId.eq(event))
            .exec(&admin)
            .await
            .unwrap();
        assert_eq!(removed.rows_affected, 1);
    })
    .await;
    let edit = page_html(&server, &format!("{path}/edit"), &cookie).await;
    let selector = scraper::Selector::parse("input[name=etag]").unwrap();
    assert_eq!(
        scraper::Html::parse_document(&edit)
            .select(&selector)
            .next()
            .unwrap()
            .attr("value"),
        Some(revision)
    );
    let show = page_html(&server, &path, &cookie).await;
    assert!(show.find("Review visit 1").unwrap() < show.find("Review visit 0").unwrap());
    armed.store(true, Ordering::SeqCst);
    let denied = server
        .get(&path)
        .add_header("cookie", cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        denied.status_code(),
        StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
    ));
    assert!(!denied.text().contains("Review visit 0"));
    let retry = page_html(&server, &path, &cookie).await;
    assert!(!retry.contains("Review visit 0"));
    assert!(retry.contains("Review visit 1"));
    drop(server);
    app.close().await;
}
