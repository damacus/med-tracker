use super::*;

async fn finish_operation(page: &Page) {
    page.locator("[data-flow-outcome=complete] [data-profile-flow-done]")
        .press("Enter", None)
        .await
        .unwrap();
    assert_profile_security(page).await;
}

async fn open_security_with_passkey(journey: &harness::Journey) {
    let page = &journey.page;
    page.wait_for_load_state(None).await.unwrap();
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
    page.goto(&format!("{}/account/security", journey.origin), None)
        .await
        .unwrap();
    assert_profile_security(page).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn native_passkey_name_survives_reload_and_removal_prevents_sign_in() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                register_and_sign_out(journey).await;
                open_security_with_passkey(journey).await;
                let page = &journey.page;
                expect(page.get_by_text("Fresh journey key", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                for appearance in ["light", "dark"] {
                    harness::device_appearance(page, appearance).await;
                    capture_sizes_at(
                        page,
                        &format!("rename-passkey-{appearance}"),
                        Some("[data-passkey-id]"),
                    )
                    .await;
                }
                let input = page.get_by_role(
                    AriaRole::Textbox,
                    named("Passkey name: Fresh journey key (1)"),
                );
                input.fill("Discarded name", None).await.unwrap();
                page.reload(None).await.unwrap();
                expect(page.get_by_text("Fresh journey key", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                input.fill("Travel key", None).await.unwrap();
                let action_is_url: bool = page
                    .evaluate(
                        "() => [...document.querySelectorAll('[data-passkey-id] form')].every(form => typeof form.action === 'string')",
                        None::<&()>,
                    )
                    .await
                    .unwrap();
                assert!(action_is_url, "passkey operation masks the profile form URL");
                page.get_by_role(
                    AriaRole::Button,
                    named("Rename passkey: Fresh journey key (1)"),
                )
                .press("Enter", None)
                .await
                .unwrap();
                finish_operation(page).await;
                expect(page.get_by_text("Travel key", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.reload(None).await.unwrap();
                expect(page.get_by_text("Travel key", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_text("Fresh journey key", true))
                    .to_be_hidden()
                    .await
                    .unwrap();
                sign_out(page).await;
                open_security_with_passkey(journey).await;
                page.get_by_role(AriaRole::Button, named("Remove passkey: Travel key (1)"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                finish_operation(page).await;
                expect(page.get_by_text("No passkeys yet.", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                sign_out(page).await;
                page.wait_for_load_state(None).await.unwrap();
                page.get_by_role(AriaRole::Button, named("Sign in with a passkey"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Alert, None))
                    .to_contain_text("Unable to use this passkey")
                    .await
                    .unwrap();
                assert_signed_out(page).await;
            })
        },
    )
    .await;
}
