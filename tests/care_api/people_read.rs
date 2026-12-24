use super::*;
use crate::signed_in_page::{
    PageQueryBudget, boot_page_server, close_page_server, fixture_browser_session, page_html,
};
use axum::http::{Method, StatusCode, header};
use med_tracker::models::entities::person;
use scraper::{Html, Selector};
use sha2::{Digest, Sha256};

#[path = "people_read/authority.rs"]
pub(super) mod authority;

const SECTIONS: [&str; 2] = ["people", "health"];

fn path(fixture: &Fixture, section: &str) -> String {
    let section = if section == "health" {
        "health/choose"
    } else {
        section
    };
    format!("/households/{}/{section}", fixture.household.slug)
}

pub(super) fn membership(household: i64, person: i64) -> household_memberships::ActiveModel {
    let now = chrono::Utc::now().naive_utc();
    household_memberships::ActiveModel {
        household_id: Set(household),
        person_id: Set(person),
        role: Set("member".into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
}

pub(super) async fn add_participants(fixture: &Fixture) -> Vec<i64> {
    let now = chrono::Utc::now().naive_utc();
    let mut ids = person::Entity::insert_many((1..=30).map(|index| person::ActiveModel {
        name: Set(format!("Synthetic participant {index}")),
        person_type: Set(1),
        has_capacity: Set(false),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }))
    .exec_with_returning_keys(&fixture.admin)
    .await
    .unwrap();
    assert_eq!(ids.len(), 30);
    household_memberships::Entity::insert_many(
        ids.iter().map(|&id| membership(fixture.household.id, id)),
    )
    .exec(&fixture.admin)
    .await
    .unwrap();
    ids.sort_unstable();
    ids
}

fn assert_shell(document: &Html, fixture: &Fixture, section: &str) {
    let body = Selector::parse("body[data-navigation-ready=true]").unwrap();
    assert_eq!(
        document
            .select(&body)
            .next()
            .unwrap()
            .attr("data-navigation-household"),
        Some(fixture.household.slug.as_str())
    );
    let current = Selector::parse("[data-sidebar-navigation] a[aria-current=page]").unwrap();
    assert_eq!(
        document
            .select(&current)
            .map(|link| link.attr("data-section").unwrap())
            .collect::<Vec<_>>(),
        [section]
    );
    let actor = Selector::parse("[data-account-name], [data-sidebar-name]").unwrap();
    let names = document
        .select(&actor)
        .map(|name| name.text().collect::<String>())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [fixture.adult.name.as_str(), fixture.adult.name.as_str()]
    );
}

fn assert_rows(document: &Html, fixture: &Fixture, section: &str, ids: &[i64], lang: Option<&str>) {
    assert_shell(document, fixture, section);
    let rows = Selector::parse(if section == "people" {
        "#main [data-person-card] h2 a"
    } else {
        "#main li a[href*='/health?locale=']"
    })
    .unwrap();
    let links = document
        .select(&rows)
        .map(|link| link.attr("href").unwrap())
        .collect::<Vec<_>>();
    let suffix = if section == "health" {
        format!("/health?locale={}", lang.unwrap_or("en"))
    } else {
        lang.map(|lang| format!("?lang={lang}")).unwrap_or_default()
    };
    let expected = ids
        .iter()
        .map(|id| format!("{}/{id}{suffix}", path(fixture, "people")))
        .collect::<Vec<_>>();
    assert_eq!(links, expected);
}

fn assert_people_controls(html: &str, fixture: &Fixture) {
    let document = Html::parse_document(html);
    let count = Selector::parse("#main [data-active-medications]").unwrap();
    let labels = document
        .select(&count)
        .map(|value| value.text().collect::<String>())
        .collect::<Vec<_>>();
    assert_eq!(labels[0], "1 active medication");
    assert_eq!(labels[1], "No active medications");
    assert!(html.contains("3 February 1985"));
    assert!(html.contains(&format!("{}/new", path(fixture, "people"))));
    assert!(html.contains("No active carer is assigned."));
    assert!(!html.contains("/carer_relationships/new"));
    let add = Selector::parse("#main a[href*='/add-medication?person_id=']").unwrap();
    let actions = document
        .select(&add)
        .map(|link| link.attr("href").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        actions,
        [format!(
            "/households/{}/add-medication?person_id={}",
            fixture.household.slug, fixture.adult.id
        )]
    );
}

#[tokio::test]
async fn list_database_calls_stay_flat_with_thirty_more_people_and_under_budget_off_page() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let mut account = fixture.account.clone().into_active_model();
    account.preferences = Set(json!({"gravatar_enabled": true}));
    account.update(&fixture.admin).await.unwrap();
    let digest = hex::encode(Sha256::digest(fixture.account.email.as_bytes()));
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let mut ids = vec![fixture.adult.id, fixture.minor.id, fixture.dependent.id];
    let mut calls = Vec::new();
    for section in SECTIONS {
        page_html(&server, &path(fixture, section), &cookie).await;
    }
    for large in [false, true] {
        if large {
            ids.extend(add_participants(fixture).await);
        }
        for section in SECTIONS {
            let url = format!("{}?per_page=100", path(fixture, section));
            let budget = PageQueryBudget::new();
            let html = budget.read(&server, &url, &cookie).await;
            calls.push(budget.calls(1)[0]);
            assert_rows(&Html::parse_document(&html), fixture, section, &ids, None);
            if section == "people" {
                assert_people_controls(&html, fixture);
            } else {
                assert!(!html.contains("data-person-card"));
                assert!(!html.contains("/add-medication?person_id="));
            }
        }
    }
    for section in SECTIONS {
        let url = format!("{}?page=2&per_page=1&lang=es", path(fixture, section));
        let budget = PageQueryBudget::new();
        let html = budget.read(&server, &url, &cookie).await;
        calls.push(budget.calls(1)[0]);
        assert_rows(
            &Html::parse_document(&html),
            fixture,
            section,
            &ids[1..2],
            Some("es"),
        );
        assert_shell_portrait(&html, &digest);
        assert!(html.contains("?page=1&amp;per_page=1&amp;lang=es"));
        assert!(html.contains("?page=3&amp;per_page=1&amp;lang=es"));
    }

    for section in SECTIONS {
        let url = format!(
            "{}?updated_since=9999-01-01T00:00:00Z",
            path(fixture, section)
        );
        let html = page_html(&server, &url, &cookie).await;
        assert_rows(&Html::parse_document(&html), fixture, section, &[], None);
        assert!(html.contains("No people to show."));
        assert_shell_portrait(&html, &digest);
    }
    close_page_server(boot, server, app).await;
    assert_eq!(
        &calls[..2],
        &calls[2..4],
        "People and Health calls for 3 and 33 people"
    );
    assert!(
        calls.iter().all(|calls| *calls <= 25),
        "People and Health exceeded 25 calls (3, 33, actor off page): {calls:?}"
    );
}

