use super::*;
use crate::signed_in_page::{PageQueryBudget, boot_page_server, close_page_server};
use axum::http::{StatusCode, header};
use med_tracker::models::_entities::api_change_events;
use scraper::{Html, Selector};

async fn stock_events(f: &Fixture) -> (u64, u64) {
    let audits = versions::Entity::find()
        .filter(versions::Column::HouseholdId.eq(f.household.id))
        .filter(versions::Column::ItemType.eq("Medication"))
        .filter(versions::Column::ItemId.eq(f.medication.id))
        .filter(versions::Column::Event.starts_with("adjust inventory"))
        .count(&f.admin)
        .await
        .unwrap();
    let changes = api_change_events::Entity::find()
        .filter(api_change_events::Column::HouseholdId.eq(f.household.id))
        .filter(api_change_events::Column::RecordType.eq("Medication"))
        .filter(api_change_events::Column::RecordId.eq(f.medication.id))
        .filter(api_change_events::Column::Action.eq("update"))
        .count(&f.admin)
        .await
        .unwrap();
    (audits, changes)
}

#[tokio::test]
async fn adjustment_and_stale_form_have_one_committed_effect() {
    let app = Application::new().await;
    let f = &app.fixture;
    let detail = format!(
        "/households/{}/medications/{}",
        f.household.slug, f.medication.id
    );
    let path = format!("{detail}/stock/adjust");
    let session = platform::fixture_session(&app, f.account.id).await;
    let public = app.context.config.server.full_url();
    let origin = url::Url::parse(&public).unwrap();
    let host = &origin[url::Position::BeforeHost..url::Position::AfterPort];
    let (boot, server) = boot_page_server(&app).await;
    let page = server
        .get(&path)
        .add_header(header::HOST, host)
        .add_header(header::COOKIE, session.as_str())
        .await;
    assert_eq!(page.status_code(), StatusCode::OK);
    let cookies = format!(
        "{session}; medtracker_csrf={}",
        page.cookie("medtracker_csrf").value()
    );
    let field = |document: &Html, name: &str| {
        document
            .select(&Selector::parse(&format!("main input[name={name}]")).unwrap())
            .next()
            .unwrap()
            .attr("value")
            .unwrap()
            .to_owned()
    };
    let document = Html::parse_document(&page.text());
    let csrf = field(&document, "authenticity_token");
    let etag = field(&document, "etag");
    assert!(!etag.is_empty());
    let before = stock_events(f).await;
    let budget = PageQueryBudget::new();
    for quantity in ["8", "7"] {
        let response = budget
            .measure(async {
                server
                    .post(&path)
                    .add_header("sec-fetch-site", "same-origin")
                    .add_header(header::COOKIE, cookies.as_str())
                    .add_header(header::HOST, host)
                    .add_header(header::ORIGIN, public.trim_end_matches('/'))
                    .form(&[
                        ("authenticity_token", csrf.as_str()),
                        ("presentation", "stock"),
                        ("etag", etag.as_str()),
                        ("new_quantity", quantity),
                        ("reason", "Synthetic count"),
                    ])
                    .await
            })
            .await;
        if quantity == "8" {
            assert_eq!(response.status_code(), StatusCode::SEE_OTHER);
            assert_eq!(response.header(header::LOCATION), detail);
        } else {
            assert_eq!(response.status_code(), StatusCode::CONFLICT);
            let body = response.text();
            assert!(body.contains("Stock changed while this form was open"));
            let conflict = Html::parse_document(&body);
            let navigation = Selector::parse("body[data-navigation-ready=true]").unwrap();
            assert_eq!(
                conflict
                    .select(&navigation)
                    .next()
                    .unwrap()
                    .attr("data-navigation-household"),
                Some(f.household.slug.as_str())
            );
            assert_eq!(field(&conflict, "etag"), etag);
            assert_eq!(field(&conflict, "new_quantity"), quantity);
        }
        assert_eq!(f.effect().await.1, "8.00");
        assert_eq!(stock_events(f).await, (before.0 + 1, before.1 + 1));
    }
    let calls = budget.calls(2);
    close_page_server(boot, server, app).await;
    println!("Stock adjustment POST success and stale calls {calls:?}");
    assert!(calls[0] <= 117 && calls[1] <= 133, "{calls:?}");
}
