use super::*;
use crate::signed_in_page::{PageQueryBudget, boot_page_server, close_page_server, page_html};
use axum::http::{StatusCode, header};
use loco_rs::TestServer;

const DECLARATIONS: &str = "/profile/guardian-declarations";
const SHARING: &str = "/profile/care-sharing";
const CHILD: &str = "Synthetic approved dependent";
const PRIVATE_NOTE: &str = "Synthetic protected canonical narrative";

async fn revoked_while_reading(
    app: &Application,
    path: &str,
    membership: &household_memberships::Model,
    account: i64,
    query: &'static str,
    marker: &str,
) {
    use std::sync::atomic::Ordering;
    let cookie = platform::fixture_session(app, account).await;
    let member = membership.clone();
    let admin = app.fixture.admin.clone();
    let (server, armed) = crate::signed_in_page::change_after_query(app, query, async move || {
        let mut row = member.clone().into_active_model();
        row.status = Set("revoked".into());
        row.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
        row.permissions_version = Set(member.permissions_version + 1);
        row.update(&admin).await.unwrap();
    })
    .await;
    assert!(page_html(&server, path, &cookie).await.contains(marker));
    armed.store(true, Ordering::SeqCst);
    let response = server
        .get(path)
        .add_header(header::COOKIE, cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst), "{path}");
    assert_eq!(response.status_code(), StatusCode::FORBIDDEN, "{path}");
    assert!(!response.text().contains(marker));
    assert!(!response.text().contains("snapshot_token"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn declaration_navigation_rechecks_membership_after_read() {
    let app = sharing_app().await;
    seed_origin(&app, None).await;
    let f = &app.fixture;
    revoked_while_reading(
        &app,
        DECLARATIONS,
        &f.membership,
        f.account.id,
        "SELECT d.* FROM public.guardian_declarations d",
        CHILD,
    )
    .await;
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sharing_navigation_rechecks_membership_after_read() {
    let app = sharing_app().await;
    guardian_origin_with_acceptance(&app, true).await;
    let f = &app.fixture;
    revoked_while_reading(
        &app,
        SHARING,
        &f.membership,
        f.account.id,
        r#"FROM "person_household_approvals""#,
        CHILD,
    )
    .await;
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shared_plans_recheck_management_after_read() {
    let app = sharing_app().await;
    let (care, _) = guardian_origin_with_acceptance(&app, true).await;
    let path = format!("/households/{}/admin/shared-plans", care.household.slug);
    revoked_while_reading(
        &app,
        &path,
        &care.membership,
        care.manager.id,
        r#"FROM "locations""#,
        &care.plan,
    )
    .await;
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn recovery_detail_rechecks_management_after_snapshot() {
    recovery_after_departure(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn recovery_detail_rechecks_child_participation_after_snapshot() {
    recovery_after_departure(true).await;
}

async fn recovery_after_departure(child_leaves: bool) {
    let app = Application::new().await;
    let f = &app.fixture;
    let mut owner = f.membership.clone().into_active_model();
    owner.role = Set("owner".into());
    let owner = owner.update(&f.admin).await.unwrap();
    let mut child = f.minor.clone().into_active_model();
    child.date_of_birth = Set(Some(chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap()));
    child.update(&f.admin).await.unwrap();
    let path = format!(
        "/households/{}/admin/carer_relationships/recover/{}",
        f.household.slug, f.minor.id
    );
    revoked_while_reading(
        &app,
        &path,
        if child_leaves {
            &f.minor_membership
        } else {
            &owner
        },
        f.account.id,
        "med_tracker.guardian_recovery_snapshot",
        &f.minor.name,
    )
    .await;
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn new_relationship_rechecks_carer_capacity_after_options() {
    use std::sync::atomic::Ordering;
    let app = Application::new().await;
    let f = &app.fixture;
    let mut owner = f.membership.clone().into_active_model();
    owner.role = Set("owner".into());
    owner.update(&f.admin).await.unwrap();
    let mut candidate = f.dependent.clone().into_active_model();
    candidate.person_type = Set(0);
    candidate.has_capacity = Set(true);
    let candidate = candidate.update(&f.admin).await.unwrap();
    avatar::view_grant(f, candidate.id).await;
    let option = format!(r#"<option value="{}""#, candidate.id);
    let path = format!(
        "/households/{}/admin/carer_relationships/new",
        f.household.slug
    );
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let admin = f.admin.clone();
    let (server, armed) = crate::signed_in_page::change_after_query(
        &app,
        r#"ORDER BY "people"."name" ASC"#,
        async move || {
            let mut row = candidate.clone().into_active_model();
            row.has_capacity = Set(false);
            row.update(&admin).await.unwrap();
        },
    )
    .await;
    let offered = |html: &str, field: &str| {
        html.split_once(&format!(r#"name="{field}""#))
            .unwrap()
            .1
            .split_once("</select>")
            .unwrap()
            .0
            .contains(&option)
    };
    let initial = page_html(&server, &path, &cookie).await;
    assert!(offered(&initial, "carer_id"));
    assert!(offered(&initial, "patient_id"));
    armed.store(true, Ordering::SeqCst);
    let response = server
        .get(&path)
        .add_header(header::COOKIE, cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
    assert!(!response.text().contains(&option));
    let next = page_html(&server, &path, &cookie).await;
    assert!(!offered(&next, "carer_id"));
    assert!(offered(&next, "patient_id"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn new_relationship_rechecks_patient_grant_before_render() {
    use std::sync::atomic::Ordering;
    let app = Application::new().await;
    let f = &app.fixture;
    let mut owner = f.membership.clone().into_active_model();
    owner.role = Set("owner".into());
    owner.update(&f.admin).await.unwrap();
    let grant = avatar::view_grant(f, f.minor.id).await;
    let admin = f.admin.clone();
    let path = format!(
        "/households/{}/admin/carer_relationships/new",
        f.household.slug
    );
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (server, armed) = crate::signed_in_page::change_after_query(
        &app,
        r#"FROM "person_access_grants""#,
        async move || {
            let mut row = grant.clone().into_active_model();
            row.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
            row.update(&admin).await.unwrap();
        },
    )
    .await;
    assert!(
        page_html(&server, &path, &cookie)
            .await
            .contains(&f.minor.name)
    );
    armed.store(true, Ordering::SeqCst);
    let response = server
        .get(&path)
        .add_header(header::COOKIE, cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        response.status_code(),
        StatusCode::FORBIDDEN | StatusCode::OK
    ));
    assert!(!response.text().contains(&f.minor.name));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shared_plans_recheck_approval_after_stock_lookup() {
    approval_after_stock_lookup(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encoded_shared_plans_recheck_approval_after_stock_lookup() {
    approval_after_stock_lookup(true).await;
}

async fn approval_after_stock_lookup(encoded: bool) {
    use std::sync::atomic::Ordering;
    let app = sharing_app().await;
    let (care, _) = guardian_origin_with_acceptance(&app, true).await;
    let guardian = platform::fixture_session(&app, app.fixture.account.id).await;
    let (_, html) = platform::form_page(&app, &guardian, SHARING).await;
    let id = platform::hidden_field(&html, "review");
    assert!(!id.is_empty());
    let endpoint = format!("{}/api/v1/auth/care-sharing/{id}", app.origin);
    let client = app.client.clone();
    let bearer = care.token;
    let cookie = platform::fixture_session(&app, care.manager.id).await;
    let slug = &care.household.slug;
    let slug = if encoded {
        format!("%{:02X}{}", slug.as_bytes()[0], &slug[1..])
    } else {
        slug.clone()
    };
    let path = format!("/households/{slug}/admin/shared-plans");
    let (server, armed) =
        crate::signed_in_page::change_after_query(&app, r#"FROM "locations""#, async move || {
            let result = client
                .delete(&endpoint)
                .bearer_auth(&bearer)
                .send()
                .await
                .unwrap();
            assert_eq!(result.status(), StatusCode::NO_CONTENT);
        })
        .await;
    assert!(
        page_html(&server, &path, &cookie)
            .await
            .contains(&care.plan)
    );
    armed.store(true, Ordering::SeqCst);
    let response = server
        .get(&path)
        .add_header(header::COOKIE, cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
    assert!(!response.text().contains(&care.plan));
    assert!(!response.text().contains(CHILD));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sharing_rechecks_live_guardian_after_read() {
    changed_sharing(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sharing_rechecks_current_approval_after_read() {
    changed_sharing(true).await;
}

async fn changed_sharing(end_approval: bool) {
    use med_tracker::models::_entities::carer_relationships;
    use std::sync::atomic::Ordering;
    let app = sharing_app().await;
    let (care, _) = guardian_origin_with_acceptance(&app, true).await;
    let f = &app.fixture;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let admin = f.admin.clone();
    let actor = f.adult.id;
    let origin = f.household.id;
    let child = care.child;
    let destination = care.household.id;
    let (server, armed) = crate::signed_in_page::change_after_query(
        &app,
        r#"FROM "person_household_approvals""#,
        async move || {
            let changed = if end_approval {
                person_household_approvals::Entity::update_many()
                    .col_expr(
                        person_household_approvals::Column::EndedAt,
                        Expr::val(chrono::Utc::now().naive_utc()),
                    )
                    .filter(person_household_approvals::Column::PersonId.eq(child))
                    .filter(person_household_approvals::Column::HouseholdId.eq(destination))
                    .exec(&admin)
                    .await
                    .unwrap()
            } else {
                carer_relationships::Entity::update_many()
                    .col_expr(carer_relationships::Column::Active, Expr::val(false))
                    .filter(carer_relationships::Column::CarerId.eq(actor))
                    .filter(carer_relationships::Column::PatientId.eq(child))
                    .filter(carer_relationships::Column::HouseholdId.eq(origin))
                    .exec(&admin)
                    .await
                    .unwrap()
            };
            assert_eq!(changed.rows_affected, 1);
        },
    )
    .await;
    let initial = page_html(&server, SHARING, &cookie).await;
    assert!(initial.contains(CHILD));
    assert!(initial.contains(&care.household.name));
    armed.store(true, Ordering::SeqCst);
    let response = server
        .get(SHARING)
        .add_header(header::COOKIE, cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        response.status_code(),
        StatusCode::FORBIDDEN | StatusCode::OK
    ));
    assert!(!response.text().contains(CHILD));
    assert!(!response.text().contains(&care.household.name));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relationship_list_rechecks_patient_membership_before_render() {
    let app = sharing_app().await;
    seed_origin(&app, None).await;
    let f = &app.fixture;
    let mut owner = f.membership.clone().into_active_model();
    owner.role = Set("owner".into());
    owner.update(&f.admin).await.unwrap();
    let path = format!("/households/{}/admin/carer_relationships", f.household.slug);
    revoked_while_reading(
        &app,
        &path,
        &f.minor_membership,
        f.account.id,
        r#"FROM "carer_relationships""#,
        CHILD,
    )
    .await;
    app.close().await;
}

async fn measured(
    server: &TestServer,
    budget: &PageQueryBudget,
    path: &str,
    cookie: &str,
) -> String {
    let response = budget
        .measure(async { server.get(path).add_header(header::COOKIE, cookie).await })
        .await;
    assert_eq!(response.status_code(), StatusCode::OK, "{path}");
    assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
    let html = response.text();
    assert!(!html.contains(PRIVATE_NOTE));
    html
}

#[tokio::test]
async fn guardian_pages_and_shared_plans_keep_distinct_authority() {
    let app = sharing_app().await;
    let (care, _) = guardian_origin_with_acceptance(&app, true).await;
    let f = &app.fixture;
    let approval = person_household_approvals::Entity::find()
        .filter(person_household_approvals::Column::HouseholdId.eq(care.household.id))
        .filter(person_household_approvals::Column::PersonId.eq(care.child))
        .one(&f.admin)
        .await
        .unwrap()
        .unwrap()
        .id;
    let review = format!("{SHARING}?review={approval}");
    let plans = format!("/households/{}/admin/shared-plans", care.household.slug);
    let guardian = platform::fixture_session(&app, f.account.id).await;
    let manager = platform::fixture_session(&app, care.manager.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let budget = PageQueryBudget::new();
    let declarations = measured(&server, &budget, DECLARATIONS, &guardian).await;
    let sharing = measured(&server, &budget, SHARING, &guardian).await;
    let confirmation = measured(&server, &budget, &review, &guardian).await;
    let bindings = measured(&server, &budget, &plans, &manager).await;
    let calls = budget.calls(4);
    println!("guardian declarations, sharing, review and manager shared plans: {calls:?}");
    assert!(declarations.contains(CHILD));
    assert!(declarations.contains("name=\"withdrawn\""));
    assert!(sharing.contains(CHILD));
    assert!(sharing.contains(&format!("name=\"review\" value=\"{approval}\"")));
    assert!(confirmation.contains(&format!("{SHARING}/{approval}/withdraw")));
    assert_eq!(
        platform::hidden_field(&confirmation, "account_id"),
        f.account.id.to_string()
    );
    assert!(bindings.contains(&format!("id=\"plan-{}\"", care.plan)));
    assert!(bindings.contains(CHILD));
    assert!(bindings.contains(&format!(
        "name=\"medication_id\" value=\"{}\"",
        care.stock.id
    )));
    for path in [DECLARATIONS, SHARING] {
        let html = page_html(&server, path, &manager).await;
        assert!(!html.contains(CHILD));
        assert!(!html.contains(PRIVATE_NOTE));
    }
    let denied = server
        .get(&review)
        .add_header(header::COOKIE, manager.as_str())
        .await;
    assert_eq!(denied.status_code(), StatusCode::NOT_FOUND);
    assert!(!denied.text().contains(CHILD));
    avatar::revoke_membership(f, &care.membership).await;
    for cookie in [&manager, &guardian] {
        let denied = server
            .get(&plans)
            .add_header(header::COOKIE, cookie.as_str())
            .await;
        assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
        assert!(!denied.text().contains(&care.plan));
        assert!(!denied.text().contains(CHILD));
    }
    avatar::revoke_membership(f, &f.membership).await;
    let own = page_html(&server, DECLARATIONS, &guardian).await;
    assert!(own.contains(CHILD));
    assert!(!own.contains(&care.household.slug));
    close_page_server(boot, server, app).await;
    assert!(
        calls[0] <= 23 && calls[1..].iter().all(|&n| n <= 25),
        "{calls:?}"
    );
}

#[tokio::test]
async fn withdrawal_notice_is_consumed_once_and_ends_plan_access() {
    let mut app = sharing_app().await;
    let (care, _) = guardian_origin_with_acceptance(&app, true).await;
    app.client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let manager = platform::fixture_session(&app, care.manager.id).await;
    let (_, sharing) = platform::form_page(&app, &cookie, SHARING).await;
    let id = platform::hidden_field(&sharing, "review");
    assert!(!id.is_empty());
    let review = format!("{SHARING}?review={id}");
    let (cookies, page) = platform::form_page(&app, &cookie, &review).await;
    let csrf = platform::hidden_field(&page, "authenticity_token");
    let account = app.fixture.account.id.to_string();
    let response = platform::post_form(
        &app,
        &cookies,
        &format!("{SHARING}/{id}/withdraw"),
        &[
            ("authenticity_token", &csrf),
            ("confirmed", "true"),
            ("account_id", &account),
        ],
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[header::LOCATION], SHARING);
    let updated = platform::response_cookies(&cookies, &response);
    let (next, first) = platform::form_page(&app, &updated, SHARING).await;
    let (_, second) = platform::form_page(&app, &next, SHARING).await;
    assert!(first.contains("Care sharing withdrawn"));
    assert!(!second.contains("Care sharing withdrawn"));
    assert!(!first.contains(CHILD));
    let (boot, server) = boot_page_server(&app).await;
    let denied = server
        .get(&review)
        .add_header(header::COOKIE, cookie.as_str())
        .await;
    assert_eq!(denied.status_code(), StatusCode::NOT_FOUND);
    let plans = format!("/households/{}/admin/shared-plans", care.household.slug);
    let page = page_html(&server, &plans, &manager).await;
    assert!(!page.contains(&care.plan));
    assert!(!page.contains(PRIVATE_NOTE));
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn carer_pages_require_live_management_and_show_recovery_snapshot() {
    let app = Application::new().await;
    let f = &app.fixture;
    let mut owner = f.membership.clone().into_active_model();
    owner.role = Set("owner".into());
    let owner = owner.update(&f.admin).await.unwrap();
    let mut child = f.minor.clone().into_active_model();
    child.date_of_birth = Set(Some(chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap()));
    child.update(&f.admin).await.unwrap();
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let root = format!("/households/{}/admin/carer_relationships", f.household.slug);
    let new = format!("{root}/new");
    let recovery = format!("{root}/recover");
    let detail = format!("{recovery}/{}", f.minor.id);
    let budget = PageQueryBudget::new();
    let list = measured(&server, &budget, &root, &cookie).await;
    let form = measured(&server, &budget, &new, &cookie).await;
    let candidates = measured(&server, &budget, &recovery, &cookie).await;
    let snapshot = measured(&server, &budget, &detail, &cookie).await;
    let calls = budget.calls(4);
    println!("carer relationships, new, recovery and recovery detail: {calls:?}");
    assert!(list.contains(&recovery));
    assert!(form.contains("name=\"carer_id\""));
    assert!(form.contains("name=\"patient_id\""));
    assert!(!form.contains(&f.minor.name));
    let grant = avatar::view_grant(f, f.minor.id).await;
    let granted = page_html(&server, &new, &cookie).await;
    let option = |field: &str| {
        let selector = scraper::Selector::parse(&format!(
            "select[name={field}] option[value=\"{}\"]",
            f.minor.id
        ))
        .unwrap();
        scraper::Html::parse_document(&granted)
            .select(&selector)
            .any(|row| row.text().any(|name| name == f.minor.name))
    };
    assert!(option("patient_id"));
    assert!(!option("carer_id"));
    let mut revoked = grant.into_active_model();
    revoked.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
    revoked.update(&f.admin).await.unwrap();
    assert!(
        !page_html(&server, &new, &cookie)
            .await
            .contains(&f.minor.name)
    );
    assert!(candidates.contains(&detail));
    assert!(snapshot.contains(&f.minor.name));
    assert!(snapshot.contains("name=\"confirm_recovery\""));
    for field in [
        "authenticity_token",
        "snapshot_token",
        "snapshot_revision",
        "link_token",
    ] {
        assert!(
            !platform::hidden_field(&snapshot, field).is_empty(),
            "{field}"
        );
    }
    let mut member = owner.clone().into_active_model();
    member.role = Set("member".into());
    member.permissions_version = Set(owner.permissions_version + 1);
    member.update(&f.admin).await.unwrap();
    for path in [&root, &new, &recovery, &detail] {
        let response = server
            .get(path)
            .add_header(header::COOKIE, cookie.as_str())
            .await;
        assert_eq!(response.status_code(), StatusCode::FORBIDDEN, "{path}");
        assert!(!response.text().contains(&f.minor.name));
        assert!(!response.text().contains("snapshot_token"));
    }
    close_page_server(boot, server, app).await;
    assert!(
        calls[1] <= 25 && calls.iter().all(|&n| n <= 26),
        "{calls:?}"
    );
}
