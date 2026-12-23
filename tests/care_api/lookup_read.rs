use super::*;
use crate::signed_in_page::{
    ActorChange, PageQueryBudget, assert_actor_change_denied, boot_page_server, change_after_query,
    close_page_server, page_html,
};
use axum::http::{StatusCode, header};
use sea_orm::prelude::Decimal;
use std::sync::atomic::Ordering;

fn paths(fixture: &Fixture) -> [String; 6] {
    let base = format!("/households/{}", fixture.household.slug);
    [
        format!("{base}/medications/finder"),
        format!("{base}/medication-finder"),
        format!("{base}/medications/workflow"),
        format!("{base}/add-medication?intent=schedule"),
        format!("{base}/medications/lookup?q=5057753926137"),
        format!(
            "{base}/medications/{}/doses/preview?source_type=person_medication&source_id={}&taken_at=2025-02-01T12%3A00",
            fixture.medication.id, fixture.assignment.id
        ),
    ]
}

async fn local_app() -> Application {
    let app = Application::new_configured(None, |settings| {
        settings["open_food_facts"] = json!({"enabled":false});
    })
    .await;
    let mut row = app.fixture.medication.clone().into_active_model();
    row.barcode = Set(Some("5057753926137".into()));
    row.update(&app.fixture.admin).await.unwrap();
    app
}

