use playwright_rs::{
    expect,
    protocol::{Animations, AriaRole, ScreenshotOptions, Viewport},
};
use serde_json::{Value, json};

use crate::{
    accessibility_level_a::{assert_no_violations, audit},
    harness,
};

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn login_reuses_public_assets_on_a_second_visit() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let login = format!("{}/login", journey.origin);
                let mut visits = Vec::new();
                for _ in 0..2 {
                    journey.page.goto(&login, None).await.unwrap();
                    let transfers: Value = journey
                        .page
                        .evaluate(
                            r#"async () => {
                                await document.fonts.ready;
                                await document.querySelector(".login-illustration img").decode();
                                const metrics = () => ({requests: 0, bytes: 0, paths: []});
                                const totals = { all: metrics(), css: metrics(), fonts: metrics() };
                                for (const resource of performance.getEntriesByType("resource")) {
                                    const path = new URL(resource.name).pathname;
                                    if (!path.startsWith("/assets/") && !path.startsWith("/static/")) continue;
                                    const categories = [totals.all];
                                    if (path.endsWith(".css")) categories.push(totals.css);
                                    if (path.endsWith(".woff2")) categories.push(totals.fonts);
                                    for (const category of categories) {
                                        category.paths.push(path);
                                        if (resource.transferSize > 0) category.requests += 1;
                                        category.bytes += resource.transferSize;
                                    }
                                }
                                for (const category of Object.values(totals)) category.paths.sort();
                                return totals;
                            }"#,
                            None::<&()>,
                        )
                        .await
                        .unwrap();
                    visits.push(transfers);
                    journey.page.goto("about:blank", None).await.unwrap();
                }
                let [cold, warm] = visits.as_slice() else {
                    unreachable!("two login visits were measured")
                };
                println!("Login HTTP Resource Timing. Cold {cold}. Warm {warm}.");
                assert_eq!(cold["css"]["requests"], 1);
                assert_eq!(cold["fonts"]["requests"], 4);
                assert_eq!(cold["css"]["paths"], warm["css"]["paths"]);
                assert_eq!(cold["fonts"]["paths"], warm["fonts"]["paths"]);
                assert_eq!(warm["all"]["requests"], 0);
                assert_eq!(warm["all"]["bytes"], 0);
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn oidc_signin_error_remains_on_accessible_login_at_desktop_and_mobile_sizes() {
    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| {
        Box::pin(async move {
            let page = &journey.page;
            for (width, height) in [(1440, 1000), (390, 844)] {
                page.set_viewport_size(Viewport { width, height }).await.unwrap();
                page.goto(&format!("{}/login?error=state_mismatch", journey.origin), None).await.unwrap();
                let screen: Value = page.evaluate("() => ({url: location.href, title: document.title, text: document.body.innerText})", None::<&()>).await.unwrap();
                assert_eq!(page.locator("[role=alert]").count().await.unwrap(), 1, "{screen}");
                expect(page.locator("[role=alert]")).to_have_text("Your sign-in session expired or could not be verified. Please start sign-in again.").await.unwrap();
                expect(page.locator("form[action='/login']")).to_be_visible().await.unwrap();
                page.get_by_label("Email address", true).focus().await.unwrap();
                assert!(page.evaluate::<bool>("() => document.activeElement.id === 'email' && document.documentElement.scrollWidth <= innerWidth", None::<()>).await.unwrap());
                harness::capture(page, &format!("zitadel-signin-error-{width}")).await;
                let report = audit(page, &format!("zitadel-signin-error-{width}")).await;
                assert_no_violations(&[report]);
            }
            harness::sign_in(journey).await;
            page.goto(&format!("{}/login", journey.origin), None).await.unwrap();
            assert!(!page.url().contains("/login"));
            expect(page.locator("form[action='/login']")).to_have_count(0).await.unwrap();
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn login_images_follow_viewport_and_selected_appearance() {
    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| {
        Box::pin(async move {
            let page = &journey.page;
            page.goto(&format!("{}/login", journey.origin), None).await.unwrap();
            harness::device_appearance(page, "light").await;
            page.evaluate::<()>("() => localStorage.setItem('med-tracker-appearance', 'dark')", None::<()>).await.unwrap();
            page.reload(None).await.unwrap();
            let saved_source: String = page.evaluate(r#"async () => {
                const image = document.querySelector('[data-login-illustration] img');
                await image.decode();
                return image.currentSrc;
            }"#, None::<&()>).await.unwrap();
            assert!(saved_source.ends_with("login-med-illustration-light-desktop.webp"));
            assert_eq!(page.locator("[data-appearance-choice], [data-dialog-open='appearance-dialog'], a[href$='/profile']").count().await.unwrap(), 0);
            let directory = std::path::Path::new("docs/screenshots/login-reference");
            std::fs::create_dir_all(directory).unwrap();
            let mut observations = Vec::new();
            let mut audits = Vec::new();
            for (width, height) in [(1440, 1000), (768, 1000), (390, 844), (375, 844), (320, 844)] {
                page.set_viewport_size(Viewport { width, height }).await.unwrap();
                for appearance in ["light", "dark"] {
                    harness::device_appearance(page, appearance).await;
                    let observation: Value = page.evaluate(r#"async () => {
                        const image = document.querySelector('[data-login-illustration] img');
                        if (image) await image.decode();
                        const brand = document.querySelector('.login-brand')?.getBoundingClientRect();
                        const form = document.querySelector('.login-form-panel')?.getBoundingClientRect();
                        const card = getComputedStyle(document.querySelector('.shell-card'));
                        const passkey = getComputedStyle(document.querySelector('[data-passkey-login]'));
                        const surface = document.querySelector('.login-surface').getBoundingClientRect();
                        const resend = document.querySelector('a[href="/verify-account-resend"]');
                        const resendBounds = resend.getBoundingClientRect();
                        return {
                            appearanceControls: document.querySelectorAll('[data-dialog-open="appearance-dialog"], [data-appearance-choice]').length,
                            resendCentred: Math.abs((resendBounds.left + resendBounds.right) / 2 - (surface.left + surface.right) / 2) <= 1,
                            resendAlone: !resend.parentElement.querySelector('button'),
                            source: image?.currentSrc ?? '',
                            decorative: image?.alt === '',
                            loaded: Boolean(image?.naturalWidth),
                            desktop: Boolean(brand && form && brand.right <= form.left && brand.top < form.bottom && form.top < brand.bottom),
                            stacked: Boolean(brand && form && brand.bottom <= form.top),
                            fits: document.documentElement.scrollWidth <= innerWidth,
                            referenceBrand: Boolean(document.querySelector('[data-login-logo="mt"] use[href$="/auth-icons.svg#brand"]')),
                            benefitIcons: document.querySelectorAll('[data-login-benefit-icon]').length,
                            appHeader: Boolean(document.querySelector('.shell-header')),
                            fieldHeight: document.getElementById('email').getBoundingClientRect().height,
                            actionHeight: document.querySelector('form[action="/login"] button[type="submit"]').getBoundingClientRect().height,
                            footerBelowCard: Boolean(document.querySelector('.login-footer') && document.querySelector('.login-footer').getBoundingClientRect().top >= document.querySelector('.login-surface').getBoundingClientRect().bottom),
                            card: {background: card.backgroundColor, border: card.borderColor, shadow: card.boxShadow},
                            passkey: {border: passkey.borderColor, text: passkey.color}
                        };
                    }"#, None::<&()>).await.unwrap();
                    let size = if width <= 520 { "mobile" } else { "desktop" };
                    assert_ne!(observation["passkey"]["border"], observation["passkey"]["text"], "passkey outline should be softer than its text at {width}/{appearance}");
                    observations.push((width, appearance, size, observation));
                    audits.push(audit(page, &format!("login-layout-{width}-{appearance}")).await);
                    if width == 1440 || width == 375 {
                        page.evaluate::<()>("async () => { await document.fonts.ready; window.scrollTo(0, 0); }", None::<()>).await.unwrap();
                        page.screenshot_to_file(
                            &directory.join(format!("{size}-{appearance}.png")),
                            ScreenshotOptions::builder().animations(Animations::Disabled).full_page(true).build(),
                        ).await.unwrap();
                    }
                }
            }
            std::fs::create_dir_all("tmp/login-layout").unwrap();
            std::fs::write("tmp/login-layout/observations.json", serde_json::to_vec_pretty(&observations).unwrap()).unwrap();
            for (width, appearance, size, observation) in observations {
                let expected = format!("/images/auth/login-med-illustration-{appearance}-{size}.webp");
                assert!(observation["source"].as_str().unwrap().ends_with(&expected), "{width}/{appearance}: {observation}");
                assert_eq!(observation["loaded"], true);
                assert_eq!(observation["decorative"], true);
                assert_eq!(observation["fits"], true);
                assert_eq!(observation["referenceBrand"], true, "missing original MedTracker brand at {width}/{appearance}");
                assert_eq!(observation["benefitIcons"], 4);
                assert_eq!(observation["appHeader"], false);
                assert!(observation["fieldHeight"].as_f64().unwrap() >= if width >= 768 { 56.0 } else { 48.0 });
                assert!(observation["actionHeight"].as_f64().unwrap() >= if width >= 768 { 72.0 } else { 64.0 });
                assert_eq!(observation["footerBelowCard"], true);
                assert_eq!(observation["appearanceControls"], 0);
                assert_eq!(observation["resendCentred"], true);
                assert_eq!(observation["resendAlone"], true);
                assert_eq!(observation[if width >= 768 { "desktop" } else { "stacked" }], true);
            }
            assert_no_violations(&audits);
            let cdp = page.context().unwrap().new_cdp_session(page).await.unwrap();
            for appearance in ["dark", "light"] {
                cdp.send("Emulation.setEmulatedMedia", Some(json!({"features":[{"name":"prefers-color-scheme","value":appearance}]}))).await.unwrap();
                expect(page.locator("html")).to_have_attribute("data-theme", &format!("neutral-{appearance}")).await.unwrap();
                let source: String = page.evaluate(r#"async () => {
                    const image = document.querySelector('[data-login-illustration] img');
                    await image.decode();
                    return image.currentSrc;
                }"#, None::<&()>).await.unwrap();
                assert!(source.ends_with(&format!("login-med-illustration-{appearance}-mobile.webp")));
            }
            page.get_by_label("Email address", true).fill("persistence@example.test", None).await.unwrap();
            page.get_by_label("Password", true).fill("password", None).await.unwrap();
            page.get_by_role(AriaRole::Button, harness::named("Sign in")).press("Enter", None).await.unwrap();
            expect(page.get_by_role(AriaRole::Button, harness::named("Open household: Synthetic household")))
                .to_be_visible().await.unwrap();
            expect(page.locator("a[href='/profile#security']")).to_have_count(0).await.unwrap();
            expect(page.get_by_role(AriaRole::Link, harness::named("Profile"))).to_be_visible().await.unwrap();
            page.get_by_role(AriaRole::Button, harness::named("Open household: Synthetic household"))
                .click(None).await.unwrap();
            page.goto(&format!("{}/profile#look-and-feel", journey.origin), None).await.unwrap();
            expect(page.locator("html")).to_have_attribute("data-theme", "default-dark").await.unwrap();
            page.locator("#appearance-dialog > summary").press("Enter", None).await.unwrap();
            expect(page.locator("[data-appearance-choice='light']")).to_be_visible().await.unwrap();
            page.locator("[data-appearance-choice='light']").press("Enter", None).await.unwrap();
            expect(page.locator("html")).to_have_attribute("data-theme", "default-light").await.unwrap();
            page.goto(&format!("{}/households/persistence-fixture/medications", journey.origin), None).await.unwrap();
            expect(page.locator("html")).to_have_attribute("data-theme", "default-light").await.unwrap();
            assert_eq!(page.locator("[data-appearance-choice], [data-dialog-open='appearance-dialog']").count().await.unwrap(), 0);
            page.goto(&format!("{}/profile#security", journey.origin), None).await.unwrap();
            page.locator("#security form[action='/logout'] button").click(None).await.unwrap();
            expect(page.locator("form[action='/login']")).to_be_visible().await.unwrap();
            harness::device_appearance(page, "dark").await;
            expect(page.locator("html")).to_have_attribute("data-theme", "neutral-dark").await.unwrap();
            let saved: String = page.evaluate("() => localStorage.getItem('med-tracker-appearance')", None::<&()>).await.unwrap();
            assert_eq!(saved, "light");
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn sign_in_household_chooser_opens_the_focused_household() {
    use med_tracker::models::_entities::household_memberships;
    use sea_orm::{ActiveValue::Set, EntityTrait};

    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                crate::fixtures::seed_foreign_household(&journey.admin, 72050).await;
                let now = chrono::Utc::now().naive_utc();
                household_memberships::Entity::insert(household_memberships::ActiveModel {
                    id: Set(74050),
                    household_id: Set(72050),
                    person_id: Set(73001),
                    role: Set("administrator".into()),
                    joined_at: Set(now),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                })
                .exec(&journey.admin)
                .await
                .unwrap();

                let page = &journey.page;
                page.goto(&format!("{}/login", journey.origin), None)
                    .await
                    .unwrap();
                page.get_by_label("Email address", true)
                    .fill("persistence@example.test", None)
                    .await
                    .unwrap();
                page.get_by_label("Password", true)
                    .fill("password", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, harness::named("Sign in"))
                    .press("Enter", None)
                    .await
                    .unwrap();

                let name = "Open household: Other care household";
                expect(page.get_by_role(AriaRole::Button, harness::named(name)))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_role(
                    AriaRole::Button,
                    harness::named("Open household: Synthetic household"),
                ))
                .to_be_visible()
                .await
                .unwrap();

                let directory = std::path::Path::new("docs/screenshots/sign-in-household-chooser");
                std::fs::create_dir_all(directory).unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    for appearance in ["light", "dark"] {
                        harness::device_appearance(page, appearance).await;
                        assert!(
                            page.evaluate::<bool>(
                                "() => document.documentElement.scrollWidth <= innerWidth",
                                None::<&()>
                            )
                            .await
                            .unwrap()
                        );
                        page.screenshot_to_file(
                            &directory.join(format!("{size}-{appearance}.png")),
                            ScreenshotOptions::builder()
                                .animations(Animations::Disabled)
                                .full_page(true)
                                .build(),
                        )
                        .await
                        .unwrap();
                    }
                }

                page.locator("#main").focus().await.unwrap();
                page.keyboard().press("Tab", None).await.unwrap();
                let focused: String = page
                    .evaluate(
                        "() => document.activeElement.getAttribute('aria-label') ?? ''",
                        None::<&()>,
                    )
                    .await
                    .unwrap();
                page.screenshot_to_file(&directory.join("mobile-dark-keyboard.png"), None)
                    .await
                    .unwrap();
                assert_eq!(
                    focused, name,
                    "the first tab stop within main should open the first household"
                );
                page.keyboard().press("Enter", None).await.unwrap();
                expect(page.locator("#dashboard"))
                    .to_be_visible()
                    .await
                    .unwrap();
                assert!(
                    page.url()
                        .ends_with("/households/other-care-72050/dashboard"),
                    "{}",
                    page.url()
                );
            })
        },
    )
    .await;
}
