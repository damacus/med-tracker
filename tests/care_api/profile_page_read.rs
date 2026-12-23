use super::*;
use crate::signed_in_page::{
    PageQueryBudget, boot_page_server, change_after_query, close_page_server,
    fixture_browser_session, page_html,
};
use axum::http::{StatusCode, header};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};
use tokio::sync::Notify;

#[path = "profile_page_read/key_panel.rs"]
mod key_panel;

#[path = "profile_page_read/portraits.rs"]
mod portraits;

#[tokio::test]
async fn root_and_chooser_follow_current_membership() {
    let app = Application::new().await;
    let f = &app.fixture;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let mut session = fixture_browser_session(&app).await.into_active_model();
    session.active_household_id = Set(Some(f.household.id));
    session.update(&f.admin).await.unwrap();
    let (boot, server) = boot_page_server(&app).await;
    let budget = PageQueryBudget::new();
    let dashboard = format!("/households/{}/dashboard", f.household.slug);
    for path in ["/", "/households/choose"] {
        let response = budget
            .measure(async { server.get(path).add_header("cookie", cookie.as_str()).await })
            .await;
        assert_eq!(response.status_code(), StatusCode::SEE_OTHER);
        assert_eq!(response.header(header::LOCATION), dashboard.as_str());
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
    }
    let chooser = budget
        .read(&server, "/households/choose?switch", &cookie)
        .await;
    assert_eq!(
        platform::hidden_field(&chooser, "household_id"),
        f.household.id.to_string()
    );
    assert!(!platform::hidden_field(&chooser, "authenticity_token").is_empty());

    avatar::revoke_membership(f, &f.membership).await;
    let root = budget
        .measure(async { server.get("/").add_header("cookie", cookie.as_str()).await })
        .await;
    assert_eq!(root.status_code(), StatusCode::SEE_OTHER);
    assert_eq!(root.header(header::LOCATION), "/households/choose");
    let empty = budget.read(&server, "/households/choose", &cookie).await;
    assert!(empty.contains("action=\"/households\""));
    assert!(!empty.contains("action=\"/households/select\""));
    assert!(!empty.contains(&f.household.name));
    let calls = budget.calls(5);
    println!("root, active chooser, switch, revoked root, empty chooser: {calls:?}");
    close_page_server(boot, server, app).await;
    assert!(calls.iter().all(|&n| n <= 25), "{calls:?}");
}

