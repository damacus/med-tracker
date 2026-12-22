use super::*;
use crate::signed_in_page::{PageQueryBudget, boot_page_server, close_page_server, page_html};
use axum::http::{Method, StatusCode, header};
use scraper::{Html, Selector};
use sea_orm::prelude::Decimal;

#[path = "search_read/authority.rs"]
mod authority;
#[path = "search_read/native.rs"]
mod native;
#[path = "search_read/transfer.rs"]
mod transfer;

fn routes(fixture: &Fixture) -> [String; 3] {
    let search = format!("/households/{}/search", fixture.household.slug);
    [
        search.clone(),
        format!("{search}.json"),
        format!("{search}/labels.json"),
    ]
}

async fn become_member(fixture: &Fixture) {
    let mut member = fixture.membership.clone().into_active_model();
    member.role = Set("member".into());
    member.permissions_version = Set(fixture.membership.permissions_version + 1);
    member.update(&fixture.admin).await.unwrap();
}

fn assert_links(html: &str, json: &Value, query: &str, expected: &[String]) {
    let document = Html::parse_document(html);
    let input = Selector::parse("body[data-navigation-ready=true] #main #search_q").unwrap();
    assert_eq!(
        document.select(&input).next().unwrap().attr("value"),
        Some(query)
    );
    let links = Selector::parse("#main section a").unwrap();
    let rows = json["results"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| row["path"].as_str().unwrap())
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(
        document
            .select(&links)
            .map(|link| link.attr("href").unwrap())
            .collect::<Vec<_>>(),
        expected
    );
    for (link, row) in document.select(&links).zip(rows) {
        assert_eq!(
            link.text().collect::<Vec<_>>(),
            [
                row["title"].as_str().unwrap(),
                row["subtitle"].as_str().unwrap()
            ]
        );
    }
}

#[tokio::test]
async fn database_calls_stay_flat_as_matches_reach_and_exceed_the_result_limit() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let [search, results, labels] = routes(fixture);
    let html_path = format!("{search}?q=saffron");
    let json_path = format!("{results}?q=saffron");
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for path in [&html_path, &json_path, &labels] {
        page_html(&server, path, &cookie).await;
    }
    let base = format!("/households/{}", fixture.household.slug);
    let mut medicines = Vec::new();
    let mut assignments = Vec::new();
    let mut calls = Vec::new();
    for size in [0, 1, 6, 15] {
        for index in medicines.len()..size {
            let item = fixture
                .medication(&format!("Saffron {index:02}"), Decimal::TEN)
                .await;
            let assignment = fixture
                .personal_assignment(item.id, i32::try_from(index + 1).unwrap())
                .await;
            medicines.push(format!("{base}/medications/{}", item.id));
            assignments.push(format!(
                "{base}/people/{}#person_medication_{}",
                fixture.adult.id, assignment.id
            ));
        }
        let expected = medicines
            .iter()
            .chain(&assignments)
            .take(12)
            .cloned()
            .collect::<Vec<_>>();
        let budget = PageQueryBudget::new();
        let html = budget.read(&server, &html_path, &cookie).await;
        let json = budget.read(&server, &json_path, &cookie).await;
        let translations = budget.read(&server, &labels, &cookie).await;
        assert_links(
            &html,
            &serde_json::from_str(&json).unwrap(),
            "saffron",
            &expected,
        );
        let translations: Value = serde_json::from_str(&translations).unwrap();
        assert_eq!(translations["locale"], "en");
        assert_eq!(translations["labels"]["page_title"], "Search");
        calls.push(budget.calls(3));
    }
    close_page_server(boot, server, app).await;
    assert_eq!(calls[1], calls[2], "one and six assigned medicines");
    assert_eq!(calls[1], calls[3], "one and fifteen assigned medicines");
    println!("Search database calls {calls:?}");
    assert!(
        calls
            .iter()
            .all(|row| row[0] <= 22 && row[1] <= 21 && row[2] <= 16),
        "search HTML, JSON and labels exceeded 22/21/16 calls for 0, 1, 6 and 15 assigned medicines: {calls:?}"
    );
}

