use super::*;

const OPERATION: &str = "/account/security/operation";

async fn signed_in(boot: &BootResult, email: &str) -> TestServer {
    let mut request = server(boot);
    request.save_cookies();
    let login = request
        .post("/api/auth/sign-in/email")
        .add_header("origin", boot.app_context.config.server.full_url())
        .json(&json!({"email":email,"password":"password"}))
        .await;
    assert_eq!(login.status_code(), 200);
    request
}

async fn passkey(fixture: &RequestFixture, suffix: &str) -> identity_passkey::Model {
    let now = Utc::now();
    identity_passkey::ActiveModel {
        user_id: Set(fixture.account.id),
        name: Set(Some("Shared label".into())),
        public_key: Set("synthetic-public-key".into()),
        credential_id: Set(fixture.credential(suffix)),
        counter: Set(7),
        device_type: Set("singleDevice".into()),
        backed_up: Set(false),
        credential: Set("{}".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await
    .unwrap()
}

async fn read(fixture: &RequestFixture, id: i64) -> Option<identity_passkey::Model> {
    identity_passkey::Entity::find_by_id(id)
        .one(&fixture.admin)
        .await
        .unwrap()
}

async fn token(request: &TestServer) -> String {
    let profile = request.get("/profile").await;
    assert_eq!(profile.status_code(), 200);
    profile_flow_field(&profile.text(), "/logout", "authenticity_token")
}

async fn rename(
    request: &TestServer,
    boot: &BootResult,
    csrf: &str,
    id: i64,
    name: &str,
) -> (u16, String) {
    let response = request
        .post(OPERATION)
        .add_header("origin", boot.app_context.config.server.full_url())
        .add_header("sec-fetch-site", "same-origin")
        .form(&[
            ("action", "rename_passkey"),
            ("target", &id.to_string()),
            ("name", name),
            ("authenticity_token", csrf),
        ])
        .await;
    assert!(!response.text().contains("synthetic-public-key"));
    (response.status_code().as_u16(), response.text())
}

#[tokio::test]
async fn passkey_name_updates_only_the_selected_label_and_escapes_the_fresh_listing() {
    let (fixture, boot) = boot_request_fixture().await;
    enable_completed_onboarding(&fixture, fixture.account.id).await;
    let first = passkey(&fixture, "first").await;
    let mut expected = passkey(&fixture, "second").await;
    let request = signed_in(&boot, &fixture.account.email).await;
    let csrf = token(&request).await;
    let before = request.get("/profile").await.text();
    let label = r#"Bureau "été" <em>clé</em>"#;
    let result = rename(&request, &boot, &csrf, expected.id, &format!("  {label}  ")).await;
    assert_eq!(result.0, 303);
    for index in 1..=2 {
        for action in ["Passkey name", "Rename passkey", "Remove passkey"] {
            let label = format!(r#"aria-label="{action}: Shared label ({index})""#);
            assert_eq!(before.matches(&label).count(), 1, "{label}");
        }
    }
    let saved = read(&fixture, expected.id).await.unwrap();
    expected.updated_at = saved.updated_at;
    expected.name = Some(label.to_owned());
    assert!(saved == expected);
    assert!(read(&fixture, first.id).await.unwrap() == first);
    let html = request.get("/profile").await.text();
    assert!(!html.contains("<em>clé</em>"));
    assert!(!html.contains(&saved.credential_id));
    {
        let page = scraper::Html::parse_document(&html);
        let select = scraper::Selector::parse("[data-passkey-id] strong").unwrap();
        assert!(
            page.select(&select)
                .any(|el| el.text().collect::<String>() == label)
        );
        let buttons = scraper::Selector::parse("[data-passkey-id] button[aria-label]").unwrap();
        assert!(page.select(&buttons).any(|el| {
            el.attr("aria-label")
                .is_some_and(|name| name.contains(label))
        }));
    }
    drop(request);
    close_request(fixture, boot).await;
}

#[tokio::test]
async fn passkey_name_requires_valid_profile_input_and_never_exposes_the_native_update() {
    let (fixture, boot) = boot_request_fixture().await;
    enable_completed_onboarding(&fixture, fixture.account.id).await;
    let original = passkey(&fixture, "validation").await;
    let request = signed_in(&boot, &fixture.account.email).await;
    let csrf = token(&request).await;
    let raw = request
        .post("/api/auth/passkey/update-passkey")
        .add_header("origin", boot.app_context.config.server.full_url())
        .json(&json!({"id":original.id.to_string(),"name":"Direct change"}))
        .await;
    assert_eq!(raw.status_code(), 403);
    assert!(!raw.text().contains(&original.credential_id));
    assert!(!raw.text().contains(&original.public_key));
    assert_eq!(
        rename(&request, &boot, "invalid", original.id, "Desk")
            .await
            .0,
        403
    );
    for name in ["", "   ", "\tDesk", "De\nsk", "Desk\r", &"x".repeat(101)] {
        assert_eq!(
            rename(&request, &boot, &csrf, original.id, name).await.0,
            400
        );
    }
    assert!(read(&fixture, original.id).await.unwrap() == original);
    assert_eq!(
        rename(&request, &boot, &csrf, original.id, &"x".repeat(100))
            .await
            .0,
        303
    );
    drop(request);
    close_request(fixture, boot).await;
}

#[tokio::test]
async fn passkey_name_stale_forms_cannot_cross_accounts_or_restore_removed_keys() {
    let (fixture, boot) = boot_request_fixture().await;
    enable_completed_onboarding(&fixture, fixture.account.id).await;
    enable_completed_onboarding(&fixture, fixture.foreign.account.id).await;
    let original = passkey(&fixture, "stale").await;
    let owner = signed_in(&boot, &fixture.account.email).await;
    let other = signed_in(&boot, &fixture.foreign.account.email).await;
    let owner_token = token(&owner).await;
    let other_token = token(&other).await;
    let stale = rename(&other, &boot, &owner_token, original.id, "Changed").await;
    assert!(matches!(stale.0, 400 | 403));
    let denied = rename(&other, &boot, &other_token, original.id, "Changed").await;
    assert_eq!(denied.0, 400);
    assert!(!denied.1.contains("Shared label"));
    assert!(!denied.1.contains(&original.credential_id));
    assert!(read(&fixture, original.id).await.unwrap() == original);
    let removed = owner
        .post("/api/auth/passkey/delete-passkey")
        .add_header("origin", boot.app_context.config.server.full_url())
        .json(&json!({"id":original.id.to_string()}))
        .await;
    assert_eq!(removed.status_code(), 200);
    assert_eq!(
        rename(&owner, &boot, &owner_token, original.id, "Changed").await,
        denied
    );
    assert!(read(&fixture, original.id).await.is_none());
    let remaining = passkey(&fixture, "remaining").await;
    let revoked = identity_session::Entity::update_many()
        .col_expr(identity_session::Column::Active, Expr::value(false))
        .filter(identity_session::Column::UserId.eq(fixture.account.id))
        .exec(&fixture.admin)
        .await
        .unwrap();
    assert!(revoked.rows_affected > 0);
    assert_ne!(
        rename(&owner, &boot, &owner_token, remaining.id, "Changed")
            .await
            .0,
        303
    );
    assert!(read(&fixture, remaining.id).await.unwrap() == remaining);
    drop((owner, other));
    close_request(fixture, boot).await;
}
