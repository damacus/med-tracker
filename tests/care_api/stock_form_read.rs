use super::*;
use crate::signed_in_page::{
    ActorChange, PageQueryBudget, assert_actor_change_denied, boot_page_server, change_after_query,
    close_page_server, page_html,
};
use axum::http::{Method, StatusCode};
use med_tracker::models::_entities::dosages as option;
use scraper::{Html, Selector};
use sea_orm::prelude::Decimal;
use std::sync::atomic::Ordering;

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

fn paths(f: &Fixture, id: i64) -> [String; 6] {
    let base = format!("/households/{}/medications", f.household.slug);
    let med = format!("{base}/{}", f.medication.id);
    let list = format!("{med}/dosage_options");
    [
        format!("{base}/stock-check"),
        format!("{med}/stock/adjust"),
        format!("{med}/order"),
        list.clone(),
        format!("{list}/new"),
        format!("{list}/{id}/edit"),
    ]
}

fn assert_content(body: &str, index: usize, count: usize, option_id: i64) {
    assert!(body.contains("Synthetic tablets"));
    let document = Html::parse_document(body);
    let has = |selector: &str| {
        document
            .select(&Selector::parse(selector).unwrap())
            .next()
            .is_some()
    };
    assert!(has("main input[name=authenticity_token]:not([value=''])"));
    match index {
        0 => assert!(has(&format!("input[name=snapshot_option_{option_id}]"))),
        1 => assert!(has("input[name=new_quantity]")),
        2 => assert!(has("input[name=supplier]")),
        3 => assert_eq!(
            document
                .select(&Selector::parse("article a[href$='/edit']").unwrap())
                .count(),
            count
        ),
        4 => assert!(has("input[name=etag][value='']")),
        5 => assert!(body.contains("Measured option 1")),
        _ => unreachable!(),
    }
    if matches!(index, 1 | 5) {
        assert!(has("input[name=etag]:not([value=''])"));
    }
}

#[tokio::test]
async fn full_requests_stay_flat_with_more_medicines_and_options() {
    let app = Application::new().await;
    let f = &app.fixture;
    let option = seed(f, 1).await;
    let routes = paths(f, option.id);
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let mut calls = Vec::new();
    for count in [1, 10] {
        for i in 2..=count {
            seed(f, i).await;
            f.medication(&format!("Other stock {i}"), Decimal::TEN)
                .await;
        }
        let effects = f.effect().await;
        let mut row = Vec::new();
        for (i, path) in routes.iter().enumerate() {
            page_html(&server, path, &cookie).await;
            let budget = PageQueryBudget::new();
            let body = budget.read(&server, path, &cookie).await;
            assert_content(&body, i, usize::try_from(count).unwrap(), option.id);
            row.push(budget.calls(1)[0]);
        }
        assert_eq!(f.effect().await, effects);
        calls.push(row);
    }
    close_page_server(boot, server, app).await;
    println!("Stock check, adjustment, order, dosage list/new/edit for 1/10 options: {calls:?}");
    assert_eq!(calls[0], calls[1]);
    assert!(calls.iter().flatten().all(|n| *n <= 25), "{calls:?}");
}

#[tokio::test]
async fn forms_preserve_head_and_distinguish_view_from_management() {
    let app = Application::new().await;
    let f = &app.fixture;
    let option = seed(f, 1).await;
    let routes = paths(f, option.id);
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for path in &routes {
        let response = server
            .method(Method::HEAD, path)
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(response.status_code(), StatusCode::OK);
        assert!(response.text().is_empty());
    }
    let foreign = f.medication("Other parent", Decimal::TEN).await;
    let mismatch = routes[5].replace(
        &format!("/{}/dosage_options", f.medication.id),
        &format!("/{}/dosage_options", foreign.id),
    );
    let denied = server
        .get(&mismatch)
        .add_header("cookie", cookie.as_str())
        .await;
    assert_eq!(denied.status_code(), StatusCode::NOT_FOUND);
    let other = f.foreign_household().await;
    let foreign_med = other.medication("Foreign stock", Decimal::TEN).await;
    let mut hidden = f
        .medication("Private stock", Decimal::TEN)
        .await
        .into_active_model();
    hidden.created_by_membership_id = Set(None);
    let hidden = hidden.update(&f.admin).await.unwrap();
    f.member().await;
    for item in [&foreign_med, &hidden] {
        let order = format!(
            "/households/{}/medications/{}/order",
            f.household.slug, item.id
        );
        let denied = server
            .get(&order)
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(denied.status_code(), StatusCode::NOT_FOUND);
        assert!(!denied.text().contains("Foreign stock"));
        assert!(!denied.text().contains("Private stock"));
    }
    for (i, path) in routes.iter().enumerate() {
        let response = server.get(path).add_header("cookie", cookie.as_str()).await;
        if i == 2 {
            assert_eq!(response.status_code(), StatusCode::OK);
            assert!(response.text().contains("Synthetic tablets"));
        } else {
            assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
            assert!(!response.text().contains("Synthetic tablets"));
        }
    }
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn live_permission_change_denies_pending_forms() {
    for i in 0..6 {
        let app = Application::new_single_connection(None).await;
        let option = seed(&app.fixture, 1).await;
        let url = &paths(&app.fixture, option.id)[i];
        assert_actor_change_denied(
            app,
            url,
            "Synthetic tablets",
            ActorChange::ChangePermissions,
        )
        .await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn moving_a_dosage_to_another_parent_invalidates_the_pending_form() {
    for i in [0, 3, 5] {
        let app = Application::new().await;
        let f = &app.fixture;
        let option = seed(f, 1).await;
        let replacement = f.medication("Replacement", Decimal::TEN).await;
        let url = &paths(f, option.id)[i];
        let cookie = platform::fixture_session(&app, f.account.id).await;
        let admin = f.admin.clone();
        let (server, armed) = change_after_query(&app, r#"FROM "dosages""#, async move || {
            let mut row = option.clone().into_active_model();
            row.medication_id = Set(replacement.id);
            row.update(&admin).await.unwrap();
        })
        .await;
        page_html(&server, url, &cookie).await;
        armed.store(true, Ordering::SeqCst);
        let response = server.get(url).add_header("cookie", cookie.as_str()).await;
        assert!(!armed.load(Ordering::SeqCst));
        assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
        assert!(!response.text().contains("Measured option 1"));
        drop(server);
        app.close().await;
    }
}
