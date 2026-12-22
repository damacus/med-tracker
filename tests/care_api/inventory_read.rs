use super::*;
use crate::signed_in_page::{
    PageQueryBudget, boot_page_server, close_page_server, fixture_browser_session, page_html,
};
use axum::http::{Method, StatusCode, header};
use loco_rs::TestServer;
use scraper::{Html, Selector};
use sea_orm::prelude::Decimal;

#[path = "inventory_read/authority.rs"]
mod authority;

fn routes(fixture: &Fixture) -> [String; 3] {
    let slug = &fixture.household.slug;
    [
        format!("/households/{slug}/medications"),
        format!("/households/{slug}/locations"),
        format!("/profile/households/{slug}/navigation"),
    ]
}

async fn measured(server: &TestServer, url: &str, cookie: &str) -> (String, u64) {
    page_html(server, url, cookie).await;
    let budget = PageQueryBudget::new();
    let body = budget.read(server, url, cookie).await;
    (body, budget.calls(1)[0])
}

fn assert_navigation(body: &str, fixture: &Fixture, manager: bool, selected: Option<i64>) {
    let response: Value = serde_json::from_str(body).unwrap();
    let shell = &response["shell"];
    assert_eq!(shell["slug"], fixture.household.slug);
    assert_eq!(
        shell["active_household_id"],
        serde_json::json!(selected.map(|id| id.to_string()))
    );
    assert_eq!(shell["can_manage_household"], manager);
    assert_eq!(response["links"], shell["links"]);
    assert_eq!(response["label"], shell["shortcut_label"]);
    assert!(!shell["authenticity_token"].as_str().unwrap().is_empty());
    let choices = shell["choices"].as_array().unwrap();
    assert_eq!(
        choices.iter().any(|link| link["id"] == "administration"),
        manager
    );
    for url in &routes(fixture)[..2] {
        assert!(choices.iter().any(|link| link["href"] == url.as_str()));
    }
}

fn assert_list(html: &str, path: &str, section: &str, ids: &[i64]) {
    let document = Html::parse_document(html);
    let current = Selector::parse(
        "body[data-navigation-ready=true] [data-sidebar-navigation] a[aria-current=page]",
    )
    .unwrap();
    assert_eq!(
        document
            .select(&current)
            .map(|link| link.attr("data-section").unwrap())
            .collect::<Vec<_>>(),
        [section]
    );
    let rows = Selector::parse(if section == "inventory" {
        "#medications article a:first-child"
    } else {
        "#main li a"
    })
    .unwrap();
    let links = document
        .select(&rows)
        .map(|link| link.attr("href").unwrap())
        .collect::<Vec<_>>();
    let expected = ids
        .iter()
        .map(|id| format!("{path}/{id}"))
        .collect::<Vec<_>>();
    assert_eq!(links, expected);
}

#[tokio::test]
async fn signed_in_database_calls_stay_flat_as_medications_and_locations_grow() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let [medications, locations, navigation] = routes(fixture);
    let mut medicines = vec![fixture.medication.id];
    let mut cabinets = vec![fixture.location.id];
    let mut calls = Vec::new();
    for size in [1, 31] {
        for index in medicines.len()..size {
            let item = fixture
                .medication(&format!("Tablet {index:02}"), Decimal::TEN)
                .await;
            medicines.push(item.id);
            cabinets.push(item.location_id);
        }
        let (inventory, meds_count) = measured(&server, &medications, &cookie).await;
        assert_list(&inventory, &medications, "inventory", &medicines);
        assert!(inventory.contains(&format!("{medications}/stock-check")));
        assert!(inventory.contains(&format!("{medications}/{}/move", fixture.medication.id)));
        assert!(inventory.contains(&format!("{medications}/{}/edit", fixture.medication.id)));
        assert!(inventory.contains(&format!(
            "{medications}/{}?refill=true",
            fixture.medication.id
        )));
        let (places, locations_count) = measured(&server, &locations, &cookie).await;
        assert_list(&places, &locations, "locations", &cabinets);
        assert!(places.contains(&format!("{locations}/new")));
        let (json, navigation_count) = measured(&server, &navigation, &cookie).await;
        assert_navigation(&json, fixture, true, None);
        calls.push([meds_count, locations_count, navigation_count]);
    }
    close_page_server(boot, server, app).await;
    assert_eq!(
        calls[0], calls[1],
        "medications, locations and navigation for 1 and 31 medicines"
    );
    assert!(
        calls.iter().flatten().all(|count| *count <= 25),
        "medications, locations and navigation exceeded 25 calls (1 and 31 medicines): {calls:?}"
    );
}

