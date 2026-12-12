use crate::harness;
use playwright_rs::{
    expect, expect_page,
    protocol::{Animations, ScreenshotOptions, Viewport},
};

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_timeline_accessibility_and_reflow() {
    harness::journey(Viewport { width: 1280, height: 1000 }, |journey| {
        Box::pin(async move {
            crate::dashboard_timeline::seed_medication(journey, 80007, "Synthetic medicine with a long formulation name and a clearly readable strength").await;
            let times = ["00:00", "12:00", "23:59"].map(str::to_string);
            crate::dashboard_timeline::seed_schedule(journey, 80007, 73001, &times).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            let directory = std::path::Path::new("docs/screenshots/dashboard-timeline");
            std::fs::create_dir_all(directory).unwrap();
            let engine = std::fs::read_to_string("node_modules/axe-core/axe.min.js").unwrap();
            for (size, width, height) in [("desktop", 1280, 1000), ("mobile", 390, 844), ("reflow", 320, 700)] {
                page.set_viewport_size(Viewport { width, height }).await.unwrap();
                page.goto(&format!("{}/households/persistence-fixture/dashboard?dashboard_person_id=all", journey.origin), None).await.unwrap();
                expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
                expect(page.locator("#dashboard ol[data-dashboard-timeline]")).to_be_visible().await.unwrap();
                for appearance in ["light", "dark"] {
                    harness::device_appearance(page, appearance).await;
                    page.evaluate::<()>("async () => { await document.fonts.ready; }", None::<()>).await.unwrap();
                    page.wait_for_function("() => document.getAnimations().every(animation => animation.playState !== 'running' || !Number.isFinite(animation.effect?.getComputedTiming().endTime))", None).await.unwrap();
                    let fits = page.evaluate::<bool>("() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('#dashboard a.btn')].filter(a => a.getClientRects().length).every(a => a.getBoundingClientRect().height >= 44)", None::<()>).await.unwrap();
                    assert!(fits, "dashboard must reflow and retain touch targets at {width}px in {appearance}");
                    page.add_script_tag(Some(playwright_rs::protocol::AddScriptTagOptions::builder().content(engine.clone()).build())).await.unwrap();
                    let violations: serde_json::Value = page.evaluate("async () => { const r = await axe.run(document.querySelector('#dashboard'), {runOnly: {type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']}}); return r.violations; }", None::<&()>).await.unwrap();
                    assert_eq!(violations, serde_json::json!([]), "dashboard accessibility violations at {width}px in {appearance}: {violations}");
                    let menu = page.locator(".dashboard-timeline-row .dashboard-row-menu").first();
                    menu.locator("summary").press("Enter", None).await.unwrap();
                    menu.evaluate::<()>("async node => { await Promise.all(node.getAnimations({subtree: true}).map(animation => animation.finished.catch(() => {}))); }", None::<()>).await.unwrap();
                    let opacity: String = menu.locator(".dropdown-content").evaluate("node => getComputedStyle(node).opacity", None::<&()>).await.unwrap();
                    assert_eq!(opacity, "1", "open menu must finish its appearance animation before contrast auditing");
                    let violations: serde_json::Value = page.evaluate("async () => { const r = await axe.run(document.querySelector('#dashboard'), {runOnly: {type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']}}); return r.violations; }", None::<&()>).await.unwrap();
                    assert_eq!(violations, serde_json::json!([]), "open secondary-menu accessibility violations at {width}px in {appearance}: {violations}");
                    page.keyboard().press("Escape", None).await.unwrap();
                    expect(menu.locator("summary")).to_be_focused().await.unwrap();
                    if size != "reflow" {
                        page.screenshot_to_file(&directory.join(format!("{size}-{appearance}.png")), ScreenshotOptions::builder().animations(Animations::Disabled).full_page(true).build()).await.unwrap();
                    }
                }
            }
            page.set_viewport_size(Viewport { width: 360, height: 800 }).await.unwrap();
            page.evaluate::<()>("() => { localStorage.setItem('med-tracker-theme', 'serene-sage'); localStorage.setItem('med-tracker-appearance', 'dark'); }", None::<()>).await.unwrap();
            page.reload(None).await.unwrap();
            expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
            expect(page.locator("html")).to_have_attribute("data-theme", "serene-sage-dark").await.unwrap();
            page.add_script_tag(Some(playwright_rs::protocol::AddScriptTagOptions::builder().content(engine).build())).await.unwrap();
            let violations: serde_json::Value = page.evaluate("async () => { const r = await axe.run(document.querySelector('#dashboard'), {runOnly: {type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']}}); return r.violations; }", None::<&()>).await.unwrap();
            assert_eq!(violations, serde_json::json!([]), "saved-palette accessibility violations: {violations}");
            page.screenshot_to_file(&directory.join("mobile-saved-theme.png"), ScreenshotOptions::builder().animations(Animations::Disabled).full_page(true).build()).await.unwrap();
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_person_chooser_keyboard_keeps_focus_and_native_navigation() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let dashboard = format!(
                    "{}/households/persistence-fixture/dashboard",
                    journey.origin
                );
                for (size, width, height, person, other) in [
                    ("desktop", 1440, 1000, "73001", "all"),
                    ("mobile", 390, 844, "all", "73001"),
                ] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    let url =
                        format!("{dashboard}?dashboard_person_id={person}&dashboard_grouping=time");
                    assert!(page.goto(&url, None).await.unwrap().unwrap().ok());

                    let chooser = page.locator("[data-dashboard-selector]");
                    let summary = chooser.locator("summary");
                    let links = chooser.locator("a[data-person-id]");
                    let current = chooser
                        .locator(format!("a[data-person-id='{person}'][aria-current='true']"));
                    summary.focus().await.unwrap();
                    page.keyboard().press("ArrowDown", None).await.unwrap();
                    expect(current.clone()).to_be_focused().await.unwrap();
                    harness::capture(page, &format!("dashboard-person-chooser-keyboard-{size}"))
                        .await;

                    page.keyboard().press("ArrowDown", None).await.unwrap();
                    expect(current.clone()).not().to_be_focused().await.unwrap();
                    page.keyboard().press("ArrowUp", None).await.unwrap();
                    expect(current.clone()).to_be_focused().await.unwrap();
                    page.keyboard().press("Escape", None).await.unwrap();
                    expect(summary.clone()).to_be_focused().await.unwrap();
                    expect(links.first()).to_be_hidden().await.unwrap();

                    page.keyboard().press("ArrowDown", None).await.unwrap();
                    page.keyboard().press("Enter", None).await.unwrap();
                    expect(summary.clone()).to_be_focused().await.unwrap();
                    expect(links.first()).to_be_hidden().await.unwrap();
                    assert_eq!(page.url(), url);

                    for activation in ["Enter", "Space"] {
                        page.keyboard().press(activation, None).await.unwrap();
                        expect(summary.clone()).to_be_focused().await.unwrap();
                        page.keyboard().press("Tab", None).await.unwrap();
                        expect(links.first()).to_be_focused().await.unwrap();
                        page.keyboard().press("Escape", None).await.unwrap();
                        expect(summary.clone()).to_be_focused().await.unwrap();
                    }

                    page.keyboard().press("ArrowDown", None).await.unwrap();
                    let other_link = chooser.locator(format!("a[data-person-id='{other}']"));
                    page.keyboard()
                        .press(if other == "all" { "End" } else { "Home" }, None)
                        .await
                        .unwrap();
                    expect(other_link).to_be_focused().await.unwrap();
                    page.keyboard().press("Enter", None).await.unwrap();
                    expect_page(page)
                        .to_have_url(&format!(
                            "{dashboard}?dashboard_person_id={other}&dashboard_grouping=time"
                        ))
                        .await
                        .unwrap();
                }
            })
        },
    )
    .await;
}
