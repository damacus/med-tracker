use super::*;
use crate::signed_in_page::{PageQueryBudget, boot_page_server, close_page_server};
use axum::http::{StatusCode, header};
use loco_rs::TestServer;

const INDEX: &str = "/administration";
const INVITE: &str = "/administration/users/invite-owner";
const SETTINGS: &str = "/administration/settings";
const SUPPORT: &str = "/administration/support";
const CATALOGUE: &str = "/administration/nhs-dmd";
const PROGRESS: &str = "/administration/nhs-dmd/progress";

async fn measured(
    budget: &PageQueryBudget,
    server: &TestServer,
    path: &str,
    cookie: &str,
) -> String {
    let response = budget
        .measure(async { server.get(path).add_header(header::COOKIE, cookie).await })
        .await;
    assert_eq!(response.status_code(), StatusCode::OK);
    if path != INVITE {
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
    }
    response.text()
}

async fn forbidden(server: &TestServer, path: &str, cookie: &str) {
    let response = server.get(path).add_header(header::COOKIE, cookie).await;
    assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
    let body = response.text();
    for private in [
        "Supported tablets",
        "Supported member",
        "Synthetic approval reason",
        "Recovery member",
        "id=\"service-status-title\"",
        "data-dmd-active",
        "data-dmd-job",
        "platform-settings-form",
        "platform-user-email",
    ] {
        assert!(!body.contains(private));
    }
}

async fn platform_row(app: &Application) -> platform_admins::Model {
    platform_admins::Entity::find()
        .filter(platform_admins::Column::AccountId.eq(app.fixture.account.id))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap()
}

async fn disable_platform(app: &Application) {
    let mut row = platform_row(app).await.into_active_model();
    row.status = Set("disabled".into());
    row.update(&app.fixture.admin).await.unwrap();
}