#[tokio::test]
async fn record_links_scores_and_visibility_follow_the_current_role() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let schedule = schedule_lifecycle::create_schedule(&app, &app.token().await).await;
    let hidden = fixture.medication("Synthetic other", Decimal::TEN).await;
    let mut stock = hidden.into_active_model();
    stock.created_by_membership_id = Set(None);
    stock.update(&fixture.admin).await.unwrap();
    let [search, results, _] = routes(fixture);
    let base = format!("/households/{}", fixture.household.slug);
    let person = format!("{base}/people/{}", fixture.adult.id);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let mut calls = Vec::new();
    for manager in [true, false] {
        if !manager {
            become_member(fixture).await;
        }
        let hidden_query = format!("{results}?q=other");
        let stock: Value =
            serde_json::from_str(&page_html(&server, &hidden_query, &cookie).await).unwrap();
        assert_eq!(
            stock["results"].as_array().unwrap().len(),
            usize::from(manager)
        );
        let query = "?q=%20tAbLeTs%20";
        let budget = PageQueryBudget::new();
        let html = budget
            .read(&server, &format!("{search}{query}"), &cookie)
            .await;
        let json = budget
            .read(&server, &format!("{results}{query}"), &cookie)
            .await;
        calls.push(budget.calls(2));
        let json: Value = serde_json::from_str(&json).unwrap();
        assert_links(
            &html,
            &json,
            "tAbLeTs",
            &[
                format!("{base}/medications/{}", fixture.medication.id),
                format!("{person}#person_medication_{}", fixture.assignment.id),
                format!("{person}#schedule_{schedule}"),
            ],
        );
        let rows = json["results"].as_array().unwrap();
        assert_eq!(rows[0]["type"], "medication");
        assert_eq!(rows[0]["subtitle"], fixture.location.name);
        assert_eq!(rows[1]["type"], "person_medication");
        assert_eq!(
            rows[1]["subtitle"],
            "Synthetic adult · non-scheduled medication"
        );
        assert_eq!(rows[2]["type"], "schedule");
        assert_eq!(rows[2]["title"], "Synthetic tablets schedule");
        assert!(rows.iter().all(|row| row["score"] == 60));
        let matches = page_html(&server, &format!("{results}?q=adult"), &cookie).await;
        let matches: Value = serde_json::from_str(&matches).unwrap();
        let rows = matches["results"].as_array().unwrap();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0]["type"], "person");
        assert_eq!(rows[0]["path"], person);
        assert_eq!(
            rows[1]["path"],
            format!("{base}/people/{}", fixture.dependent.id)
        );
        assert_eq!(rows[2]["score"], 40);
        assert_eq!(rows[3]["score"], 40);
    }
    close_page_server(boot, server, app).await;
    println!("Search database calls {calls:?}");
    assert!(
        calls.iter().all(|row| row[0] <= 22 && row[1] <= 21),
        "search HTML and JSON exceeded 22/21 calls for manager and member: {calls:?}"
    );
}

#[tokio::test]
async fn blank_html_shows_no_results_while_json_returns_permitted_commands() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let [search, results, _] = routes(fixture);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let mut calls = Vec::new();
    for manager in [true, false] {
        if !manager {
            become_member(fixture).await;
        }
        let mut commands = vec![
            "medications/finder",
            "medications",
            "people",
            "locations",
            "reports",
            "medications/workflow",
        ];
        if manager {
            commands.push("people/new");
        }
        commands.push("medications/workflow?intent=schedule");
        let paths = commands
            .iter()
            .map(|path| format!("/households/{}/{path}", fixture.household.slug))
            .collect::<Vec<_>>();
        let budget = PageQueryBudget::new();
        for query in ["", "?q=%20%20"] {
            let html = budget
                .read(&server, &format!("{search}{query}"), &cookie)
                .await;
            assert!(html.contains("<p>No results</p>"));
            let json = budget
                .read(&server, &format!("{results}{query}"), &cookie)
                .await;
            let json: Value = serde_json::from_str(&json).unwrap();
            let rows = json["results"].as_array().unwrap();
            assert!(
                rows.iter()
                    .all(|row| row["type"] == "command" && row["score"] == 50)
            );
            assert_eq!(
                rows.iter()
                    .map(|row| row["path"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                paths
            );
        }
        calls.push(budget.calls(4));
        let short = page_html(&server, &format!("{results}?q=s"), &cookie).await;
        let short: Value = serde_json::from_str(&short).unwrap();
        let rows = short["results"].as_array().unwrap();
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|row| row["type"] == "command"));
    }
    close_page_server(boot, server, app).await;
    println!("Search database calls {calls:?}");
    assert!(
        calls.iter().flatten().all(|count| *count <= 17),
        "blank HTML and JSON exceeded 17 calls for manager and member: {calls:?}"
    );
}

#[tokio::test]
async fn get_head_locale_login_and_duplicate_query_keep_their_response_contracts() {
    let app = Application::new().await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let [search, results, labels] = routes(&app.fixture);
    for url in [&search, &results, &labels] {
        for method in [Method::GET, Method::HEAD] {
            let response = server
                .method(method.clone(), url)
                .add_header("cookie", cookie.as_str())
                .add_header(header::ACCEPT_LANGUAGE, "es-ES")
                .await;
            assert_eq!(response.status_code(), StatusCode::OK);
            assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
            assert_eq!(response.as_bytes().is_empty(), method == Method::HEAD);
            if method == Method::GET {
                let body = response.text();
                if url == &search {
                    assert!(body.contains("<html lang=\"es\""));
                    assert!(body.contains("<p>Sin resultados</p>"));
                } else {
                    let json: Value = serde_json::from_str(&body).unwrap();
                    if url == &labels {
                        assert_eq!(json["locale"], "es");
                        assert_eq!(json["labels"]["page_title"], "Buscar");
                    } else {
                        assert_eq!(json["results"][0]["title"], "Buscador de medicamentos");
                    }
                }
            }
            let anonymous = server.method(method, url).await;
            assert_eq!(anonymous.status_code(), StatusCode::SEE_OTHER);
            assert_eq!(anonymous.header(header::LOCATION), "/login");
            assert!(anonymous.as_bytes().is_empty());
        }
    }
    for url in [search, results] {
        let invalid = format!("{url}?q=one&q=two");
        for response in [
            server.get(&invalid).await,
            server
                .get(&invalid)
                .add_header("cookie", cookie.as_str())
                .await,
        ] {
            assert_eq!(response.status_code(), StatusCode::BAD_REQUEST);
            assert!(!response.text().as_str().contains("Synthetic tablets"));
        }
    }
    close_page_server(boot, server, app).await;
}
