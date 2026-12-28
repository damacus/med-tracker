use super::*;
use crate::signed_in_page::{
    ActorChange, PageQueryBudget, assert_actor_change_denied, boot_page_server, change_after_query,
    close_page_server, page_html,
};
use axum::http::{Method, StatusCode, header};
use scraper::{Html, Selector};
use sea_orm::prelude::Decimal;
use std::sync::atomic::Ordering;

fn paths(fixture: &Fixture) -> [String; 6] {
    let base = format!("/households/{}", fixture.household.slug);
    let location = format!("{base}/locations/{}", fixture.location.id);
    let medicine = format!("{base}/medications/{}", fixture.medication.id);
    [
        location.clone(),
        format!("{base}/locations/new"),
        format!("{location}/edit"),
        format!("{base}/medications/new"),
        format!("{medicine}/edit"),
        format!("{medicine}/move"),
    ]
}

fn field(doc: &Html, action: &str, name: &str) -> String {
    let selector = Selector::parse(&format!(
        "form[method=post][action='{action}'] input[name='{name}']"
    ))
    .unwrap();
    doc.select(&selector)
        .next()
        .unwrap_or_else(|| panic!("missing {name} in management form"))
        .attr("value")
        .unwrap()
        .to_owned()
}

fn assert_form(body: &str, action: &str, version: bool) -> Option<String> {
    let doc = Html::parse_document(body);
    assert!(!field(&doc, action, "authenticity_token").is_empty());
    version.then(|| {
        let value = field(&doc, action, "etag");
        assert!(!value.is_empty());
        value
    })
}

#[tokio::test]
async fn six_management_pages_stay_flat_with_more_locations_and_stock() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let routes = paths(fixture);
    let base = format!("/households/{}", fixture.household.slug);
    let actions = [
        format!("{}/destroy", routes[0]),
        format!("{base}/locations"),
        routes[0].clone(),
        format!("{base}/medications/wizard"),
        format!("{base}/medications/{}", fixture.medication.id),
        routes[5].clone(),
    ];
    let mut counts = Vec::new();
    let mut stock = vec![fixture.medication.id];
    let mut locations = vec![fixture.location.id];
    for size in [1, 11] {
        for index in stock.len()..size {
            let item = fixture
                .medication(&format!("Additional {index}"), Decimal::TEN)
                .await;
            locations.push(item.location_id);
            stock.push(item.id);
            let mut item = item.into_active_model();
            item.location_id = Set(fixture.location.id);
            item.update(&fixture.admin).await.unwrap();
        }
        let effects = fixture.effect().await;
        for route in &routes {
            page_html(&server, route, &cookie).await;
        }
        let budget = PageQueryBudget::new();
        let mut versions = Vec::new();
        for (index, route) in routes.iter().enumerate() {
            let body = budget.read(&server, route, &cookie).await;
            versions.push(assert_form(&body, &actions[index], !matches!(index, 1 | 3)));
            let doc = Html::parse_document(&body);
            match index {
                0 => {
                    assert!(body.contains(&fixture.location.name));
                    for id in &stock {
                        assert!(body.contains(&format!(
                            "{base}/medications/{id}?filter_location_id={}",
                            fixture.location.id
                        )));
                    }
                }
                2 => assert_eq!(field(&doc, &actions[index], "name"), fixture.location.name),
                3 | 5 => {
                    let options = Selector::parse("select[name=location_id] option").unwrap();
                    let ids = doc
                        .select(&options)
                        .filter_map(|option| option.attr("value")?.parse::<i64>().ok())
                        .collect::<Vec<_>>();
                    assert_eq!(ids.len(), size);
                    assert!(locations.iter().all(|id| ids.contains(id)));
                }
                4 => assert_eq!(field(&doc, &actions[index], "name"), "Synthetic tablets"),
                _ => {}
            }
        }
        assert_eq!(versions[0], versions[2]);
        assert_eq!(versions[4], versions[5]);
        assert_eq!(fixture.effect().await, effects);
        counts.push(budget.calls(routes.len()));
    }
    close_page_server(boot, server, app).await;
    println!(
        "Location show/new/edit and medication new/edit/move callbacks for 1/11 locations and medicines: {counts:?}"
    );
    assert_eq!(counts[0], counts[1]);
    assert!(counts.iter().flatten().all(|n| *n <= 25), "{counts:?}");
}