#[tokio::test]
async fn service_pages_keep_platform_authority_separate_from_households() {
    let app = Application::new().await;
    recovery_household(&app).await;
    let household = household_named(&app, "recovery-fixture").await;
    let target = member_named(&app, "recovery-fixture", "recovery-member").await;
    let recovery = format!(
        "/administration/owner-recovery?household={}&search={}",
        household.id, household.slug
    );
    let users = format!("/administration/users?q={}", app.fixture.client_uuid);
    let cookie = fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let routes = [INDEX, users.as_str(), INVITE, SETTINGS, recovery.as_str()];
    for path in routes {
        forbidden(&server, path, &cookie).await;
    }
    seed_platform_admin(&app).await;
    let budget = PageQueryBudget::new();
    let overview = measured(&budget, &server, INDEX, &cookie).await;
    let card = format!("/households/{}/admin/household", app.fixture.household.slug);
    assert!(overview.contains(&card));
    assert!(overview.contains("id=\"service-status-title\""));
    assert!(!overview.contains(&format!("/households/{}/admin/household", household.slug)));
    app.fixture.revoke().await;
    let standalone = measured(&budget, &server, INDEX, &cookie).await;
    assert!(!standalone.contains(&card));
    assert!(standalone.contains("id=\"service-status-title\""));
    let directory = measured(&budget, &server, &users, &cookie).await;
    assert!(directory.contains(&actor(&app, "recovery-member").await.account.email));
    for (path, marker) in [
        (INVITE, "action=\"/administration/users/invite-owner\""),
        (SETTINGS, "platform-settings-form"),
        (&recovery, "Recovery member"),
    ] {
        let html = measured(&budget, &server, path, &cookie).await;
        assert!(html.contains(marker));
        assert!(html.contains("name=\"authenticity_token\""));
    }
    let calls = budget.calls(6);
    println!(
        "Platform overview with card, standalone, filtered users, invite owner, settings, recovery {calls:?}"
    );
    assert_eq!(
        membership_state(&app, target.id).await,
        Some((target.role, target.permissions_version))
    );
    disable_platform(&app).await;
    for path in routes {
        forbidden(&server, path, &cookie).await;
    }
    close_page_server(boot, server, app).await;
    assert!(calls[0] <= 25);
    assert!(calls[1..].iter().all(|&n| n <= 25));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn overview_withholds_service_status_after_platform_role_loss() {
    use std::sync::atomic::Ordering;
    let app = Application::new().await;
    let cookie = admin_fixture_session(&app).await;
    let admin = app.fixture.admin.clone();
    let platform = platform_row(&app).await;
    let (server, armed) =
        crate::signed_in_page::change_after_query(&app, "nhs_dmd_imports", async move || {
            let mut disabled = platform.clone().into_active_model();
            disabled.status = Set("disabled".into());
            disabled.update(&admin).await.unwrap();
        })
        .await;
    let initial = crate::signed_in_page::page_html(&server, INDEX, &cookie).await;
    assert!(initial.contains("id=\"service-status-title\""));
    armed.store(true, Ordering::SeqCst);
    forbidden(&server, INDEX, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    drop(server);
    app.close().await;
}

#[tokio::test]
async fn catalogue_and_each_progress_fragment_require_current_platform_access() {
    let app = Application::new().await;
    let cookie = admin_fixture_session(&app).await;
    let (boot, server) = boot_page_server(&app).await;
    let budget = PageQueryBudget::new();
    let catalogue = measured(&budget, &server, CATALOGUE, &cookie).await;
    assert!(catalogue.contains("data-dmd-job"));
    assert!(
        catalogue.contains("data-dmd-active") || catalogue.contains("name=\"authenticity_token\"")
    );
    for _ in 0..2 {
        let fragment = measured(&budget, &server, PROGRESS, &cookie).await;
        assert!(fragment.trim().is_empty() || fragment.contains("data-dmd-active"));
        assert!(!fragment.contains("<html"));
        assert!(!fragment.contains("data-dmd-job"));
    }
    let calls = budget.calls(3);
    println!("Platform NHS dm+d page, first progress fragment, second fragment {calls:?}");
    disable_platform(&app).await;
    for path in [PROGRESS, CATALOGUE] {
        forbidden(&server, path, &cookie).await;
    }
    close_page_server(boot, server, app).await;
    assert!(calls.iter().all(|&n| n <= 25));
}

async fn support_fixture(app: &Application) -> support_access_sessions::Model {
    supported_household(app).await;
    let owner = actor(app, "support-owner").await;
    let approval = member_named(app, "supported-fixture", "support-owner").await;
    let now = chrono::Utc::now().naive_utc();
    let start = now - chrono::Duration::minutes(5);
    support_access_sessions::ActiveModel {
        household_id: Set(approval.household_id),
        platform_admin_id: Set(platform_row(app).await.id),
        reason: Set("Synthetic approval reason".into()),
        starts_at: Set(start),
        approved_at: Set(Some(start)),
        approved_by_account_id: Set(Some(owner.account.id)),
        approved_by_membership_id: Set(Some(approval.id)),
        approved_permissions_version: Set(Some(approval.permissions_version)),
        activated_at: Set(Some(start)),
        expires_at: Set(start + chrono::Duration::minutes(30)),
        created_at: Set(start),
        updated_at: Set(start),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap()
}

async fn unassigned_admin(app: &Application) -> String {
    let other = synthetic_account(app, "unassigned-operator", 2).await;
    let now = chrono::Utc::now().naive_utc();
    platform_admins::ActiveModel {
        account_id: Set(other.account.id),
        status: Set("active".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    fixture_session(app, other.account.id).await
}

#[tokio::test]
async fn support_reads_require_current_assignment_and_approval_and_record_expiry_once() {
    let app = Application::new().await;
    let cookie = admin_fixture_session(&app).await;
    let other = unassigned_admin(&app).await;
    let row = support_fixture(&app).await;
    let path = format!("{SUPPORT}/{}", row.id);
    let (boot, server) = boot_page_server(&app).await;
    let budget = PageQueryBudget::new();
    let list = measured(&budget, &server, SUPPORT, &cookie).await;
    assert!(list.contains(&path));
    assert!(!list.contains("Supported tablets"));
    let detail = measured(&budget, &server, &path, &cookie).await;
    assert!(detail.contains("Supported member"));
    assert!(detail.contains("Supported tablets"));
    assert!(!detail.contains("Synthetic approval reason"));
    assert!(!detail.contains(&actor(&app, "support-owner").await.account.email));
    let calls = budget.calls(2);
    println!("Platform support list, active assigned detail {calls:?}");
    let memberships = household_memberships::Entity::find()
        .filter(household_memberships::Column::HouseholdId.eq(row.household_id))
        .filter(household_memberships::Column::PersonId.eq(app.fixture.adult.id))
        .count(&app.fixture.admin)
        .await
        .unwrap();
    assert_eq!(memberships, 0);
    denied_support_variants(&app, &server, &path, &cookie, &other, &row).await;
    disable_platform(&app).await;
    forbidden(&server, SUPPORT, &cookie).await;
    close_page_server(boot, server, app).await;
    assert!(calls[0] <= 25);
    assert!(calls[1] <= 29);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn support_detail_withholds_loaded_records_after_owner_approval_changes() {
    use std::sync::atomic::Ordering;
    let app = Application::new().await;
    let cookie = admin_fixture_session(&app).await;
    let row = support_fixture(&app).await;
    let path = format!("{SUPPORT}/{}", row.id);
    let admin = app.fixture.admin.clone();
    let owner = member_named(&app, "supported-fixture", "support-owner").await;
    let (server, armed) = crate::signed_in_page::change_after_query(
        &app,
        "FROM public.schedules s JOIN public.people",
        async move || {
            let mut changed = owner.clone().into_active_model();
            changed.permissions_version = Set(owner.permissions_version + 1);
            changed.update(&admin).await.unwrap();
        },
    )
    .await;
    let initial = crate::signed_in_page::page_html(&server, &path, &cookie).await;
    assert!(initial.contains("Supported tablets"));
    armed.store(true, Ordering::SeqCst);
    forbidden(&server, &path, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(expiry_source_counts(&app, row.id).await.unwrap(), (0, 0, 0));
    drop(server);
    app.close().await;
}

async fn denied_support_variants(
    app: &Application,
    server: &TestServer,
    path: &str,
    cookie: &str,
    other: &str,
    row: &support_access_sessions::Model,
) {
    let db = &app.fixture.admin;
    forbidden(server, path, other).await;
    let mut pending = row.clone().into_active_model();
    pending.activated_at = Set(None);
    pending.update(db).await.unwrap();
    forbidden(server, path, cookie).await;
    let mut restored = row.clone().into_active_model();
    restored.activated_at = Set(row.activated_at);
    restored.update(db).await.unwrap();
    let owner = member_named(app, "supported-fixture", "support-owner").await;
    let mut changed = owner.clone().into_active_model();
    changed.permissions_version = Set(owner.permissions_version + 1);
    changed.update(db).await.unwrap();
    forbidden(server, path, cookie).await;
    let mut expired = row.clone().into_active_model();
    expired.expires_at = Set(chrono::Utc::now().naive_utc() - chrono::Duration::seconds(1));
    expired.approved_permissions_version = Set(Some(owner.permissions_version + 1));
    assert_eq!(expiry_source_counts(app, row.id).await.unwrap(), (0, 0, 0));
    expired.update(db).await.unwrap();
    for _ in 0..2 {
        forbidden(server, path, cookie).await;
        assert_eq!(expiry_source_counts(app, row.id).await.unwrap(), (1, 1, 2));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn overview_rechecks_first_manager_after_loading_second_card() {
    use std::sync::atomic::Ordering;
    let app = Application::new().await;
    let cookie = admin_fixture_session(&app).await;
    let other = app.fixture.foreign_household().await;
    assert_eq!(app.fixture.household.name, other.household.name);
    assert!(app.fixture.household.id < other.household.id);
    let mut extra = crate::people_read::membership(other.household.id, app.fixture.adult.id);
    extra.role = Set("administrator".into());
    extra.insert(&app.fixture.admin).await.unwrap();
    let admin = app.fixture.admin.clone();
    let membership = app.fixture.membership.clone();
    let projections = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = projections.clone();
    let (server, armed) = crate::signed_in_page::change_after_matching_query(
        &app,
        move |sql| {
            sql.contains("AS \"pending_invitations\"") && count.fetch_add(1, Ordering::SeqCst) == 1
        },
        async move || {
            let mut demoted = membership.clone().into_active_model();
            demoted.role = Set("member".into());
            demoted.permissions_version = Set(membership.permissions_version + 1);
            demoted.update(&admin).await.unwrap();
        },
    )
    .await;
    let first = format!("/households/{}/admin/household", app.fixture.household.slug);
    let second = format!("/households/{}/admin/household", other.household.slug);
    let initial = crate::signed_in_page::page_html(&server, INDEX, &cookie).await;
    assert!(initial.contains(&first) && initial.contains(&second));
    assert_eq!(projections.swap(0, Ordering::SeqCst), 2);
    armed.store(true, Ordering::SeqCst);
    let response = server.get(INDEX).add_header(header::COOKIE, cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(!response.text().contains(&first));
    assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
    drop(server);
    other.close().await;
    app.close().await;
}

async fn revoke_during_read(
    app: &Application,
    cookie: &str,
    path: &str,
    query: &'static str,
    private: &str,
) {
    use std::sync::atomic::Ordering;
    let admin = app.fixture.admin.clone();
    let session = crate::signed_in_page::fixture_browser_session(app).await;
    let (server, armed) = crate::signed_in_page::change_after_query(app, query, async move || {
        let mut revoked = session.clone().into_active_model();
        revoked.active = Set(false);
        revoked.update(&admin).await.unwrap();
    })
    .await;
    let initial = crate::signed_in_page::page_html(&server, path, cookie).await;
    assert!(initial.contains(private));
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(path).add_header(header::COOKIE, cookie).await;
    assert!(
        !armed.load(Ordering::SeqCst),
        "expected the page data query"
    );
    assert!(!denied.text().contains(private));
    assert_eq!(denied.status_code(), StatusCode::SEE_OTHER);
    assert_eq!(denied.header(header::LOCATION), "/login");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn support_detail_rechecks_revoked_browser_session_after_clinical_reads() {
    let app = Application::new().await;
    let cookie = admin_fixture_session(&app).await;
    let row = support_fixture(&app).await;
    revoke_during_read(
        &app,
        &cookie,
        &format!("{SUPPORT}/{}", row.id),
        "FROM public.schedules s JOIN public.people",
        "Supported tablets",
    )
    .await;
    assert_eq!(expiry_source_counts(&app, row.id).await.unwrap(), (0, 0, 0));
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn support_list_rechecks_revoked_browser_session_after_session_rows() {
    let app = Application::new().await;
    let cookie = admin_fixture_session(&app).await;
    let row = support_fixture(&app).await;
    revoke_during_read(
        &app,
        &cookie,
        SUPPORT,
        "ORDER BY s.id DESC LIMIT 50 OFFSET",
        &format!("{SUPPORT}/{}", row.id),
    )
    .await;
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn settings_recheck_revoked_browser_session_after_configuration() {
    let app = Application::new().await;
    let cookie = admin_fixture_session(&app).await;
    revoke_during_read(
        &app,
        &cookie,
        SETTINGS,
        "SELECT invite_only,medicine_lookup_base_url",
        "platform-settings-form",
    )
    .await;
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn users_recheck_revoked_browser_session_after_directory_lookup() {
    let app = Application::new().await;
    let cookie = admin_fixture_session(&app).await;
    recovery_household(&app).await;
    let member = actor(&app, "recovery-member").await;
    let path = format!("/administration/users?q={}", app.fixture.client_uuid);
    revoke_during_read(
        &app,
        &cookie,
        &path,
        "ORDER BY \"accounts\".\"id\" ASC LIMIT",
        &member.account.email,
    )
    .await;
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn recovery_rechecks_revoked_browser_session_after_candidate_lookup() {
    let app = Application::new().await;
    let cookie = admin_fixture_session(&app).await;
    recovery_household(&app).await;
    let household = household_named(&app, "recovery-fixture").await;
    let path = format!(
        "/administration/owner-recovery?household={}&search={}",
        household.id, household.slug
    );
    revoke_during_read(
        &app,
        &cookie,
        &path,
        "AND med_tracker.recovery_member_eligible(m.id) ORDER BY m.id",
        "Recovery member",
    )
    .await;
    app.close().await;
}
