use super::signed_in_page::{
    PageQueryBudget, boot_page_server, change_after_query, close_page_server, page_html,
};
use super::{
    Application, administration, audit_logs_browser, invitations, people_read, platform,
    security_audit_events,
};
use axum::http::{StatusCode, header};
use loco_rs::TestServer;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, Set,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::atomic::Ordering;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encoded_household_rechecks_viewer_after_member_history() {
    let app = Application::new().await;
    let f = &app.fixture;
    let member = administration::additional_member(&app).await;
    let slug = f.household.slug.replacen("household-", "%68ousehold-", 1);
    assert_ne!(slug, f.household.slug);
    let path = format!("/households/{slug}/admin/memberships/{}", member.id);
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let viewer = f.membership.clone();
    let admin = f.admin.clone();
    let (server, armed) = change_after_query(
        &app,
        "SELECT events.*,directory.name AS actor_name",
        async move || {
            let mut changed = viewer.clone().into_active_model();
            changed.permissions_version = Set(viewer.permissions_version + 1);
            changed.update(&admin).await.unwrap();
        },
    )
    .await;
    let initial = page_html(&server, &path, &cookie).await;
    assert!(initial.contains("id=\"member-history-heading\""));
    armed.store(true, Ordering::SeqCst);
    denied(&server, &path, &cookie, StatusCode::FORBIDDEN).await;
    assert!(!armed.load(Ordering::SeqCst));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn overview_withholds_warning_when_minor_suspended() {
    warning_change(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn overview_withholds_warning_when_carer_assigned() {
    warning_change(true).await;
}

async fn warning_change(assign_carer: bool) {
    let app = Application::new().await;
    let f = &app.fixture;
    let path = format!("/households/{}/admin", f.household.slug);
    let action = format!("/people/{}/carer_relationships/new", f.minor.id);
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let participant = f.minor_membership.clone();
    let admin = f.admin.clone();
    let carer = if assign_carer {
        let mut row = administration::relationship(&app, f.minor.id, "parent")
            .await
            .into_active_model();
        row.active = Set(false);
        Some(row.update(&admin).await.unwrap())
    } else {
        None
    };
    let (server, armed) = change_after_query(&app, "account_avatars", async move || {
        if let Some(row) = &carer {
            let mut assigned = row.clone().into_active_model();
            assigned.active = Set(true);
            assigned.update(&admin).await.unwrap();
        } else {
            let mut changed = participant.clone().into_active_model();
            changed.status = Set("suspended".into());
            changed.update(&admin).await.unwrap();
        }
    })
    .await;
    let initial = page_html(&server, &path, &cookie).await;
    let warning = format!("<p>{}:", f.minor.name);
    assert!(initial.contains(&warning));
    assert!(!initial.contains(&action));
    armed.store(true, Ordering::SeqCst);
    let response = server
        .get(&path)
        .add_header(header::COOKIE, cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
    assert!(!response.text().contains(&f.minor.name));
    assert!(!response.text().contains(&action));
    let retry = page_html(&server, &path, &cookie).await;
    assert!(!retry.contains(&warning));
    assert!(!retry.contains(&action));
    assert!(retry.contains(&format!("<p>{}:", f.dependent.name)));
    drop(server);
    app.close().await;
}

async fn measured(
    budget: &PageQueryBudget,
    server: &TestServer,
    path: &str,
    cookie: Option<&str>,
) -> String {
    let mut request = server.get(path);
    if let Some(value) = cookie {
        request = request.add_header(header::COOKIE, value);
    }
    let response = budget.measure(async { request.await }).await;
    assert_eq!(response.status_code(), StatusCode::OK);
    assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
    response.text()
}

async fn denied(server: &TestServer, path: &str, cookie: &str, status: StatusCode) {
    let response = server.get(path).add_header(header::COOKIE, cookie).await;
    assert_eq!(response.status_code(), status, "{path}");
    assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
    assert!(!response.text().contains("id=\"member-history-heading\""));
}

#[tokio::test]
async fn overview_filters_household_cards_and_platform_status() {
    let app = Application::new().await;
    let f = &app.fixture;
    let other = f.foreign_household().await;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let path = format!("/households/{}/admin", f.household.slug);
    let card = format!("/households/{}/admin/household", other.household.slug);
    let budget = PageQueryBudget::new();
    let read = || measured(&budget, &server, &path, Some(&cookie));
    let initial = read().await;
    assert!(initial.contains("id=\"household-cards-title\""));
    assert!(!initial.contains(&card));
    assert!(!initial.contains("id=\"service-status-title\""));
    let mut membership = people_read::membership(other.household.id, f.adult.id)
        .insert(&f.admin)
        .await
        .unwrap()
        .into_active_model();
    assert!(!read().await.contains(&card));
    membership.role = Set("administrator".into());
    membership.update(&f.admin).await.unwrap();
    let managed = read().await;
    assert!(managed.contains(&card));
    assert!(!managed.contains("id=\"service-status-title\""));
    platform::seed_platform_admin(&app).await;
    let elevated = read().await;
    assert!(elevated.contains(&card));
    assert!(elevated.contains("id=\"service-status-title\""));
    let calls = budget.calls(4);
    println!("Admin overview alone, extra member, extra manager, with platform status {calls:?}");
    f.member().await;
    denied(&server, &path, &cookie, StatusCode::FORBIDDEN).await;
    other.close().await;
    close_page_server(boot, server, app).await;
    assert_budget(&calls, [28, 48, 51, 63]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn overview_rechecks_extra_card_manager_after_separate_card_commit() {
    let app = Application::new().await;
    let f = &app.fixture;
    let other = f.foreign_household().await;
    let admin = f.admin.clone();
    let mut extra = people_read::membership(other.household.id, f.adult.id);
    extra.role = Set("administrator".into());
    let member = extra.insert(&admin).await.unwrap();
    let path = format!("/households/{}/admin", f.household.slug);
    let card = format!("/households/{}/admin/household", other.household.slug);
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (server, armed) = change_after_query(&app, "account_avatars", async move || {
        let mut demoted = member.clone().into_active_model();
        demoted.role = Set("member".into());
        demoted.permissions_version = Set(member.permissions_version + 1);
        demoted.update(&admin).await.unwrap();
    })
    .await;
    assert!(page_html(&server, &path, &cookie).await.contains(&card));
    armed.store(true, Ordering::SeqCst);
    denied(&server, &path, &cookie, StatusCode::FORBIDDEN).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(!page_html(&server, &path, &cookie).await.contains(&card));
    drop(server);
    other.close().await;
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn overview_rechecks_platform_rights_before_showing_status() {
    use med_tracker::models::_entities::platform_admins;
    let app = Application::new().await;
    let f = &app.fixture;
    platform::seed_platform_admin(&app).await;
    let path = format!("/households/{}/admin", f.household.slug);
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let admin = f.admin.clone();
    let row = platform_admins::Entity::find()
        .filter(platform_admins::Column::AccountId.eq(f.account.id))
        .one(&admin)
        .await
        .unwrap()
        .unwrap();
    let (server, armed) = change_after_query(&app, "account_avatars", async move || {
        let mut revoked = row.clone().into_active_model();
        revoked.status = Set("disabled".into());
        revoked.update(&admin).await.unwrap();
    })
    .await;
    let marker = "id=\"service-status-title\"";
    assert!(page_html(&server, &path, &cookie).await.contains(marker));
    armed.store(true, Ordering::SeqCst);
    denied(&server, &path, &cookie, StatusCode::FORBIDDEN).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(!page_html(&server, &path, &cookie).await.contains(marker));
    drop(server);
    app.close().await;
}

#[tokio::test]
async fn directory_and_both_edit_aliases_use_local_memberships() {
    let app = Application::new().await;
    let f = &app.fixture;
    let other = f.foreign_household().await;
    let member = administration::additional_member(&app).await;
    let id = member.id;
    let event=audit_logs_browser::seed_event(&app,&f.scenario,"household_membership.role_updated",None,json!({"target_membership_id":id,"previous_role":"administrator","new_role":"member","secret":"hidden-history-value"}),json!({}),"2030-01-15T12:00:00").await;
    let email = format!("invite-{}@example.test", uuid::Uuid::new_v4());
    let invite = invitations::seed_invitation(
        &app,
        &email,
        hex::encode(Sha256::digest(uuid::Uuid::new_v4().as_bytes())),
        chrono::Utc::now().naive_utc() + chrono::Duration::days(1),
    )
    .await;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let root = format!("/households/{}/admin", f.household.slug);
    let paths = |id: i64| {
        [
            format!("{root}/memberships/{id}"),
            format!("{root}/users/{id}/edit"),
            format!("{root}/memberships/{id}/edit"),
        ]
    };
    let users = format!("{root}/users");
    let list = format!("{users}/invitations?status=pending");
    let budget = PageQueryBudget::new();
    let directory = measured(&budget, &server, &users, Some(&cookie)).await;
    assert!(directory.contains(&format!("id=\"member-row-{id}\"")));
    assert!(directory.contains("id=\"users-invitation-title\""));
    assert!(!directory.contains(&other.account.email));
    let [detail, alias, edit] = paths(id);
    let history = measured(&budget, &server, &detail, Some(&cookie)).await;
    assert!(history.contains(&format!("data-member-event=\"{}\"", event.id)));
    assert!(!history.contains("hidden-history-value"));
    for path in [&alias, &edit] {
        let form = measured(&budget, &server, path, Some(&cookie)).await;
        assert!(form.contains(&format!("{root}/memberships/{id}/membership_role")));
        assert!(form.contains("name=\"authenticity_token\""));
        assert!(form.contains("value=\"member\" selected"));
    }
    let invitations = measured(&budget, &server, &list, Some(&cookie)).await;
    assert!(invitations.contains(&email));
    assert!(!invitations.contains(&invite.token_digest));
    let calls = budget.calls(5);
    println!(
        "Admin users, member history, user edit, membership edit, pending invitations {calls:?}"
    );
    for path in paths(other.membership.id) {
        denied(&server, &path, &cookie, StatusCode::NOT_FOUND).await;
    }
    f.member().await;
    for path in [users, detail, alias, edit, list] {
        denied(&server, &path, &cookie, StatusCode::FORBIDDEN).await;
    }
    other.close().await;
    close_page_server(boot, server, app).await;
    assert_budget(&calls, [28, 26, 23, 23, 24]);
}

#[tokio::test]
async fn audit_pages_keep_cursor_scope_and_redaction() {
    let app = Application::new().await;
    let f = &app.fixture;
    let other = f.foreign_household().await;
    let mut ids = Vec::new();
    for _ in 0..51 {
        let event=audit_logs_browser::seed_event(&app,&f.scenario,"api.request",Some(uuid::Uuid::new_v4().to_string()),json!({"action":"index","controller":"api/audit","status":200,"http_method":"GET","outcome":"success","secret":"hidden-audit-value"}),json!({"session_reference":"hidden-audit-session"}),"2030-01-15T12:00:00").await;
        ids.push(event.id);
    }
    let foreign = audit_logs_browser::seed_event(
        &app,
        &other,
        "api.request",
        None,
        json!({}),
        json!({}),
        "2030-01-15T12:00:00",
    )
    .await;
    let later = audit_logs_browser::seed_event(
        &app,
        &f.scenario,
        "api.request",
        None,
        json!({}),
        json!({}),
        "2030-01-16T12:00:00",
    )
    .await;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let root = format!("/households/{}/admin/audit_logs", f.household.slug);
    let list = format!("{root}?event_type=api.request&from=2030-01-15&to=2030-01-15");
    let link = |id: i64| format!("{root}/{id}");
    let budget = PageQueryBudget::new();
    let first = measured(&budget, &server, &list, Some(&cookie)).await;
    let next = scraper::Html::parse_document(&first)
        .select(&scraper::Selector::parse("a[rel='next']").unwrap())
        .next()
        .unwrap()
        .value()
        .attr("href")
        .unwrap()
        .to_owned();
    assert!(next.contains("cursor="));
    assert!(next.contains("from=2030-01-15"));
    let second = measured(&budget, &server, &next, Some(&cookie)).await;
    for (index, id) in ids.iter().enumerate() {
        let href = format!("href=\"{}\"", link(*id));
        assert_eq!(first.contains(&href), index != 0);
        assert_eq!(second.contains(&href), index == 0);
    }
    let detail = measured(&budget, &server, &link(ids[0]), Some(&cookie)).await;
    for html in [&first, &second, &detail] {
        assert!(html.contains("api.request"));
        assert!(!html.contains("hidden-audit-value"));
        assert!(!html.contains("hidden-audit-session"));
        assert!(!html.contains(&link(foreign.id)));
        assert!(!html.contains(&link(later.id)));
    }
    let calls = budget.calls(3);
    println!("Admin audit 50 events, last event via cursor, event detail {calls:?}");
    denied(&server, &link(foreign.id), &cookie, StatusCode::NOT_FOUND).await;
    f.member().await;
    for path in [list, next, link(ids[0])] {
        denied(&server, &path, &cookie, StatusCode::FORBIDDEN).await;
    }
    other.close().await;
    close_page_server(boot, server, app).await;
    assert_budget(&calls, [24, 24, 22]);
}

async fn preview_state(
    app: &Application,
    acceptance: &invitations::Acceptance,
) -> (Vec<i64>, std::collections::BTreeMap<String, i64>, u64) {
    let household = acceptance.target_household.id;
    let audits = security_audit_events::Entity::find()
        .filter(security_audit_events::Column::HouseholdId.eq(household))
        .count(&app.fixture.admin)
        .await
        .unwrap();
    (
        invitations::acceptance_effects(app, acceptance).await,
        invitations::invitation_effects(app, household).await,
        audits,
    )
}

#[tokio::test]
async fn invitation_preview_keeps_consent_separate_from_acceptance() {
    let app = Application::new().await;
    let invitation = invitations::seed_acceptance(&app).await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let path = format!("/invitations/accept?token={}", invitation.token);
    let before = preview_state(&app, &invitation).await;
    let budget = PageQueryBudget::new();
    let anonymous = measured(&budget, &server, &path, None).await;
    assert!(anonymous.contains("href=\"/login\""));
    assert!(!anonymous.contains("data-invitation-accept"));
    assert_eq!(before, preview_state(&app, &invitation).await);
    let signed = measured(&budget, &server, &path, Some(&cookie)).await;
    assert!(signed.contains("data-invitation-accept"));
    assert!(signed.contains("name=\"sharing_consent\""));
    assert!(signed.contains("name=\"authenticity_token\""));
    assert!(!signed.contains(&invitation.invited_child.name));
    assert_eq!(before, preview_state(&app, &invitation).await);
    let calls = budget.calls(2);
    println!("Invitation preview anonymous and signed in {calls:?}");
    close_page_server(boot, server, app).await;
    assert_budget(&calls, [4, 14]);
}

fn assert_budget<const N: usize>(calls: &[u64], limits: [u64; N]) {
    assert_eq!(calls.len(), N);
    assert!(
        calls
            .iter()
            .zip(limits)
            .all(|(&count, limit)| count <= limit),
        "request callbacks {calls:?} exceeded {limits:?}"
    );
}