#[tokio::test]
async fn profile_push_subscription_status_checks_the_current_session() {
    let app = Application::new().await;
    let f = &app.fixture;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let endpoint = format!("/profile/households/{}/push/status", f.household.slug);
    let (boot, server) = boot_page_server(&app).await;
    let budget = PageQueryBudget::new();
    let origin = app.context.config.server.full_url();
    let public = url::Url::parse(&origin).unwrap();
    let authority = &public[url::Position::BeforeHost..url::Position::AfterPort];
    let page = budget
        .measure(async {
            server
                .get("/profile")
                .add_header(header::HOST, authority)
                .add_header(header::COOKIE, cookie.as_str())
                .await
        })
        .await;
    assert_eq!(page.status_code(), StatusCode::OK);
    let cookies = format!(
        "{cookie}; medtracker_csrf={}",
        page.cookie("medtracker_csrf").value()
    );
    let document = scraper::Html::parse_document(&page.text());
    let section = scraper::Selector::parse("[data-profile-push]").unwrap();
    let token = document
        .select(&section)
        .next()
        .unwrap()
        .attr("data-token")
        .unwrap();
    let request = |csrf: &str| {
        let body = serde_json::json!({
            "authenticity_token": csrf,
            "endpoint": "https://example.invalid/push/test"
        });
        server
            .post(&endpoint)
            .add_header("sec-fetch-site", "same-origin")
            .add_header(header::COOKIE, cookies.as_str())
            .add_header(header::HOST, authority)
            .add_header(header::ORIGIN, origin.trim_end_matches('/'))
            .json(&body)
    };
    let invalid = request("invalid").await;
    assert_eq!(invalid.status_code(), StatusCode::FORBIDDEN);
    assert!(!invalid.text().contains("subscribed"));
    let response = budget.measure(async { request(token).await }).await;
    assert_eq!(response.status_code(), StatusCode::OK);
    assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
    assert_eq!(
        response.json::<Value>(),
        serde_json::json!({"subscribed": false})
    );
    avatar::revoke_membership(f, &f.membership).await;
    let denied = request(token).await;
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains("subscribed"));
    let calls = budget.calls(2);
    println!("Profile GET and push status POST {calls:?}");
    assert!(calls[0] <= 70 && calls[1] <= 28, "{calls:?}");
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn profile_retains_account_settings_without_revoked_household_controls() {
    let app = Application::new().await;
    let f = &app.fixture;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let budget = PageQueryBudget::new();
    let scoped = format!("/profile?household={}", f.household.slug);
    let push = format!("/profile/households/{}/push", f.household.slug);
    for path in ["/profile", scoped.as_str()] {
        let response = budget
            .measure(async { server.get(path).add_header("cookie", cookie.as_str()).await })
            .await;
        assert_eq!(response.status_code(), StatusCode::OK);
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
        let html = response.text();
        assert!(html.contains(&f.account.email));
        assert!(!platform::hidden_field(&html, "avatar_form_token").is_empty());
        assert!(html.contains("id=\"profile-notification-form\""));
    }
    let response = budget
        .measure(async {
            server
                .get(&push)
                .add_header("cookie", cookie.as_str())
                .await
        })
        .await;
    assert_eq!(response.status_code(), StatusCode::OK);
    assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
    let settings: Value = serde_json::from_str(&response.text()).unwrap();
    assert_eq!(settings["account_id"], f.account.id.to_string());
    assert!(settings["configured"].is_boolean());
    avatar::revoke_membership(f, &f.membership).await;
    for (path, status) in [
        (&scoped, StatusCode::NOT_FOUND),
        (&push, StatusCode::FORBIDDEN),
    ] {
        let denied = server.get(path).add_header("cookie", cookie.as_str()).await;
        assert_eq!(denied.status_code(), status);
        assert!(!denied.text().contains("public_key"));
        assert!(!denied.text().contains(&f.account.email));
    }
    let html = budget.read(&server, "/profile", &cookie).await;
    assert!(html.contains(&f.account.email));
    assert!(!platform::hidden_field(&html, "avatar_form_token").is_empty());
    assert!(!html.contains("id=\"profile-notification-form\""));
    assert!(!html.contains(&f.household.slug));
    let calls = budget.calls(4);
    println!("profile, scoped profile, push, account-only profile: {calls:?}");
    close_page_server(boot, server, app).await;
    assert!(
        calls[0] <= 70 && calls[1] <= 68 && calls[2] <= 14 && calls[3] <= 43,
        "{calls:?}"
    );
}

#[tokio::test]
async fn profile_flow_and_dialog_keep_private_form() {
    let app = Application::new().await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let budget = PageQueryBudget::new();
    for (accept, full) in [
        ("text/html", true),
        ("text/vnd.medtracker.profile-flow+html", false),
    ] {
        let response = budget
            .measure(async {
                server
                    .get("/profile?panel=reset")
                    .add_header("cookie", cookie.as_str())
                    .add_header(header::ACCEPT, accept)
                    .await
            })
            .await;
        assert_eq!(response.status_code(), StatusCode::OK);
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
        let html = response.text();
        assert!(html.contains("data-profile-flow-root data-flow-kind=\"reset\""));
        assert_eq!(html.contains("data-profile-dialog-host"), full);
        assert!(!platform::hidden_field(&html, "authenticity_token").is_empty());
    }
    let calls = budget.calls(2);
    println!("profile flow and dialog: {calls:?}");
    close_page_server(boot, server, app).await;
    assert!(calls[0] <= 31 && calls[1] <= 11, "{calls:?}");
}

