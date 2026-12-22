use super::*;
use crate::signed_in_page::{
    ActorChange, PageQueryBudget, SessionWait, assert_actor_change_denied,
    assert_session_change_denied, boot_page_server, change_after_query, close_page_server,
    page_html, wait_for_share,
};
use axum::http::{Method, StatusCode, header};
use scraper::{Html, Selector};
use sea_orm::{
    TransactionTrait,
    prelude::Decimal,
    sea_query::{Expr, ExprTrait, Func, Query},
};
use sha2::{Digest, Sha256};
use std::sync::atomic::Ordering;

#[path = "detail_read/clinical.rs"]
mod clinical;

fn path(fixture: &Fixture, person: i64) -> String {
    format!("/households/{}/people/{person}", fixture.household.slug)
}

fn assert_self_detail(html: &str, fixture: &Fixture, ids: &[i64]) {
    let document = Html::parse_document(html);
    let navigation = Selector::parse("body[data-navigation-ready=true]").unwrap();
    assert_eq!(
        document
            .select(&navigation)
            .next()
            .unwrap()
            .attr("data-navigation-household"),
        Some(fixture.household.slug.as_str())
    );
    let url = path(fixture, fixture.adult.id);
    assert!(html.contains(&fixture.adult.name));
    assert!(html.contains("3 February 1985"));
    assert!(html.contains(&format!("{url}/edit\"")));
    assert!(html.contains("/profile#profile-avatar"));
    assert!(!html.contains("avatar_form_token"));
    assert!(!html.contains(&format!("{url}/carer_relationships")));
    assert!(html.contains("Synthetic tablets"));
    assert!(html.contains("2 tablets"));
    assert!(html.contains("10 tablets in stock"));
    let cards = Selector::parse("#main article[id^=person_medication_]").unwrap();
    assert_eq!(document.select(&cards).count(), ids.len());
    for id in ids {
        let source = format!("{url}/treatments/assignments/{id}");
        assert!(html.contains(&format!("{source}/doses\"")));
        assert!(html.contains(&format!("{source}/edit\"")));
        assert!(html.contains(&format!(
            "record_source_type=person_medication&record_source_id={id}&record_person_id={}",
            fixture.adult.id
        )));
    }
}

#[tokio::test]
async fn person_detail_database_calls_stay_flat_for_one_and_ten_assignments() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let url = path(fixture, fixture.adult.id);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    page_html(&server, &url, &cookie).await;
    let budget = PageQueryBudget::new();
    let mut ids = vec![fixture.assignment.id];
    let one = budget.read(&server, &url, &cookie).await;
    assert_self_detail(&one, fixture, &ids);
    for position in 1..10 {
        let medicine = fixture
            .medication(
                &format!("Synthetic medicine {position}"),
                Decimal::new(20, 0),
            )
            .await;
        ids.push(fixture.personal_assignment(medicine.id, position).await.id);
    }
    let ten = budget.read(&server, &url, &cookie).await;
    assert_self_detail(&ten, fixture, &ids);
    let calls = budget.calls(2);
    println!("Signed-in person detail assignments database calls {calls:?}");
    close_page_server(boot, server, app).await;
    assert_eq!(
        calls[0], calls[1],
        "one and ten assignment calls: {calls:?}"
    );
    assert!(
        calls[0] <= 25,
        "person detail exceeded 25 calls for one and ten assignments: {calls:?}"
    );
}