#[tokio::test]
async fn filters_and_actions_respect_live_inventory_scope_and_the_visible_category_menu() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let first = fixture.medication("Supplement", Decimal::ZERO).await;
    let second = fixture.medication("Prescription", Decimal::TEN).await;
    let hidden = fixture.medication("Other stock", Decimal::TEN).await;
    for (item, category) in [
        (&first, "supplement"),
        (&second, "prescription"),
        (&hidden, "excluded"),
    ] {
        let mut update = item.clone().into_active_model();
        update.category = Set(Some(category.into()));
        if item.id == hidden.id {
            update.created_by_membership_id = Set(None);
        }
        update.update(&fixture.admin).await.unwrap();
    }
    let [medications, locations, navigation] = routes(fixture);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let admin = page_html(&server, &medications, &cookie).await;
    assert!(admin.contains("Other stock"));
    assert!(admin.contains("excluded"));
    let mut member = fixture.membership.clone().into_active_model();
    member.role = Set("member".into());
    member.permissions_version = Set(fixture.membership.permissions_version + 1);
    member.update(&fixture.admin).await.unwrap();
    let mut calls = Vec::new();
    let filtered = format!(
        "{medications}?location_id={}&category=supplement",
        first.location_id
    );
    for url in [&medications, &filtered] {
        let (html, count) = measured(&server, url, &cookie).await;
        calls.push(count);
        assert!(!html.contains("Other stock"));
        assert!(!html.contains("excluded"));
        assert!(!html.contains("/stock-check"));
        assert!(!html.contains(&format!("{medications}/{}/move", first.id)));
        assert!(!html.contains(&format!("{medications}/{}/edit", first.id)));
        assert!(!html.contains("?refill=true"));
        assert!(html.contains(&format!("{medications}/new")));
        assert!(html.contains("/add-medication?return_to="));
        let document = Html::parse_document(&html);
        let categories = Selector::parse("#inventory-category option").unwrap();
        assert_eq!(
            document
                .select(&categories)
                .map(|option| option.attr("value").unwrap())
                .collect::<Vec<_>>(),
            ["", "prescription", "supplement"]
        );
        if url == &filtered {
            let links = Selector::parse("#medications article a").unwrap();
            assert_eq!(
                document
                    .select(&links)
                    .map(|link| link.attr("href").unwrap())
                    .collect::<Vec<_>>(),
                [format!(
                    "{medications}/{}?filter_location_id={}&filter_category=supplement",
                    first.id, first.location_id
                )]
            );
        } else {
            assert_list(
                &html,
                &medications,
                "inventory",
                &[second.id, first.id, fixture.medication.id],
            );
        }
    }
    let (places, count) = measured(&server, &locations, &cookie).await;
    calls.push(count);
    assert!(!places.contains(&format!("{locations}/new")));
    assert_list(
        &places,
        &locations,
        "locations",
        &[
            fixture.location.id,
            first.location_id,
            second.location_id,
            hidden.location_id,
        ],
    );
    let (json, count) = measured(&server, &navigation, &cookie).await;
    calls.push(count);
    assert_navigation(&json, fixture, false, None);
    close_page_server(boot, server, app).await;
    assert!(
        calls.iter().all(|count| *count <= 25),
        "member inventory, filtered inventory, locations and navigation exceeded 25 calls: {calls:?}"
    );
}

#[tokio::test]
async fn full_get_head_login_and_invalid_filter_keep_their_response_contracts() {
    let app = Application::new().await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for url in routes(&app.fixture) {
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
            assert!(anonymous.as_bytes().is_empty());
        }
    }
    let invalid = format!("{}?location_id=bad", routes(&app.fixture)[0]);
    for response in [
        server.get(&invalid).await,
        server.get(&invalid).add_header("cookie", cookie).await,
    ] {
        assert_eq!(response.status_code(), StatusCode::BAD_REQUEST);
        assert!(!response.text().as_str().contains("Synthetic tablets"));
    }
    close_page_server(boot, server, app).await;
}