#[tokio::test]
async fn members_can_view_locations_and_create_personal_stock_but_not_manage_household_stock() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let other = fixture.foreign_household().await;
    let foreign = other.medication("Foreign item", Decimal::TEN).await;
    let routes = paths(fixture);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let base = format!("/households/{}", fixture.household.slug);
    for url in [
        format!("{base}/locations/{}", foreign.location_id),
        format!("{base}/locations/{}/edit", foreign.location_id),
        format!("{base}/medications/{}/edit", foreign.id),
        format!("{base}/medications/{}/move", foreign.id),
    ] {
        let response = server.get(&url).add_header("cookie", cookie.as_str()).await;
        assert_eq!(response.status_code(), StatusCode::NOT_FOUND);
        assert!(!response.text().contains("Foreign item"));
    }
    fixture.member().await;
    for (index, url) in routes.iter().enumerate() {
        let anonymous = server.get(url).await;
        assert_eq!(anonymous.status_code(), StatusCode::SEE_OTHER);
        assert_eq!(anonymous.header(header::LOCATION), "/login");
        for method in [Method::GET, Method::HEAD] {
            let response = server
                .method(method.clone(), url)
                .add_header("cookie", cookie.as_str())
                .await;
            let allowed = matches!(index, 0 | 3);
            assert_eq!(
                response.status_code(),
                if allowed {
                    StatusCode::OK
                } else {
                    StatusCode::FORBIDDEN
                },
                "{index}"
            );
            assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
            if method == Method::HEAD {
                assert!(response.as_bytes().is_empty());
                continue;
            }
            let body = response.text();
            if index == 0 {
                assert!(body.contains("Synthetic tablets"));
                assert!(!body.contains(&routes[2]));
                assert!(!body.contains(&routes[5]));
            } else if index == 3 {
                assert_form(&body, &format!("{base}/medications/wizard"), false);
                assert!(body.contains(&fixture.location.name));
            } else {
                assert!(!body.contains("Synthetic tablets"));
                assert!(!body.contains(&fixture.location.name));
            }
        }
    }
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn permission_drift_after_actor_lookup_denies_management_pages() {
    for index in 0..6 {
        let app = Application::new_single_connection(None).await;
        let routes = paths(&app.fixture);
        let slug = app.fixture.household.slug.clone();
        assert_actor_change_denied(app, &routes[index], &slug, ActorChange::ChangePermissions)
            .await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn location_show_withholds_stock_when_the_linked_person_is_suspended() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    fixture.member().await;
    let mut item = fixture.medication.clone().into_active_model();
    item.created_by_membership_id = Set(None);
    item.update(&fixture.admin).await.unwrap();
    let mut link = fixture.assignment.clone().into_active_model();
    link.person_id = Set(fixture.minor.id);
    link.update(&fixture.admin).await.unwrap();
    let admin = fixture.admin.clone();
    let subject = fixture.minor_membership.clone();
    let url = &paths(fixture)[0];
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (server, armed) = change_after_query(&app, "FROM \"medications\"", async move || {
        let mut suspended = subject.clone().into_active_model();
        suspended.status = Set("suspended".into());
        suspended.update(&admin).await.unwrap();
    })
    .await;
    assert!(
        page_html(&server, url, &cookie)
            .await
            .contains("Synthetic tablets")
    );
    armed.store(true, Ordering::SeqCst);
    let response = server.get(url).add_header("cookie", cookie.as_str()).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
    assert!(!response.text().contains("Synthetic tablets"));
    assert!(
        !page_html(&server, url, &cookie)
            .await
            .contains("Synthetic tablets")
    );
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn wizard_rechecks_capacity_after_reading_guarded_dose_slots() {
    use med_tracker::models::_entities::people;
    let app = Application::new().await;
    let fixture = &app.fixture;
    let (id, _) = guarded_person(&app).await;
    let person = people::Entity::find_by_id(id)
        .one(&fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let slots = format!("data-person-slots=\"{id}\"");
    let url = &paths(fixture)[3];
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let (server, armed) =
        change_after_query(&app, r#"FROM "person_dose_slots""#, async move || {
            let mut independent = person.clone().into_active_model();
            independent.person_type = Set(0);
            independent.has_capacity = Set(true);
            independent.update(&admin).await.unwrap();
        })
        .await;
    assert!(page_html(&server, url, &cookie).await.contains(&slots));
    armed.store(true, Ordering::SeqCst);
    let pending = server.get(url).add_header("cookie", cookie.as_str()).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        pending.status_code(),
        StatusCode::OK | StatusCode::FORBIDDEN
    ));
    assert!(!pending.text().contains(&slots));
    let refreshed = page_html(&server, url, &cookie).await;
    assert!(refreshed.contains("Synthetic guarded adult"));
    assert!(!refreshed.contains(&slots));
    drop(server);
    app.close().await;
}

