use super::Issuer;
use crate::signed_in_page::{
    PageQueryBudget, boot_page_server, close_page_server, fixture_browser_session,
};
use crate::{Application, household_memberships, platform};
use axum::http::{StatusCode, header};
use loco_rs::TestServer;
use sea_orm::{ActiveModelTrait, IntoActiveModel, Set};
use serde_json::json;

const SECURITY: &str = "/account/security";
const KEYS: &str = "/account/security/keys";
const PENDING: &str = "/account/security/email/pending";
const LINK: &str = "/account/security/provider/link";
const KEY_FLOW: &str = "/account/security/keys?profile_flow=keys";
const FLOW_ACCEPT: &str = "text/vnd.medtracker.profile-flow+html";
const FORMS: [(&str, &str); 5] = [
    ("/account/security/email", "name=\"new_email\""),
    ("/account/security/password", "name=\"new_password\""),
    ("/account/security/passkey", "data-add-passkey"),
    ("/account/security/totp", "id=\"totp-password\""),
    (LINK, "data-profile-external"),
];

async fn check_signed_out(server: &TestServer, cookie: Option<&str>) {
    for (path, fragment) in [SECURITY, KEYS, KEY_FLOW]
        .into_iter()
        .chain(FORMS.map(|(path, _)| path))
        .map(|path| (path, false))
        .chain([(KEY_FLOW, true)])
    {
        let mut request = server.get(path);
        if fragment {
            request = request.add_header(header::ACCEPT, FLOW_ACCEPT);
        }
        if let Some(cookie) = cookie {
            request = request.add_header(header::COOKIE, cookie);
        }
        let response = request.await;
        assert_eq!(response.status_code(), StatusCode::SEE_OTHER, "{path}");
        assert_eq!(response.header(header::LOCATION), "/login");
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
    }
    let pending = server.get(PENDING).await;
    assert_eq!(pending.status_code(), StatusCode::OK);
    assert_eq!(pending.header(header::CACHE_CONTROL), "no-store");
    assert!(!pending.text().contains("name=\"new_email\""));
}

async fn key_household(app: &Application, index: usize) -> household_memberships::Model {
    let label = format!("security-{index}");
    let household = platform::household(app, &label, &label).await;
    let now = chrono::Utc::now().naive_utc();
    household_memberships::ActiveModel {
        household_id: Set(household.id),
        person_id: Set(app.fixture.adult.id),
        role: Set("member".into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap()
}

#[tokio::test]
async fn account_security_without_a_provider_hides_linking() {
    let app =
        Application::new_configured(Some("synthetic-dose-occurrence-signing-key"), |settings| {
            settings.as_object_mut().unwrap().remove("oidc");
        })
        .await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let anonymous = server.get(LINK).await;
    assert_eq!(anonymous.status_code(), StatusCode::NOT_FOUND);
    let budget = PageQueryBudget::new();
    let response = budget
        .measure(async { server.get(LINK).add_header(header::COOKIE, cookie).await })
        .await;
    assert_eq!(response.status_code(), StatusCode::NOT_FOUND);
    assert!(!response.text().contains("data-profile-external"));
    let calls = budget.calls(1);
    println!("Account security provider unavailable callbacks {calls:?}");
    close_page_server(boot, server, app).await;
    assert!(calls[0] <= 5);
}

#[tokio::test]
async fn account_security_forms_and_profile_keys_follow_the_live_session() {
    let issuer = Issuer::new().await;
    let origin = issuer.state.origin.clone();
    let app = Application::new_configured(
        Some("synthetic-dose-occurrence-signing-key"),
        move |settings| {
            settings["oidc"] = json!({
                "issuer_url": origin, "provider_name": "Example Identity",
                "client_id": "native-test-client", "client_secret": "password"
            });
        },
    )
    .await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    check_signed_out(&server, None).await;
    let budget = PageQueryBudget::new();
    for path in [SECURITY, KEYS] {
        let response = budget
            .measure(async {
                server
                    .get(path)
                    .add_header(header::COOKIE, cookie.as_str())
                    .await
            })
            .await;
        assert_eq!(response.status_code(), StatusCode::SEE_OTHER);
        assert_eq!(response.header(header::LOCATION), "/profile#security");
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
    }
    for (path, marker) in FORMS
        .into_iter()
        .chain([(PENDING, "data-profile-flow-done")])
    {
        let response = budget
            .measure(async {
                server
                    .get(path)
                    .add_header(header::COOKIE, cookie.as_str())
                    .await
            })
            .await;
        assert_eq!(response.status_code(), StatusCode::OK, "{path}");
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
        assert!(response.text().contains(marker), "{path}");
        if path == LINK {
            assert!(response.text().contains("Example Identity"));
        }
        if path == PENDING {
            assert!(!response.text().contains("name=\"new_email\""));
        }
    }
    let routes = budget.calls(8);
    println!(
        "Security, keys, email, password, passkey, TOTP, provider, pending callbacks {routes:?}"
    );
    let key_budget = PageQueryBudget::new();
    let excluded = key_household(&app, 0).await;
    let mut inactive = excluded.clone().into_active_model();
    inactive.status = Set("suspended".into());
    inactive.update(&app.fixture.admin).await.unwrap();
    let mut eligible = vec![app.fixture.household.id];
    for size in [1, 10] {
        while eligible.len() < size {
            eligible.push(key_household(&app, eligible.len()).await.household_id);
        }
        let response = key_budget
            .measure(async {
                server
                    .get(KEY_FLOW)
                    .add_header(header::COOKIE, cookie.as_str())
                    .add_header(header::ACCEPT, FLOW_ACCEPT)
                    .await
            })
            .await;
        assert_eq!(response.status_code(), StatusCode::OK);
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
        let body = response.text();
        assert!(body.contains("data-flow-kind=\"keys\""));
        assert!(!body.contains("<html"));
        assert!(body.contains("name=\"authenticity_token\""));
        let option = |id: i64| body.contains(&format!("name=\"household_{id}\""));
        assert!(eligible.iter().copied().all(option));
        assert!(!option(excluded.household_id));
        assert_eq!(body.matches("name=\"household_").count(), size);
    }
    let keys = key_budget.calls(2);
    println!("Profile key flow callbacks for one and ten eligible households {keys:?}");
    let mut session = fixture_browser_session(&app).await.into_active_model();
    session.active = Set(false);
    session.update(&app.fixture.admin).await.unwrap();
    check_signed_out(&server, Some(&cookie)).await;
    close_page_server(boot, server, app).await;
    assert_eq!(keys[0], keys[1]);
    assert!(routes[..7].iter().all(|&calls| calls <= 10));
    assert!(routes[7] <= 5);
    assert!(keys[0] <= 31);
}