#[tokio::test]
async fn private_avatars_recheck_membership_and_attachment_after_storage() {
    use std::sync::atomic::AtomicBool;
    let armed = Arc::new(AtomicBool::new(false));
    let pending = armed.clone();
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let observed = entered.clone();
    let released = release.clone();
    let router = axum::Router::new().fallback(move || {
        let pause = pending.swap(false, Ordering::SeqCst);
        let entered = observed.clone();
        let release = released.clone();
        async move {
            if pause {
                entered.notify_one();
                release.notified().await;
            }
            (
                [("content-type", "image/png")],
                STANDARD.decode(avatar::AVATAR).unwrap(),
            )
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let storage = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let app =
        Application::new_configured(Some("synthetic-dose-occurrence-signing-key"), |settings| {
            settings["avatar_storage"]["endpoint"] = json!(endpoint)
        })
        .await;
    let f = &app.fixture;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    avatar::insert_avatar(
        &f.admin,
        f.account.id,
        &format!("synthetic-{}", uuid::Uuid::new_v4()),
    )
    .await;
    let (boot, server) = boot_page_server(&app).await;
    let budget = PageQueryBudget::new();
    let account = "/profile/avatar";
    let person = format!(
        "/households/{}/people/{}/avatar",
        f.household.slug, f.adult.id
    );
    for path in [account, person.as_str()] {
        let response = budget
            .measure(async { server.get(path).add_header("cookie", cookie.as_str()).await })
            .await;
        assert_eq!(response.status_code(), StatusCode::OK);
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
        assert_eq!(response.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
        assert_eq!(response.header(header::CONTENT_TYPE), "image/png");
        assert!(response.as_bytes().starts_with(b"\x89PNG"));
    }
    let subject = f.foreign_household().await;
    let other = format!(
        "/households/{}/people/{}/avatar",
        f.household.slug, subject.account.person_id
    );
    let membership = people_read::membership(f.household.id, subject.account.person_id)
        .insert(&f.admin)
        .await
        .unwrap();
    avatar::insert_avatar(
        &f.admin,
        subject.account.id,
        &uuid::Uuid::new_v4().to_string(),
    )
    .await;
    let session = fixture_browser_session(&app).await;
    #[derive(Debug)]
    enum Change {
        Rename,
        Suspend,
        Expire,
        Permissions,
        ChooseIcon,
        Replace,
        Revoke,
        Remove,
    }
    for (change, path, status) in [
        (Change::Rename, other.as_str(), StatusCode::OK),
        (Change::Expire, person.as_str(), StatusCode::SEE_OTHER),
        (Change::Permissions, person.as_str(), StatusCode::FORBIDDEN),
        (Change::Suspend, other.as_str(), StatusCode::FORBIDDEN),
        (Change::ChooseIcon, person.as_str(), StatusCode::NOT_FOUND),
        (Change::Replace, person.as_str(), StatusCode::NOT_FOUND),
        (Change::Revoke, person.as_str(), StatusCode::FORBIDDEN),
        (Change::Remove, account, StatusCode::NOT_FOUND),
    ] {
        armed.store(true, Ordering::SeqCst);
        let mutate = async {
            tokio::time::timeout(Duration::from_secs(5), entered.notified())
                .await
                .unwrap();
            match change {
                Change::Rename => {
                    let mut person = f.adult.clone().into_active_model();
                    person.name = Set("Updated viewer".into());
                    person.update(&f.admin).await.unwrap();
                }
                Change::Suspend => {
                    let mut member = membership.clone().into_active_model();
                    member.status = Set("suspended".into());
                    member.permissions_version = Set(membership.permissions_version + 1);
                    member.update(&f.admin).await.unwrap();
                }
                Change::Expire => {
                    let mut expired = session.clone().into_active_model();
                    expired.expires_at = Set(chrono::Utc::now() - chrono::Duration::seconds(1));
                    expired.update(&f.admin).await.unwrap();
                }
                Change::Permissions => {
                    let mut member = f.membership.clone().into_active_model();
                    member.permissions_version = Set(f.membership.permissions_version + 1);
                    member.update(&f.admin).await.unwrap();
                }
                Change::ChooseIcon => {
                    let mut person = f.adult.clone().into_active_model();
                    person.avatar_source = Set(1);
                    person.update(&f.admin).await.unwrap();
                }
                Change::Remove => avatar::remove_avatar(&f.admin, f.account.id).await,
                Change::Replace => {
                    avatar::set_avatar(
                        &f.admin,
                        f.account.id,
                        avatar::AvatarColumn::Key,
                        &uuid::Uuid::new_v4().to_string(),
                    )
                    .await
                }
                Change::Revoke => avatar::revoke_membership(f, &f.membership).await,
            }
            release.notify_one();
        };
        let request = server.get(path).add_header("cookie", cookie.as_str());
        let (response, ()) = tokio::join!(request, mutate);
        assert_eq!(response.status_code(), status, "{change:?}");
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
        assert_eq!(
            response.as_bytes().starts_with(b"\x89PNG"),
            status == StatusCode::OK
        );
        if matches!(change, Change::Expire) {
            let mut restored = session.clone().into_active_model();
            restored.expires_at = Set(session.expires_at);
            restored.update(&f.admin).await.unwrap();
        }
        if matches!(change, Change::ChooseIcon) {
            let mut person = f.adult.clone().into_active_model();
            person.avatar_source = Set(0);
            person.update(&f.admin).await.unwrap();
        }
    }
    storage.abort();
    subject.close().await;
    let calls = budget.calls(2);
    println!("account and person avatars: {calls:?}");
    close_page_server(boot, server, app).await;
    assert!(calls[0] <= 20 && calls[1] <= 21, "{calls:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn profile_omits_other_household_revoked_after_roster_read() {
    let app = Application::new().await;
    let f = &app.fixture;
    let other = f.foreign_household().await;
    let admin = f.admin.clone();
    let membership = people_read::membership(other.household.id, f.adult.id)
        .insert(&admin)
        .await
        .unwrap();
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let path = format!("/profile?household={}", f.household.slug);
    let (server, armed) = change_after_query(
        &app,
        "SELECT h.id, h.name, h.slug FROM households h JOIN household_memberships m",
        async move || {
            let mut row = membership.clone().into_active_model();
            row.status = Set("revoked".into());
            row.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
            row.permissions_version = Set(membership.permissions_version + 1);
            row.update(&admin).await.unwrap();
        },
    )
    .await;
    let initial = page_html(&server, &path, &cookie).await;
    let option = format!("<option value=\"{}\"", other.household.slug);
    assert!(initial.contains(&option));
    armed.store(true, Ordering::SeqCst);
    let changed = page_html(&server, &path, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(changed.contains(&format!("<option value=\"{}\"", f.household.slug)));
    assert!(!changed.contains(&other.household.slug));
    drop(server);
    other.close().await;
    app.close().await;
}

const SUPPORT_OWNERSHIP: &str = r#"ORDER BY "household_memberships"."household_id" ASC"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn account_only_profile_rechecks_session_after_platform_read() {
    let app = Application::new().await;
    let f = &app.fixture;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    avatar::revoke_membership(f, &f.membership).await;
    let session = fixture_browser_session(&app).await;
    let admin = f.admin.clone();
    let (server, armed) =
        change_after_query(&app, r#"LEFT JOIN "platform_admins""#, async move || {
            let mut expired = session.clone().into_active_model();
            expired.expires_at = Set(chrono::Utc::now() - chrono::Duration::seconds(1));
            expired.update(&admin).await.unwrap();
        })
        .await;
    let initial = page_html(&server, "/profile", &cookie).await;
    assert!(initial.contains(&f.account.email));
    assert!(!initial.contains("id=\"profile-notification-form\""));
    armed.store(true, Ordering::SeqCst);
    let denied = server
        .get("/profile")
        .add_header("cookie", cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::SEE_OTHER);
    assert_eq!(denied.header(header::LOCATION), "/login");
    assert!(!denied.text().contains(&f.account.email));
    assert!(!denied.text().contains("avatar_form_token"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scoped_profile_rechecks_membership_after_support_read() {
    let app = Application::new().await;
    let f = &app.fixture;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let path = format!("/profile?household={}", f.household.slug);
    let membership = f.membership.clone();
    let admin = f.admin.clone();
    let (server, armed) = change_after_query(&app, SUPPORT_OWNERSHIP, async move || {
        let mut row = membership.clone().into_active_model();
        row.status = Set("revoked".into());
        row.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
        row.permissions_version = Set(membership.permissions_version + 1);
        row.update(&admin).await.unwrap();
    })
    .await;
    let initial = page_html(&server, &path, &cookie).await;
    assert!(initial.contains("id=\"profile-notification-form\""));
    armed.store(true, Ordering::SeqCst);
    let denied = server
        .get(&path)
        .add_header("cookie", cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::NOT_FOUND);
    assert!(!denied.text().contains(&f.household.slug));
    assert!(!denied.text().contains("avatar_form_token"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn profile_omits_gravatar_withdrawn_during_notification_read() {
    assert_gravatar_withdrawn(r#"FROM "weekly_recap_preferences""#).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn profile_omits_gravatar_withdrawn_during_support_read() {
    assert_gravatar_withdrawn(SUPPORT_OWNERSHIP).await;
}

async fn assert_gravatar_withdrawn(query: &'static str) {
    use sha2::{Digest, Sha256};
    let app = Application::new().await;
    let f = &app.fixture;
    let admin = f.admin.clone();
    let mut account = f.account.clone().into_active_model();
    account.preferences = Set(json!({"gravatar_enabled":true}));
    let opted_in = account.update(&admin).await.unwrap();
    let digest = hex::encode(Sha256::digest(
        f.account.email.trim().to_lowercase().as_bytes(),
    ));
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (server, armed) = change_after_query(&app, query, async move || {
        let mut account = opted_in.clone().into_active_model();
        account.preferences = Set(json!({"gravatar_enabled":false}));
        account.update(&admin).await.unwrap();
    })
    .await;
    let initial = page_html(&server, "/profile", &cookie).await;
    assert!(initial.contains(&digest));
    armed.store(true, Ordering::SeqCst);
    let changed = page_html(&server, "/profile", &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(changed.contains("id=\"profile-notification-form\""));
    assert!(!changed.contains(&digest));
    drop(server);
    app.close().await;
}