async fn deleted_location_is_withheld(suffix: &str) {
    use med_tracker::models::_entities::locations;
    let app = Application::new().await;
    let fixture = &app.fixture;
    let now = chrono::Utc::now().naive_utc();
    let location = locations::ActiveModel {
        household_id: Set(fixture.household.id),
        name: Set("Cabinet pending removal".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await
    .unwrap();
    let url = format!(
        "/households/{}/locations/{}{suffix}",
        fixture.household.slug, location.id
    );
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let id = location.id;
    let (server, armed) = change_after_query(&app, r#"FROM "locations""#, async move || {
        let result = locations::Entity::delete_by_id(id)
            .exec(&admin)
            .await
            .unwrap();
        assert_eq!(result.rows_affected, 1);
    })
    .await;
    assert!(
        page_html(&server, &url, &cookie)
            .await
            .contains(&location.name)
    );
    armed.store(true, Ordering::SeqCst);
    let pending = server.get(&url).add_header("cookie", cookie.as_str()).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        pending.status_code(),
        StatusCode::NOT_FOUND | StatusCode::FORBIDDEN
    ));
    assert!(!pending.text().contains(&location.name));
    assert_eq!(
        server
            .get(&url)
            .add_header("cookie", cookie.as_str())
            .await
            .status_code(),
        StatusCode::NOT_FOUND
    );
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn empty_location_deleted_during_show_is_withheld() {
    deleted_location_is_withheld("").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn empty_location_deleted_during_edit_is_withheld() {
    deleted_location_is_withheld("/edit").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supply_change_preserves_move_access_and_refreshes_the_next_version() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let url = &paths(fixture)[5];
    let admin = fixture.admin.clone();
    let medicine = fixture.medication.clone();
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (server, armed) = change_after_query(&app, "FROM \"medications\"", async move || {
        let mut adjusted = medicine.clone().into_active_model();
        adjusted.current_supply = Set(Some(Decimal::new(9, 0)));
        adjusted.updated_at = Set(medicine.updated_at + chrono::Duration::seconds(1));
        adjusted.update(&admin).await.unwrap();
    })
    .await;
    let original = assert_form(&page_html(&server, url, &cookie).await, url, true);
    armed.store(true, Ordering::SeqCst);
    assert_form(&page_html(&server, url, &cookie).await, url, true);
    assert!(!armed.load(Ordering::SeqCst));
    let latest = page_html(&server, url, &cookie).await;
    assert!(latest.contains("9 tablets"));
    assert_ne!(original, assert_form(&latest, url, true));
    drop(server);
    app.close().await;
}

async fn guarded_person(app: &Application) -> (i64, String) {
    let token = app.token().await;
    let fixture = &app.fixture;
    let created = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/people",
            app.origin, fixture.household.id
        ))
        .bearer_auth(&token)
        .json(&json!({"person":{
            "name":"Synthetic guarded adult", "person_type":"dependent_adult",
            "date_of_birth":"1980-01-01","has_capacity":false,"initial_guardian_declaration":true
        }}))
        .send()
        .await
        .unwrap();
    let id = Application::assert_status(created, 201).await["data"]["id"]
        .as_i64()
        .unwrap();
    (id, token)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn phone_dose_slots_recheck_guardian_access_after_read() {
    use med_tracker::models::_entities::people;
    let app = Application::new().await;
    let (id, token) = guarded_person(&app).await;
    let admin = app.fixture.admin.clone();
    let person = people::Entity::find_by_id(id)
        .one(&admin)
        .await
        .unwrap()
        .unwrap();
    let url = format!(
        "/api/v1/households/{}/people/{id}/dose_slots",
        app.fixture.household.id
    );
    let auth = format!("Bearer {token}");
    let (server, armed) =
        change_after_query(&app, r#"FROM "person_dose_slots""#, async move || {
            let mut independent = person.clone().into_active_model();
            independent.person_type = Set(0);
            independent.has_capacity = Set(true);
            independent.update(&admin).await.unwrap();
        })
        .await;
    let read = || {
        server
            .get(&url)
            .add_header(header::AUTHORIZATION, auth.as_str())
    };
    assert_eq!(read().await.status_code(), StatusCode::OK);
    armed.store(true, Ordering::SeqCst);
    let pending = read().await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(pending.status_code(), StatusCode::FORBIDDEN);
    assert!(!pending.text().contains("breakfast"));
    drop(server);
    app.close().await;
}
