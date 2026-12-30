use med_tracker::models::entities::{identity_passkey, identity_session, identity_verification};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, Set,
    sea_query::Expr,
};

use super::*;

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn native_passkey_enrolment_recovers_after_signing_in_again() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let page = &journey.page;
                let cdp = page.context().unwrap().new_cdp_session(page).await.unwrap();
                cdp.send("WebAuthn.enable", Some(json!({"enableUI": false})))
                    .await
                    .unwrap();
                cdp.send(
                    "WebAuthn.addVirtualAuthenticator",
                    Some(json!({"options": {
                        "protocol": "ctap2", "transport": "internal", "hasResidentKey": true,
                        "hasUserVerification": true, "isUserVerified": true,
                        "automaticPresenceSimulation": true
                    }})),
                )
                .await
                .unwrap();
                harness::sign_in(journey).await;
                age_registration_session(journey).await;
                page.goto(
                    &format!(
                        "{}/profile?household=persistence-fixture#security",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                page.get_by_role(AriaRole::Link, named("Add passkey"))
                    .click(None)
                    .await
                    .unwrap();
                submit_registration(page).await;
                expect(page.get_by_role(AriaRole::Button, named("Sign in again")))
                    .to_be_visible()
                    .await
                    .unwrap();
                for appearance in ["light", "dark"] {
                    harness::device_appearance(page, appearance).await;
                    capture_sizes(page, &format!("passkey-sign-in-again-{appearance}")).await;
                }
                sign_in_again(page).await;

                let _: Value = page
                    .evaluate(
                        r#"() => {
                const create = navigator.credentials.create.bind(navigator.credentials);
                navigator.credentials.create = async options => {
                    await new Promise(resolve => { window.resumePasskeyRegistration = resolve; });
                    return create(options);
                };
            }"#,
                        None::<&()>,
                    )
                    .await
                    .unwrap();
                submit_registration(page).await;
                page.wait_for_function("() => Boolean(window.resumePasskeyRegistration)", None)
                    .await
                    .unwrap();
                age_registration_session(journey).await;
                let _: Value = page
                    .evaluate("() => window.resumePasskeyRegistration()", None::<&()>)
                    .await
                    .unwrap();
                let passkeys = || {
                    identity_passkey::Entity::find()
                        .filter(identity_passkey::Column::UserId.eq(71001))
                        .count(&journey.admin)
                };
                expect(page.get_by_role(AriaRole::Button, named("Sign in again")))
                    .to_be_visible()
                    .await
                    .unwrap();
                assert_eq!(passkeys().await.unwrap(), 0);
                sign_in_again(page).await;

                submit_registration(page).await;
                expect(page.get_by_text("Recovered passkey", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                assert!(
                    page.url()
                        .ends_with("/profile?household=persistence-fixture#security")
                );
                assert_eq!(passkeys().await.unwrap(), 1);
                sign_out(page).await;
                page.get_by_role(AriaRole::Button, named("Sign in with a passkey"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(
                    AriaRole::Button,
                    named("Open household: Synthetic household"),
                ))
                .to_be_visible()
                .await
                .unwrap();
                assert!(native_session(page).await["session"].is_object());
            })
        },
    )
    .await;
}

async fn age_registration_session(journey: &harness::Journey) {
    let session = native_session(&journey.page).await;
    let id = session["session"]["id"]
        .as_str()
        .unwrap()
        .parse::<i64>()
        .unwrap();
    let result = identity_session::Entity::update_many()
        .col_expr(
            identity_session::Column::CreatedAt,
            Expr::value(chrono::Utc::now() - chrono::Duration::days(2)),
        )
        .filter(identity_session::Column::Id.eq(id))
        .exec(&journey.admin)
        .await
        .unwrap();
    assert_eq!(result.rows_affected, 1);
}