#[tokio::test]
async fn finder_workflow_local_barcode_and_preview_have_flat_request_budgets() {
    let app = local_app().await;
    let fixture = &app.fixture;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let paths = paths(fixture);
    let (boot, server) = boot_page_server(&app).await;
    let mut counts = Vec::new();
    for count in [0, 12] {
        for i in 0..count {
            fixture
                .medication(&format!("Unrelated stock {i}"), Decimal::TEN)
                .await;
        }
        let effects = fixture.effect().await;
        let budget = PageQueryBudget::new();
        for (index, url) in paths.iter().enumerate() {
            let body = budget.read(&server, url, &cookie).await;
            match index {
                0 | 1 => assert!(body.contains("data-medication-finder")),
                2 | 3 => {
                    let kind = if index == 2 {
                        "assignments"
                    } else {
                        "schedules"
                    };
                    assert!(body.contains(&format!(
                        "/people/{}/treatments/{kind}/new",
                        fixture.adult.id
                    )));
                }
                4 => {
                    let found: Value = serde_json::from_str(&body).unwrap();
                    assert_eq!(found["permissions"]["can_create"], true);
                    assert!(body.contains("Synthetic tablets"));
                    assert!(!body.contains("Unrelated stock"));
                }
                _ => {
                    let preview: Value = serde_json::from_str(&body).unwrap();
                    assert_eq!(preview["available"], true);
                    assert_eq!(
                        preview["unit"].as_str(),
                        fixture.assignment.dose_unit.as_deref()
                    );
                }
            }
        }
        counts.push(budget.calls(paths.len()));
        assert_eq!(fixture.effect().await, effects);
    }
    println!("Finder, alias, workflow, alias, local barcode and preview calls {counts:?}");
    assert_eq!(counts[0], counts[1]);
    assert!(counts.iter().flatten().all(|calls| *calls <= 25));
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn permission_change_during_admission_blocks_the_chooser_and_finder() {
    for (index, marker) in [
        (0, "data-medication-finder"),
        (2, "/treatments/assignments/new"),
    ] {
        let app = Application::new_single_connection(None).await;
        let path = paths(&app.fixture)[index].clone();
        assert_actor_change_denied(app, &path, marker, ActorChange::ChangePermissions).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn losing_household_authority_after_lookup_withholds_stock() {
    let app = local_app().await;
    let fixture = &app.fixture;
    let url = &paths(fixture)[4];
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let original = fixture.membership.clone();
    let (server, armed) = change_after_query(
        &app,
        r#"ORDER BY "medications"."name" ASC"#,
        async move || {
            let mut membership = original.clone().into_active_model();
            membership.permissions_version = Set(original.permissions_version + 1);
            membership.update(&admin).await.unwrap();
        },
    )
    .await;
    assert!(
        page_html(&server, url, &cookie)
            .await
            .contains("Synthetic tablets")
    );
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(url).add_header(header::COOKIE, cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains("Synthetic tablets"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_withholds_an_assignment_relinked_during_the_read() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let replacement = fixture.medication("Replacement", Decimal::TEN).await;
    let url = &paths(fixture)[5];
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let original = fixture.assignment.clone();
    let (server, armed) =
        change_after_query(&app, r#""person_medications"."id" = $"#, async move || {
            let mut changed = original.clone().into_active_model();
            changed.medication_id = Set(replacement.id);
            changed.update(&admin).await.unwrap();
        })
        .await;
    assert!(page_html(&server, url, &cookie).await.contains("available"));
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(url).add_header(header::COOKIE, cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains("available"));
    drop(server);
    app.close().await;
}

#[tokio::test]
async fn portable_preview_requires_an_offset_for_the_repeated_london_hour() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let mut actor = fixture.account.clone().into_active_model();
    actor.preferences = Set(json!({"time_zone":"Europe/London"}));
    actor.update(&fixture.admin).await.unwrap();
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let url = format!(
        "/households/{}/medications/{}/doses/preview?source_type=person_medication&source_id={}&taken_at=2025-10-26T01%3A30",
        fixture.household.slug, fixture.medication.portable_id, fixture.assignment.portable_id
    );
    let before = fixture.effect().await;
    let unresolved: Value = serde_json::from_str(&page_html(&server, &url, &cookie).await).unwrap();
    assert_eq!(
        unresolved,
        json!({"available":false,"offsets":["+01:00","+00:00"]})
    );
    for offset in ["%2B01%3A00", "%2B00%3A00"] {
        let path = format!("{url}&taken_at_offset={offset}");
        let resolved: Value =
            serde_json::from_str(&page_html(&server, &path, &cookie).await).unwrap();
        assert_eq!(resolved["available"], true);
        assert_eq!(
            resolved["unit"].as_str(),
            fixture.assignment.dose_unit.as_deref()
        );
    }
    assert_eq!(fixture.effect().await, before);
    close_page_server(boot, server, app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_withholds_a_canonical_revision_changed_after_projection() {
    use med_tracker::models::_entities::{person_schedules, schedules};
    let app = Application::new().await;
    let fixture = &app.fixture;
    let id = crate::schedule_lifecycle::create_schedule(&app, &app.token().await).await;
    let schedule = schedules::Entity::find_by_id(id)
        .one(&fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let plan = person_schedules::Entity::find_by_id(schedule.person_schedule_id.unwrap())
        .one(&fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let url = format!(
        "/households/{}/medications/{}/doses/preview?source_type=schedule&source_id={}&taken_at=2026-02-01T12%3A00",
        fixture.household.slug, fixture.medication.id, schedule.portable_id
    );
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let (server, armed) = change_after_query(
        &app,
        r#"LEFT JOIN "shared_schedule_states""#,
        async move || {
            let mut changed = plan.clone().into_active_model();
            changed.clinical_revision = Set(plan.clinical_revision + 1);
            changed.update(&admin).await.unwrap();
        },
    )
    .await;
    let preview: Value = serde_json::from_str(&page_html(&server, &url, &cookie).await).unwrap();
    assert_eq!(preview["available"], true);
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(&url).add_header(header::COOKIE, cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains("amount"));
    drop(server);
    app.close().await;
}

async fn guarded_child(app: &Application) -> i64 {
    let response = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/people",
            app.origin, app.fixture.household.id
        ))
        .bearer_auth(app.token().await)
        .json(&json!({"person": {
            "name": "Synthetic guarded child", "person_type": "minor",
            "date_of_birth": "2020-01-01", "has_capacity": false,
            "initial_guardian_declaration": true
        }}))
        .send()
        .await
        .unwrap();
    Application::assert_status(response, 201).await["data"]["id"]
        .as_i64()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chooser_rechecks_capacity_and_active_guardian_links_before_display() {
    use med_tracker::models::_entities::{carer_relationships as link, people};
    use sea_orm::sea_query::Expr;
    for capacity_change in [true, false] {
        let app = Application::new().await;
        let fixture = &app.fixture;
        let child = guarded_child(&app).await;
        let path = &paths(fixture)[2];
        let cookie = platform::fixture_session(&app, fixture.account.id).await;
        let admin = fixture.admin.clone();
        let household = fixture.household.id;
        let adult = fixture.adult.id;
        let (server, armed) = change_after_query(&app, "account_avatars", async move || {
            let result = if capacity_change {
                people::Entity::update_many()
                    .col_expr(people::Column::HasCapacity, Expr::val(true))
                    .filter(people::Column::Id.eq(child))
                    .exec(&admin)
                    .await
                    .unwrap()
            } else {
                link::Entity::update_many()
                    .col_expr(link::Column::Active, Expr::val(false))
                    .filter(link::Column::HouseholdId.eq(household))
                    .filter(link::Column::CarerId.eq(adult))
                    .filter(link::Column::PatientId.eq(child))
                    .filter(link::Column::Active.eq(true))
                    .exec(&admin)
                    .await
                    .unwrap()
            };
            assert_eq!(result.rows_affected, 1);
        })
        .await;
        let action = format!("/people/{child}/treatments/assignments/new");
        assert!(page_html(&server, path, &cookie).await.contains(&action));
        armed.store(true, Ordering::SeqCst);
        let changed = server
            .get(path)
            .add_header(header::COOKIE, cookie.as_str())
            .await;
        assert!(!armed.load(Ordering::SeqCst));
        assert_eq!(
            changed.status_code(),
            if capacity_change {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::OK
            }
        );
        assert!(!changed.text().contains(&action));
        assert!(!changed.text().contains("Synthetic guarded child"));
        let current = page_html(&server, path, &cookie).await;
        assert!(!current.contains(&action));
        assert!(current.contains(&format!("/people/{adult}/treatments/assignments/new")));
        drop(server);
        app.close().await;
    }
}
