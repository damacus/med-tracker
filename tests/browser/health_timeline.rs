use crate::harness::{self, named};
use med_tracker::models::_entities::{
    accounts, health_event_entries, health_events, household_memberships, people,
};
use playwright_rs::expect;
use playwright_rs::protocol::{
    Animations, AriaRole, BrowserContextOptions, EmulateMediaOptions, FulfillOptions, Page,
    ReducedMotion, ScreenshotOptions, Viewport,
};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set};
use std::{
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Copy)]
enum Navigation {
    Superseded,
    Delivered,
}

async fn release_timeline_after(
    page: &Page,
    url: &str,
    pattern: &str,
    expected: &'static str,
    navigation: Navigation,
    change: impl Future<Output = ()>,
) {
    let (captured, mut observed) = tokio::sync::mpsc::unbounded_channel();
    let (delivered, mut delivery) = tokio::sync::mpsc::unbounded_channel();
    let release = Arc::new(tokio::sync::Notify::new());
    page.route(pattern, {
        let release = release.clone();
        let first = Arc::new(AtomicBool::new(true));
        move |route| {
            let captured = captured.clone();
            let delivered = delivered.clone();
            let release = release.clone();
            let first = first.clone();
            async move {
                if !first.swap(false, Ordering::Relaxed) {
                    return route.continue_(None).await;
                }
                let response = route.fetch(None).await.inspect_err(|error| {
                    let _ = captured.send(Err(error.to_string()));
                })?;
                let body = response.text()?;
                let _ = captured.send(Ok(response.status() == 200 && body.contains(expected)));
                release.notified().await;
                let result = route
                    .fulfill(
                        FulfillOptions::builder()
                            .status(200)
                            .content_type("text/html")
                            .body_string(body)
                            .build(),
                    )
                    .await;
                let _ = delivered.send(result);
                Ok(())
            }
        }
    })
    .await
    .unwrap();
    let (response, ()) = tokio::join!(page.goto(url, None), async {
        let captured = tokio::time::timeout(Duration::from_secs(15), observed.recv())
            .await
            .expect("The earlier timeline navigation must reach the test route")
            .expect("The intercepted response must send an outcome")
            .expect("The test route must fetch the earlier response");
        assert!(captured, "The earlier response must contain {expected}");
        change.await;
        release.notify_one();
    });
    if matches!(navigation, Navigation::Delivered) {
        assert_eq!(response.unwrap().unwrap().status(), 200);
        tokio::time::timeout(Duration::from_secs(15), delivery.recv())
            .await
            .expect("The test route must release the earlier document")
            .unwrap()
            .unwrap();
    }
    page.unroute(pattern).await.unwrap();
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn health_timeline_browser_restores_keyboard_position_without_cached_notes() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let account = accounts::Entity::find()
                    .filter(accounts::Column::Email.eq("persistence@example.test"))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                let membership = household_memberships::Entity::find()
                    .filter(household_memberships::Column::PersonId.eq(account.person_id))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                let now = chrono::Utc::now();
                let today = now.date_naive();
                let event = health_events::ActiveModel {
                    household_id: Set(membership.household_id),
                    person_id: Set(account.person_id),
                    event_kind: Set(0),
                    started_on: Set(today - chrono::Days::new(2)),
                    ended_on: Set(Some(today)),
                    title: Set("Fictional episode title".into()),
                    created_at: Set(now.naive_utc()),
                    updated_at: Set(now.naive_utc()),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                let text = "Fictional timeline source text";
                health_event_entries::ActiveModel {
                    portable_id: Set(uuid::Uuid::new_v4().to_string()),
                    household_id: Set(membership.household_id),
                    person_id: Set(account.person_id),
                    health_event_id: Set(event.id),
                    occurred_on: Set(today),
                    body: Set(text.into()),
                    created_at: Set(now.fixed_offset()),
                    recorded_by_membership_id: Set(Some(membership.id)),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                let history = format!(
                    "{}/profile/care-history/{}",
                    journey.origin, account.person_id
                );
                page.goto(&history, None).await.unwrap();
                page.get_by_role(AriaRole::Link, named("Health timeline"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Health timeline")))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_text(text, true))
                    .to_have_count(0)
                    .await
                    .unwrap();
                let directory = std::path::Path::new("docs/screenshots/health-timeline");
                std::fs::create_dir_all(directory).unwrap();
                page.emulate_media(EmulateMediaOptions::builder().reduced_motion(ReducedMotion::Reduce).build())
                    .await.unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    for theme in ["light", "dark"] {
                        harness::device_appearance(page, theme).await;
                        let contrast = page.get_by_role(AriaRole::Button, named("Apply filters"))
                            .evaluate::<f64>(r#"async button => {
                                await new Promise(requestAnimationFrame);
                                await Promise.allSettled(button.getAnimations().map(animation => animation.finished));
                                const context = document.createElement('canvas').getContext('2d');
                                const luminance = color => {
                                    context.fillStyle = color;
                                    context.fillRect(0, 0, 1, 1);
                                    const [r, g, b] = Array.from(context.getImageData(0, 0, 1, 1).data, byte => {
                                        const v = byte / 255;
                                        return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
                                    });
                                    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
                                };
                                const style = getComputedStyle(button);
                                const pair = [luminance(style.color), luminance(style.backgroundColor)];
                                return (Math.max(...pair) + 0.05) / (Math.min(...pair) + 0.05);
                            }"#, None::<()>).await.unwrap();
                        assert!(contrast >= 4.5, "{size} {theme} filter button contrast: {contrast}");
                        assert!(
                            page.evaluate::<bool>(
                                "() => document.documentElement.scrollWidth <= innerWidth",
                                None::<()>
                            )
                            .await
                            .unwrap()
                        );
                        page.screenshot_to_file(
                            &directory.join(format!("{size}-{theme}.png")),
                            ScreenshotOptions::builder().animations(Animations::Disabled).full_page(true).build(),
                        )
                        .await
                        .unwrap();
                    }
                    page.set_viewport_size(Viewport { width, height: 600 }).await.unwrap();
                    let visible = page.evaluate::<bool>(r#"async () => {
                        const row = [...document.querySelectorAll('[data-timeline-row]')].at(-1);
                        row.scrollIntoView({ block: 'center', behavior: 'instant' });
                        row.focus({ preventScroll: true });
                        await new Promise(requestAnimationFrame);
                        const header = document.querySelector('.shell-header').getBoundingClientRect();
                        const heading = document.querySelector('[data-timeline-header]').getBoundingClientRect();
                        const link = row.getBoundingClientRect();
                        const dock = document.querySelector('[data-mobile-shortcuts]');
                        const bottom = dock?.getClientRects().length ? dock.getBoundingClientRect().top : innerHeight;
                        return scrollY > 0 && heading.top >= header.bottom - 1 && link.top >= heading.bottom
                            && link.bottom <= bottom && document.activeElement === row;
                    }"#, None::<()>).await.unwrap();
                    assert!(visible, "{size} heading and focused row must clear the shared chrome");
                    page.screenshot_to_file(
                        &directory.join(format!("{size}-dark-scrolled.png")),
                        ScreenshotOptions::builder().animations(Animations::Disabled).build(),
                    ).await.unwrap();
                    page.evaluate::<bool>("() => { window.scrollTo({ top: 0, behavior: 'instant' }); return true; }", None::<()>).await.unwrap();
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                }

                page.get_by_role(AriaRole::Button, named("Show weights"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                let hide = page.get_by_role(AriaRole::Button, named("Hide weights"));
                expect(hide.clone()).to_be_visible().await.unwrap();
                hide.press("Enter", None).await.unwrap();
                expect(page.get_by_role(AriaRole::Button, named("Show weights")))
                    .to_be_visible()
                    .await
                    .unwrap();

                let first_week = page.url();
                page.get_by_role(AriaRole::Link, named("Previous week"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                let next_week = page.get_by_role(AriaRole::Link, named("Next week"));
                expect(next_week.clone()).to_be_visible().await.unwrap();
                assert_ne!(page.url(), first_week);
                next_week.press("Enter", None).await.unwrap();
                let tomorrow = today.succ_opt().unwrap().to_string();
                page.get_by_label("From", true)
                    .fill(&tomorrow, None)
                    .await
                    .unwrap();
                assert!(
                    !page
                        .locator("input[name=to]")
                        .evaluate::<bool>("input => input.checkValidity()", None::<()>)
                        .await
                        .unwrap()
                );
                page.get_by_role(AriaRole::Link, named("Reset filters"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                page.get_by_label("Record type", true)
                    .select_option("notes", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Apply filters"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                let entry = page.get_by_text("Journal entry", true);
                expect(entry.clone()).to_be_visible().await.unwrap();
                entry.press("Enter", None).await.unwrap();
                expect(page.get_by_text(text, true))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.go_back(None).await.unwrap();
                expect(entry.clone()).to_be_focused().await.unwrap();
                expect(page.get_by_text(text, true))
                    .to_have_count(0)
                    .await
                    .unwrap();
                assert!(page.url().contains("kind=notes"));

                let context = page.context().unwrap();
                context.set_offline(true).await.unwrap();
                let _ = page.go_forward(None).await;
                expect(page.get_by_text(text, true))
                    .to_have_count(0)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Navigation, named("Breadcrumb")))
                    .to_have_count(0)
                    .await
                    .unwrap();
                context.set_offline(false).await.unwrap();
                page.goto(&format!("{history}/timeline?kind=notes"), None)
                    .await
                    .unwrap();
                entry.press("Enter", None).await.unwrap();
                page.get_by_role(AriaRole::Navigation, named("Breadcrumb"))
                    .get_by_role(AriaRole::Link, named("Health timeline"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(entry).to_be_focused().await.unwrap();

                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/people/new",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                page.get_by_label("Name", true)
                    .fill("Synthetic timeline child", None)
                    .await
                    .unwrap();
                page.get_by_label("Date of Birth", true)
                    .fill("2021-01-01", None)
                    .await
                    .unwrap();
                page.locator("#person_type")
                    .select_option("minor", None)
                    .await
                    .unwrap();
                page.locator("#initial_guardian_declaration")
                    .check(None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Create Person"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Synthetic timeline child")))
                    .to_be_visible()
                    .await
                    .unwrap();
                let child = people::Entity::find()
                    .filter(people::Column::Name.eq("Synthetic timeline child"))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();

                page.goto(&format!("{}/households/persistence-fixture/people/{}/health", journey.origin, child.id), None).await.unwrap();
                page.get_by_role(AriaRole::Link, named("Referrals")).press("Enter", None).await.unwrap();
                expect(page.locator("main")).to_contain_text("Synthetic timeline child").await.unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Add referral"))).to_be_visible().await.unwrap();

                let old_path = format!("{history}/timeline?kind=notes");
                let new_path = format!(
                    "{}/profile/care-history/{}/timeline",
                    journey.origin, child.id
                );
                let routed_context = context
                    .browser()
                    .unwrap()
                    .new_context_with_options(
                        BrowserContextOptions::builder()
                            .service_workers("block".into())
                            .build(),
                    )
                    .await
                    .unwrap();
                routed_context
                    .add_cookies(&context.cookies(None).await.unwrap())
                    .await
                    .unwrap();
                let routed_page = routed_context.new_page().await.unwrap();
                release_timeline_after(&routed_page, &old_path, "**/timeline?kind=notes", "Journal entry", Navigation::Superseded, async {
                    let switched = routed_page.goto(&new_path, None).await.unwrap().unwrap();
                    assert_eq!(switched.status(), 200);
                }).await;
                expect(routed_page.get_by_text("Synthetic timeline child", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(routed_page.get_by_role(AriaRole::Navigation, named("Breadcrumb"))
                    .get_by_role(AriaRole::Link, named("Care history")))
                    .to_have_attribute("href", &format!("/profile/care-history/{}", child.id))
                    .await
                    .unwrap();
                expect(routed_page.get_by_text("Journal entry", true))
                    .to_have_count(0)
                    .await
                    .unwrap();

                let health = format!(
                    "{}/households/persistence-fixture/people/{}/health?locale=en",
                    journey.origin, account.person_id
                );
                page.goto(&health, None).await.unwrap();
                page.get_by_role(AriaRole::Link, named("Measurements")).press("Enter", None).await.unwrap();
                page.get_by_role(AriaRole::Link, named("Weight")).press("Enter", None).await.unwrap();
                page.get_by_role(AriaRole::Link, named("Record weight")).press("Enter", None).await.unwrap();
                page.locator("input[name=local]").fill(&format!("{today}T09:00"), None).await.unwrap();
                page.get_by_label("Weight", true).fill("77.63", None).await.unwrap();
                page.get_by_role(AriaRole::Button, named("Save reading")).press("Enter", None).await.unwrap();
                expect(page.locator("main dialog[open]")).to_have_count(0).await.unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Reading history"))).to_be_visible().await.unwrap();

                let weights = format!("{history}/timeline?kind=measurements");
                page.goto(&weights, None).await.unwrap();
                page.get_by_role(AriaRole::Button, named("Show weights")).press("Enter", None).await.unwrap();
                expect(page.get_by_text("77.63 kg", true)).to_be_visible().await.unwrap();
                release_timeline_after(&routed_page, &weights, "**/timeline?kind=measurements", "77.63 kg", Navigation::Delivered, async {
                    page.get_by_role(AriaRole::Button, named("Hide weights")).press("Enter", None).await.unwrap();
                    expect(page.get_by_role(AriaRole::Button, named("Show weights"))).to_be_visible().await.unwrap();
                }).await;
                expect(routed_page.get_by_text("Weight recorded", true)).to_be_visible().await.unwrap();
                expect(routed_page.get_by_role(AriaRole::Button, named("Show weights"))).to_be_visible().await.unwrap();
                assert!(!routed_page.content().await.unwrap().contains("77.63 kg"));

                page.goto(&format!("{}/account/security", journey.origin), None).await.unwrap();
                release_timeline_after(&routed_page, &old_path, "**/timeline?kind=notes", "Journal entry", Navigation::Delivered, async {
                    page.locator("#security form[action='/logout'] button").click(None).await.unwrap();
                    expect(page.get_by_role(AriaRole::Heading, named("Welcome back"))).to_be_visible().await.unwrap();
                }).await;
                expect(routed_page.locator("#timeline-unavailable")).to_be_visible().await.unwrap();
                expect(routed_page.get_by_role(AriaRole::Navigation, named("Breadcrumb")))
                    .to_have_count(0)
                    .await
                    .unwrap();
                assert!(!routed_page.content().await.unwrap().contains("Journal entry"));
                routed_context.close().await.unwrap();
            })
        },
    )
    .await;
}

pub(super) async fn check_delayed_referral_after_logout(page: &Page, origin: &str, detail: &str) {
    let context = page.context().unwrap();
    let isolated = context
        .browser()
        .unwrap()
        .new_context_with_options(
            BrowserContextOptions::builder()
                .service_workers("block".into())
                .build(),
        )
        .await
        .unwrap();
    isolated
        .add_cookies(&context.cookies(None).await.unwrap())
        .await
        .unwrap();
    let delayed = isolated.new_page().await.unwrap();
    page.goto(&format!("{origin}/account/security"), None)
        .await
        .unwrap();
    release_timeline_after(
        &delayed,
        detail,
        detail,
        "My fictional note",
        Navigation::Delivered,
        async {
            page.locator("#security form[action='/logout'] button")
                .click(None)
                .await
                .unwrap();
            expect(page.get_by_role(AriaRole::Heading, named("Welcome back")))
                .to_be_visible()
                .await
                .unwrap();
        },
    )
    .await;
    expect(delayed.locator("#referrals-unavailable"))
        .to_be_visible()
        .await
        .unwrap();
    assert!(
        !delayed
            .content()
            .await
            .unwrap()
            .contains("My fictional note")
    );
    isolated.close().await.unwrap();
}