async fn sign_in_again(page: &Page) {
    let button = page.get_by_role(AriaRole::Button, named("Sign in again"));
    expect(page.locator("[data-registration-error]"))
        .to_be_focused()
        .await
        .unwrap();
    page.keyboard().press("Tab", None).await.unwrap();
    expect(button).to_be_focused().await.unwrap();
    page.keyboard().press("Enter", None).await.unwrap();
    expect(page.get_by_role(AriaRole::Heading, named("Welcome back")))
        .to_be_visible()
        .await
        .unwrap();
    assert_signed_out(page).await;
    page.get_by_label("Email address", true)
        .fill("persistence@example.test", None)
        .await
        .unwrap();
    page.get_by_label("Password", true)
        .fill("password", None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Sign in"))
        .click(None)
        .await
        .unwrap();
    expect(page.get_by_role(AriaRole::Button, named("Register Passkey")))
        .to_be_enabled()
        .await
        .unwrap();
    assert!(
        page.url()
            .ends_with("/profile?panel=passkey&household=persistence-fixture#security")
    );
}

async fn submit_registration(page: &Page) {
    page.get_by_label("Passkey name", true)
        .fill("Recovered passkey", None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Register Passkey"))
        .click(None)
        .await
        .unwrap();
}

#[derive(Clone, Copy)]
enum Rejection {
    Stale,
    Expired,
    Reused,
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn native_passkey_stale_challenge_is_denied_and_can_retry() {
    rejected_challenge(Rejection::Stale).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn native_passkey_expired_challenge_is_denied_and_can_retry() {
    rejected_challenge(Rejection::Expired).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn native_passkey_reused_challenge_is_denied_and_can_retry() {
    rejected_challenge(Rejection::Reused).await;
}

async fn rejected_challenge(rejection: Rejection) {
    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| {
        Box::pin(async move {
            register_and_sign_out(journey).await;
            let page = &journey.page;
            let context = page.context().unwrap();
            hold_verification(page, &Value::Null).await;
            let button = page.get_by_role(AriaRole::Button, named("Sign in with a passkey"));
            button.focus().await.unwrap();
            page.keyboard().press("Enter", None).await.unwrap();
            page.wait_for_function("() => Boolean(window.heldPasskey)", None).await.unwrap();
            let held: Value = page.evaluate("() => window.heldPasskey", None::<&()>).await.unwrap();
            assert_eq!(held["signed"], true);
            assert_eq!(held["userVerified"], true);
            let original_cookie = context.cookies(None).await.unwrap().into_iter()
                .find(|cookie| cookie.name.ends_with("better-auth-passkey"))
                .expect("native challenge cookie");
            match rejection {
                Rejection::Stale => {
                    let fresh: Value = page.evaluate(r#"async () => {
                        const response = await fetch('/api/auth/passkey/generate-authenticate-options');
                        return {status: response.status, options: await response.json()};
                    }"#, None::<&()>).await.unwrap();
                    assert_eq!(fresh["status"], 200);
                    assert_ne!(fresh["options"]["challenge"], held["challenge"]);
                    let current_cookie = context.cookies(None).await.unwrap().into_iter()
                        .find(|cookie| cookie.name == original_cookie.name).unwrap();
                    assert_ne!(current_cookie.value, original_cookie.value);
                }
                Rejection::Expired => expire_challenge(journey, held["challenge"].as_str().unwrap()).await,
                Rejection::Reused => {}
            }
            let _: Value = page.evaluate("() => window.releasePasskey()", None::<&()>).await.unwrap();
            if matches!(rejection, Rejection::Reused) {
                expect(page.get_by_role(AriaRole::Button, named("Open household: Synthetic household")))
                    .to_be_visible().await.unwrap();
                page.goto(&format!("{}/account/security", journey.origin), None).await.unwrap();
                sign_out(page).await;
                hold_verification(page, &held["assertion"]).await;
                page.get_by_role(AriaRole::Button, named("Sign in with a passkey")).click(None).await.unwrap();
                page.wait_for_function("() => Boolean(window.heldPasskey)", None).await.unwrap();
                context.add_cookies(&[original_cookie]).await.unwrap();
                let _: Value = page.evaluate("() => window.releasePasskey()", None::<&()>).await.unwrap();
            }
            expect(page.get_by_role(AriaRole::Alert, None))
                .to_contain_text("Try again or use another sign-in method").await.unwrap();
            expect(page.get_by_role(AriaRole::Button, named("Sign in with a passkey")))
                .to_be_enabled().await.unwrap();
            let status: u16 = page.evaluate("() => window.passkeyStatus", None::<&()>).await.unwrap();
            assert_eq!(status, 400, "native challenge rejection");
            let error: String = page.evaluate("() => window.passkeyError", None::<&()>).await.unwrap();
            assert_eq!(error, match rejection {
                Rejection::Stale => "AUTHENTICATION_FAILED",
                Rejection::Expired | Rejection::Reused => "CHALLENGE_NOT_FOUND",
            });
            assert_signed_out(page).await;
            assert_eq!(identity_session::Entity::find()
                .filter(identity_session::Column::UserId.eq(71001))
                .filter(identity_session::Column::Active.eq(true))
                .count(&journey.admin).await.unwrap(), 0, "rejection created a stored session");
            let name = match rejection {
                Rejection::Stale => "stale-passkey-error",
                Rejection::Expired => "expired-passkey-error",
                Rejection::Reused => "reused-passkey-error",
            };
            capture_sizes(page, name).await;
            let _: Value = page.evaluate("() => window.restorePasskeyFetch()", None::<&()>).await.unwrap();
            let button = page.get_by_role(AriaRole::Button, named("Sign in with a passkey"));
            button.focus().await.unwrap();
            page.keyboard().press("Enter", None).await.unwrap();
            expect(page.get_by_role(AriaRole::Button, named("Open household: Synthetic household")))
                .to_be_visible().await.unwrap();
            assert!(native_session(page).await["session"].is_object());
        })
    }).await;
}

async fn hold_verification(page: &Page, replay: &Value) {
    page.wait_for_load_state(None).await.unwrap();
    let _: Value = page.evaluate(r#"replay => {
        const fetch = window.fetch.bind(window);
        window.restorePasskeyFetch = () => { window.fetch = fetch; };
        window.fetch = async (...args) => {
            if (!String(args[0]).endsWith('/passkey/verify-authentication')) return fetch(...args);
            const assertion = replay ?? JSON.parse(args[1].body).response;
            args[1].body = JSON.stringify({response: assertion});
            const decode = value => atob(value.replaceAll('-', '+').replaceAll('_', '/'));
            window.heldPasskey = {
                assertion,
                challenge: JSON.parse(decode(assertion.response.clientDataJSON)).challenge,
                signed: Boolean(assertion.response.signature),
                userVerified: Boolean(decode(assertion.response.authenticatorData).charCodeAt(32) & 4)
            };
            await new Promise(resolve => { window.releasePasskey = resolve; });
            const response = await fetch(...args);
            window.passkeyStatus = response.status;
            if (!response.ok) window.passkeyError = (await response.clone().json()).code;
            return response;
        };
    }"#, Some(replay)).await.unwrap();
}

async fn expire_challenge(journey: &harness::Journey, challenge: &str) {
    let records = identity_verification::Entity::find()
        .filter(identity_verification::Column::Value.contains(challenge))
        .all(&journey.admin)
        .await
        .unwrap();
    assert_eq!(records.len(), 1, "must identify only the held challenge");
    let mut record = records.into_iter().next().unwrap().into_active_model();
    record.expires_at = Set(chrono::Utc::now() - chrono::Duration::seconds(1));
    record.update(&journey.admin).await.unwrap();
}