fn assert_shell_portrait(html: &str, digest: &str) {
    let document = Html::parse_document(html);
    let portrait = Selector::parse("[data-sidebar-avatar] img[data-avatar-image]").unwrap();
    let src = document
        .select(&portrait)
        .next()
        .unwrap()
        .attr("src")
        .unwrap();
    assert!(src.contains(digest));
    let main = Selector::parse("#main").unwrap();
    assert!(
        !document
            .select(&main)
            .next()
            .unwrap()
            .html()
            .contains(digest)
    );
}

#[tokio::test]
async fn route_household_takes_precedence_without_switching_the_session() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let selected = fixture.foreign_household().await;
    membership(selected.household.id, fixture.adult.id)
        .insert(&fixture.admin)
        .await
        .unwrap();
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let mut session = fixture_browser_session(&app).await.into_active_model();
    session.active_household_id = Set(Some(selected.household.id));
    session.update(&fixture.admin).await.unwrap();
    let (boot, server) = boot_page_server(&app).await;
    for section in SECTIONS {
        let html = page_html(&server, &path(fixture, section), &cookie).await;
        let document = Html::parse_document(&html);
        assert_rows(
            &document,
            fixture,
            section,
            &[fixture.adult.id, fixture.minor.id, fixture.dependent.id],
            None,
        );
        let forms = Selector::parse("[data-household-options] form").unwrap();
        let input = Selector::parse("input[name=household_id]").unwrap();
        let current = Selector::parse("button[aria-current=true]").unwrap();
        let mut seen = std::collections::HashSet::new();
        for form in document.select(&forms) {
            let id = form
                .select(&input)
                .next()
                .unwrap()
                .attr("value")
                .unwrap()
                .parse::<i64>()
                .unwrap();
            assert_eq!(
                form.select(&current).next().is_some(),
                id == fixture.household.id
            );
            seen.insert(id);
        }
        assert_eq!(seen, [fixture.household.id, selected.household.id].into());
        assert_eq!(
            fixture_browser_session(&app).await.active_household_id,
            Some(selected.household.id)
        );
    }
    selected.close().await;
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn full_get_head_and_validation_preserve_their_response_contracts() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for section in SECTIONS {
        let url = path(fixture, section);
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
        for query in ["page=bad", "per_page=2&per_page=3"] {
            let invalid = format!("{url}?{query}");
            for response in [
                server.get(&invalid).await,
                server
                    .get(&invalid)
                    .add_header("cookie", cookie.as_str())
                    .await,
            ] {
                assert_eq!(response.status_code(), StatusCode::BAD_REQUEST);
                assert!(!response.text().as_str().contains(&fixture.minor.name));
            }
        }
        for query in [
            "page=0",
            "per_page=101",
            "updated_since=invalid",
            "lang=xx",
            "lang=es&lang=en",
        ] {
            let response = server
                .get(&format!("{url}?{query}"))
                .add_header("cookie", cookie.as_str())
                .await;
            assert_eq!(
                response.status_code(),
                StatusCode::UNPROCESSABLE_ENTITY,
                "{query}"
            );
            assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
            assert!(!response.text().as_str().contains(&fixture.minor.name));
        }
    }
    close_page_server(boot, server, app).await;
}
