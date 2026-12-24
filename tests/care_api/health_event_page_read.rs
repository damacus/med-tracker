use super::*;
use crate::signed_in_page::{
    ActorChange, PageQueryBudget, assert_actor_change_denied, boot_page_server, close_page_server,
    page_html,
};
use axum::http::{Method, StatusCode, header};

const TITLE: &str = "Synthetic journal";
const NOTE: &str = "Synthetic observation";

fn person_path(app: &Application, person: i64) -> String {
    format!("/households/{}/people/{person}", app.fixture.household.slug)
}

async fn add_episode(app: &Application, token: &str, person: i64, number: usize) -> (String, i64) {
    let endpoint = format!(
        "{}/api/v1/households/{}/health_events",
        app.origin, app.fixture.household.id
    );
    let response = app
        .client
        .post(&endpoint)
        .bearer_auth(token)
        .json(&json!({
            "health_event": {
                "person_id": person.to_string(), "event_kind":"illness",
                "title": format!("{TITLE} {number}"), "started_on":"2026-06-17"
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 201);
    let event = response.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();
    let response = app
        .client
        .post(format!("{endpoint}/{event}/entries"))
        .bearer_auth(token)
        .json(&json!({
            "health_event_entry": {
                "entry_kind":"note", "occurred_on":"2026-06-18",
                "body":format!("{NOTE} {number}")
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 201);
    let entry = response.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();
    (
        format!("{}/health_events/{event}", person_path(app, person)),
        entry,
    )
}

#[tokio::test]
async fn health_navigation_starts_with_viewer_and_preserves_explicit_subject() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let home = format!("/households/{}/health", fixture.household.slug);
    let child = person_path(&app, fixture.minor.id);
    let budget = PageQueryBudget::new();
    for large in [false, true] {
        if large {
            super::people_read::add_participants(fixture).await;
        }
        for (path, id) in [
            (home.clone(), fixture.account.person_id),
            (format!("{child}/health"), fixture.minor.id),
        ] {
            let html = budget.read(&server, &path, &cookie).await;
            assert!(html.contains("Health overview"));
            assert!(html.contains(&format!(r#"href="{home}""#)));
            assert!(html.contains(&format!(r#"data-selected-person="{id}""#)));
            assert!(html.contains(&format!(r#"data-person-id="{}""#, fixture.minor.id)));
            assert!(!html.contains(r#"data-person-id="all""#));
            assert!(html.contains(&format!("/people/{id}/conditions?locale=en")));
        }
    }
    let calls = budget.calls(4);
    assert_eq!(calls[..2], calls[2..]);
    assert!(calls.iter().all(|count| *count <= 25), "{calls:?}");
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn health_event_page_database_calls_for_overview_list_forms_and_detail_control() {
    let app = Application::new().await;
    let person = app.fixture.adult.id;
    let root = person_path(&app, person);
    let overview = format!("{root}/health");
    let list = format!("{root}/health_events");
    let token = app.token().await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    page_html(&server, &overview, &cookie).await;
    let budget = PageQueryBudget::new();
    for path in [&overview, &list] {
        let empty = budget.read(&server, path, &cookie).await;
        assert!(empty.contains(&app.fixture.adult.name));
        assert!(!empty.contains(TITLE));
    }
    let (event, entry) = add_episode(&app, &token, person, 1).await;
    for count in [1, 10] {
        for number in 2..=count {
            add_episode(&app, &token, person, number).await;
        }
        let recent = budget.read(&server, &overview, &cookie).await;
        assert_eq!(recent.matches("id=\"event-title-").count(), count.min(3));
        assert!(recent.contains(&format!("{TITLE} {count}")));
        assert!(recent.contains(&format!("{list}/")));
        assert!(!recent.contains("#event-"));
        let all = budget.read(&server, &list, &cookie).await;
        assert_eq!(all.matches("id=\"event-title-").count(), count);
        assert!(all.contains(&format!("{event}/edit?locale=en")));
        assert!(all.contains(&format!("{NOTE} {count}")));
        let detail = budget.read(&server, &event, &cookie).await;
        assert!(detail.contains(&format!("{NOTE} 1")));
    }
    let filtered = budget
        .read(&server, &format!("{list}?q=observation%205"), &cookie)
        .await;
    assert!(filtered.contains(&format!("{TITLE} 5")));
    assert_eq!(filtered.matches("id=\"event-title-").count(), 1);
    let new = budget
        .read(
            &server,
            &format!("{list}/new?event_kind=suspected_side_effect"),
            &cookie,
        )
        .await;
    assert!(new.contains("Synthetic tablets"));
    let edit = budget
        .read(&server, &format!("{event}/edit"), &cookie)
        .await;
    let update = budget
        .read(&server, &format!("{event}/entries/{entry}/edit"), &cookie)
        .await;
    for form in [&edit, &update] {
        assert!(form.contains(&format!("{TITLE} 1")));
        assert!(form.contains("name=\"etag\" value=\""));
        assert!(!form.contains("name=\"etag\" value=\"\""));
    }
    assert!(update.contains(&format!("{NOTE} 1")));
    let calls = budget.calls(12);
    println!(
        "Health overview/list empty, overview/list/detail for one and ten episodes, search/new/edit/entry edit calls {calls:?}"
    );
    close_page_server(boot, server, app).await;
    assert_eq!(calls[2..4], calls[5..7]);
    assert!(
        calls[4] <= 22 && calls[7] <= 23,
        "episode control {calls:?}"
    );
    assert!(calls.iter().all(|count| *count <= 25), "{calls:?}");
}

#[tokio::test]
async fn health_event_page_read_checks_subject_record_and_manage_authority() {
    let app = Application::new().await;
    let token = app.token().await;
    let minor = app.fixture.minor.id;
    let root = person_path(&app, minor);
    let (event, entry) = add_episode(&app, &token, minor, 1).await;
    let (own, _) = add_episode(&app, &token, app.fixture.adult.id, 2).await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for path in [
        format!("{root}/health"),
        format!("{root}/health_events"),
        format!("{root}/health_events/new"),
        format!("{own}/edit"),
    ] {
        for method in [Method::GET, Method::HEAD] {
            let response = server
                .method(method.clone(), &path)
                .add_header("cookie", cookie.as_str())
                .await;
            assert_eq!(response.status_code(), StatusCode::OK);
            assert_eq!(response.as_bytes().is_empty(), method == Method::HEAD);
            let anonymous = server.method(method, &path).await;
            assert_eq!(anonymous.status_code(), StatusCode::SEE_OTHER);
            assert_eq!(anonymous.header(header::LOCATION), "/login");
            assert!(!anonymous.text().contains(TITLE));
        }
    }
    let list = page_html(&server, &format!("{root}/health_events"), &cookie).await;
    assert!(list.contains(&format!("{TITLE} 1")));
    assert!(!list.contains(&format!("{TITLE} 2")));
    assert!(!list.contains(&format!("{event}/edit")));
    for (path, status) in [
        (format!("{event}/edit"), StatusCode::FORBIDDEN),
        (
            format!("{event}/entries/{entry}/edit"),
            StatusCode::FORBIDDEN,
        ),
        (format!("{own}/entries/{entry}/edit"), StatusCode::NOT_FOUND),
        (
            format!(
                "{}/edit",
                event.replace(&root, &person_path(&app, app.fixture.adult.id))
            ),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let response = server
            .get(&path)
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(response.status_code(), status, "{path}");
        assert!(!response.text().contains(TITLE));
        assert!(!response.text().contains(NOTE));
    }
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn health_event_page_read_rechecks_permissions_before_list_disclosure() {
    let app = Application::new_single_connection(None).await;
    let person = app.fixture.adult.id;
    let token = app.token().await;
    add_episode(&app, &token, person, 1).await;
    let path = format!("{}/health_events", person_path(&app, person));
    assert_actor_change_denied(app, &path, NOTE, ActorChange::ChangePermissions).await;
}

#[tokio::test]
async fn health_event_page_read_rechecks_session_before_entry_disclosure() {
    let app = Application::new_single_connection(None).await;
    let token = app.token().await;
    let (event, entry) = add_episode(&app, &token, app.fixture.adult.id, 1).await;
    let path = format!("{event}/entries/{entry}/edit");
    assert_actor_change_denied(app, &path, NOTE, ActorChange::RevokeSession).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn health_event_page_read_separates_global_referrals_from_local_episode_management() {
    use med_tracker::models::entities::carer_relationship;
    use std::sync::atomic::Ordering;

    let app = Application::new().await;
    let fixture = &app.fixture;
    let token = app.token().await;
    let created = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/people",
            app.origin, fixture.household.id
        ))
        .bearer_auth(&token)
        .json(&json!({"person": {
            "name": "Synthetic guarded child", "person_type": "minor",
            "date_of_birth": "2020-01-01", "has_capacity": false,
            "initial_guardian_declaration": true
        }}))
        .send()
        .await
        .unwrap();
    let child = Application::assert_status(created, 201).await["data"]["id"]
        .as_i64()
        .unwrap();
    let destination = fixture.foreign_household().await;
    let now = chrono::Utc::now().naive_utc();
    for person in [fixture.adult.id, child] {
        household_memberships::ActiveModel {
            person_id: Set(person),
            household_id: Set(destination.household.id),
            role: Set("member".into()),
            status: Set("active".into()),
            joined_at: Set(now),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(&fixture.admin)
        .await
        .unwrap();
    }
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let link = carer_relationship::Entity::find()
        .filter(carer_relationship::Column::HouseholdId.eq(fixture.household.id))
        .filter(carer_relationship::Column::CarerId.eq(fixture.adult.id))
        .filter(carer_relationship::Column::PatientId.eq(child))
        .one(&admin)
        .await
        .unwrap()
        .unwrap();
    let (server, armed) =
        crate::signed_in_page::change_after_query(&app, "account_avatars", async move || {
            let mut withdrawn = link.clone().into_active_model();
            withdrawn.active = Set(false);
            withdrawn.update(&admin).await.unwrap();
        })
        .await;
    let path = format!("/households/{}/people/{child}", destination.household.slug);
    let overview = format!("{path}/health");
    let referrals = format!("/profile/care-history/{child}/referrals");
    assert!(
        page_html(&server, &overview, &cookie)
            .await
            .contains(&referrals)
    );
    let local = page_html(&server, &format!("{path}/conditions"), &cookie).await;
    assert!(!local.contains(&format!("{path}/conditions/new")));
    armed.store(true, Ordering::SeqCst);
    let changed = page_html(&server, &overview, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(changed.contains("Synthetic guarded child"));
    assert!(!changed.contains(&referrals));
    drop(server);
    destination.close().await;
    app.close().await;
}

#[derive(Clone, Copy)]
enum MovedRecord {
    Journal,
    Medication,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn health_event_page_read_rejects_journal_moved_between_listed_episodes() {
    assert_move_denied(MovedRecord::Journal).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn health_event_page_read_rejects_medication_moved_between_listed_episodes() {
    assert_move_denied(MovedRecord::Medication).await;
}

async fn assert_move_denied(record: MovedRecord) {
    use med_tracker::models::entities::{health_event_entry, health_event_medication};
    use std::sync::atomic::Ordering;

    let app = Application::new().await;
    let fixture = &app.fixture;
    let token = app.token().await;
    let (first, entry_id) = add_episode(&app, &token, fixture.adult.id, 1).await;
    let (second, _) = add_episode(&app, &token, fixture.adult.id, 2).await;
    let (list, first_id) = first.rsplit_once('/').unwrap();
    let first_id = first_id.parse::<i64>().unwrap();
    let second_id = second.rsplit_once('/').unwrap().1.parse::<i64>().unwrap();
    let admin = fixture.admin.clone();
    let entry = health_event_entry::Entity::find_by_id(entry_id)
        .filter(health_event_entry::Column::HouseholdId.eq(fixture.household.id))
        .filter(health_event_entry::Column::HealthEventId.eq(first_id))
        .one(&admin)
        .await
        .unwrap()
        .unwrap();
    let now = chrono::Utc::now().naive_utc();
    let link = health_event_medication::ActiveModel {
        health_event_id: Set(first_id),
        household_id: Set(fixture.household.id),
        medication_id: Set(Some(fixture.medication.id)),
        medication_name: Set("Synthetic linked medicine".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&admin)
    .await
    .unwrap();
    let expected = match record {
        MovedRecord::Journal => entry.body.clone(),
        MovedRecord::Medication => link.medication_name.clone(),
    };
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (server, armed) =
        crate::signed_in_page::change_after_query(&app, "account_avatars", async move || {
            match record {
                MovedRecord::Journal => {
                    let mut moved = entry.clone().into_active_model();
                    moved.health_event_id = Set(second_id);
                    moved.update(&admin).await.unwrap();
                }
                MovedRecord::Medication => {
                    let mut moved = link.clone().into_active_model();
                    moved.health_event_id = Set(second_id);
                    moved.update(&admin).await.unwrap();
                }
            }
        })
        .await;
    let assert_card = |html: &str, event: i64, present: bool| {
        let (_, after) = html.split_once(&format!("id=\"event-{event}\"")).unwrap();
        let (card, _) = after.split_once("</article>").unwrap();
        assert_eq!(card.contains(&expected), present);
    };
    let before = page_html(&server, list, &cookie).await;
    assert_card(&before, first_id, true);
    assert_card(&before, second_id, false);
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(list).add_header("cookie", cookie.as_str()).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains(&expected));
    let refreshed = page_html(&server, list, &cookie).await;
    assert_card(&refreshed, first_id, false);
    assert_card(&refreshed, second_id, true);
    drop(server);
    app.close().await;
}