#[tokio::test]
async fn person_detail_preserves_head_language_and_household_boundaries() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let url = path(fixture, fixture.adult.id);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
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
    let portable = format!(
        "/households/{}/people/{}?lang=es",
        fixture.household.slug, fixture.adult.portable_id
    );
    let translated = page_html(&server, &portable, &cookie).await;
    assert!(translated.contains(&format!("{url}/edit?lang=es")));
    assert!(translated.contains(&format!("{url}/conditions?locale=es")));
    let other = fixture.foreign_household().await;
    for (target, status) in [
        (format!("{url}?lang=xx"), StatusCode::UNPROCESSABLE_ENTITY),
        (
            format!("{url}?lang=en&lang=es"),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            path(fixture, other.account.person_id),
            StatusCode::NOT_FOUND,
        ),
        (
            format!(
                "/households/{}/people/{}",
                other.household.slug, other.account.person_id
            ),
            StatusCode::FORBIDDEN,
        ),
    ] {
        let denied = server
            .get(&target)
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(denied.status_code(), status, "{target}");
        assert!(!denied.text().as_str().contains("Synthetic tablets"));
        assert!(!denied.text().as_str().contains("person-overview-heading"));
    }
    other.close().await;
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn household_management_alone_cannot_edit_a_minor_or_forge_a_carer_notice() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let url = path(fixture, fixture.minor.id);
    let mut assignment = fixture.assignment.clone().into_active_model();
    assignment.person_id = Set(fixture.minor.id);
    assignment.update(&fixture.admin).await.unwrap();
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let html = page_html(&server, &format!("{url}?care_notice=created"), &cookie).await;
    assert!(html.contains(&fixture.minor.name));
    assert!(html.contains("No active carer is assigned."));
    assert!(html.contains(&format!("{url}/carer_relationships\"")));
    assert!(html.contains("/admin/carer_relationships"));
    assert!(html.contains("Synthetic tablets"));
    assert!(html.contains(&format!("record_person_id={}", fixture.minor.id)));
    assert!(!html.contains("Parent or carer assigned."));
    assert!(!html.contains("/carer_relationships/new"));
    assert!(!html.contains(&format!("{url}/edit\"")));
    assert!(!html.contains(&format!(
        "{url}/treatments/assignments/{}/edit",
        fixture.assignment.id
    )));
    assert!(!html.contains("avatar_form_token"));
    assert!(!html.contains("/profile#profile-avatar"));
    assert!(!html.contains(&format!("/profile/care-history/{}", fixture.minor.id)));
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn guardian_withdrawal_during_read_removes_edit_history_and_avatar_authority() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let created = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/people",
            app.origin, fixture.household.id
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
    let child = Application::assert_status(created, 201).await["data"]["id"]
        .as_i64()
        .unwrap();
    let url = path(fixture, child);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let edit = format!("{url}/edit\"");
    let history = format!("/profile/care-history/{child}");
    let initial = page_html(&server, &url, &cookie).await;
    assert!(initial.contains(&edit));
    assert!(initial.contains(&history));
    assert!(!platform::hidden_field(&initial, "avatar_form_token").is_empty());
    assert!(!initial.contains("/profile#profile-avatar"));

    let held = fixture.admin.begin().await.unwrap();
    let update = Query::update()
        .table("guardian_declarations")
        .value("withdrawn_at", Expr::expr(Func::cust("clock_timestamp")))
        .value("revision", 2)
        .and_where(Expr::col("subject_person_id").eq(child))
        .and_where(Expr::col("guardian_person_id").eq(fixture.adult.id))
        .and_where(Expr::col("withdrawn_at").is_null())
        .to_owned();
    let result = held
        .execute_raw(held.get_database_backend().build(&update))
        .await
        .unwrap();
    assert_eq!(result.rows_affected(), 1);
    let withdraw = async {
        wait_for_share(&fixture.admin, &held, "%guardian_declarations%FOR SHARE%").await;
        held.commit().await.unwrap();
    };
    let (changed, ()) = tokio::join!(page_html(&server, &url, &cookie), withdraw);
    assert!(changed.contains("Synthetic guarded child"));
    assert!(!changed.contains(&edit));
    assert!(!changed.contains(&history));
    assert!(!changed.contains("avatar_form_token"));
    close_page_server(boot, server, app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn person_detail_denies_suspension_after_loading_portraits() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let url = path(fixture, fixture.minor.id);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let participant = fixture.minor_membership.clone();
    let (server, armed) = change_after_query(&app, "account_avatars", async move || {
        let mut suspended = participant.clone().into_active_model();
        suspended.status = Set("suspended".into());
        suspended.update(&admin).await.unwrap();
    })
    .await;
    let initial = page_html(&server, &url, &cookie).await;
    assert!(initial.as_str().contains(&fixture.minor.name));
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(&url).add_header("cookie", cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        denied.status_code(),
        StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
    ));
    assert!(!denied.text().as_str().contains(&fixture.minor.name));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn person_detail_rechecks_the_depicted_adults_gravatar_opt_out() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let subject = fixture.foreign_household().await;
    let admin = fixture.admin.clone();
    let now = chrono::Utc::now().naive_utc();
    household_memberships::ActiveModel {
        household_id: Set(fixture.household.id),
        person_id: Set(subject.account.person_id),
        role: Set("member".into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&admin)
    .await
    .unwrap();
    let url = path(fixture, subject.account.person_id);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let digest = hex::encode(Sha256::digest(subject.account.email.as_bytes()));
    let mut account = subject.account.clone().into_active_model();
    account.preferences = Set(json!({"gravatar_enabled": true}));
    let opted_in = account.update(&admin).await.unwrap();
    let (server, armed) = change_after_query(&app, "account_avatars", async move || {
        let mut account = opted_in.clone().into_active_model();
        account.preferences = Set(json!({"gravatar_enabled": false}));
        account.update(&admin).await.unwrap();
    })
    .await;
    let initial = page_html(&server, &url, &cookie).await;
    let image = Selector::parse("#main img[data-avatar-image]").unwrap();
    assert!(
        Html::parse_document(&initial)
            .select(&image)
            .any(|img| img.attr("src").is_some_and(|src| src.contains(&digest)))
    );
    armed.store(true, Ordering::SeqCst);
    let changed = page_html(&server, &url, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(!changed.as_str().contains(&digest));
    assert!(changed.contains(&format!("{url}/conditions")));
    drop(server);
    subject.close().await;
    app.close().await;
}

#[tokio::test]
async fn person_detail_rechecks_permission_version_and_session_after_actor_lookup() {
    for change in [ActorChange::ChangePermissions, ActorChange::RevokeSession] {
        let app = Application::new_single_connection(None).await;
        let url = path(&app.fixture, app.fixture.adult.id);
        assert_actor_change_denied(app, &url, "Synthetic tablets", change).await;
    }
}

#[tokio::test]
async fn person_detail_denies_expiry_lockout_and_deactivation_during_session_wait() {
    for change in [
        SessionWait::Expiry,
        SessionWait::Lockout,
        SessionWait::Deactivation,
    ] {
        let app = Application::new().await;
        let url = path(&app.fixture, app.fixture.adult.id);
        assert_session_change_denied(app, &url, "Synthetic tablets", change).await;
    }
}
