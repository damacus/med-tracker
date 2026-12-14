use crate::harness;
use med_tracker::models::{
    _entities::{medication_takes, people},
    entities::dose_occurrence,
};
use playwright_rs::{
    expect, expect_page,
    protocol::{Animations, EmulateMediaOptions, ReducedMotion, ScreenshotOptions, Viewport},
};
use sea_orm::{ActiveModelTrait, Set, prelude::Decimal};

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_timeline_accessibility_and_reflow() {
    harness::journey(Viewport { width: 1280, height: 1000 }, |journey| {
        Box::pin(async move {
            crate::dashboard_timeline::seed_medication(journey, 80007, "Synthetic medicine with a long formulation name and a clearly readable strength").await;
            let times = ["00:00", "12:00", "23:59"].map(str::to_string);
            crate::dashboard_timeline::seed_schedule(journey, 80007, 73001, &times).await;
            crate::dashboard_timeline::seed_medication(journey, 80008, "Synthetic tablets taken").await;
            let taken = crate::dashboard_timeline::seed_schedule(journey, 80008, 73001, &["00:00".into()]).await;
            crate::dashboard_timeline::seed_medication(journey, 80009, "Synthetic liquid skipped").await;
            let skipped = crate::dashboard_timeline::seed_schedule(journey, 80009, 73001, &["00:00".into()]).await;
            let now = chrono::Utc::now().naive_utc();
            let today = now.date();
            medication_takes::ActiveModel {
                household_id: Set(72001),
                schedule_id: Set(Some(taken.id)),
                dose_amount: Set(Some(Decimal::new(2, 0))),
                dose_unit: Set(Some("tablet".into())),
                taken_at: Set(Some(now)),
                portable_id: Set(uuid::Uuid::new_v4().to_string()),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }.insert(&journey.admin).await.unwrap();
            dose_occurrence::ActiveModel {
                household_id: Set(72001),
                schedule_id: Set(Some(skipped.id)),
                window_starts_on: Set(today),
                window_ends_on: Set(Some(today)),
                position: Set(1),
                scheduled_at: Set(today.and_hms_opt(0, 0, 0)),
                outcome: Set("not_taken".into()),
                reason: Set(Some("refused".into())),
                resolved_at: Set(Some(now)),
                resolved_by_membership_id: Set(Some(74001)),
                portable_id: Set(uuid::Uuid::new_v4().to_string()),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }.insert(&journey.admin).await.unwrap();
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
                expect(page.locator("[data-marker=timeline_taken]")).to_be_visible().await.unwrap();
                expect(page.locator("[data-marker=timeline_skipped]")).to_be_visible().await.unwrap();
                let open = page.locator(".dashboard-timeline-row[data-status=available]:has(h3 a:text-is('Synthetic medicine with a long formulation name and a clearly readable strength'))").first();
                let grace_elapsed: bool = open.evaluate(r#"row => {
                    const scheduled = Date.parse(row.querySelector('.dashboard-timeline-time time').dateTime);
                    const now = Date.parse(document.querySelector('.dashboard-timeline-now time').dateTime);
                    return now - scheduled >= 30 * 60 * 1000;
                }"#, None::<()>).await.unwrap();
                if grace_elapsed {
                    expect(open.locator("[data-marker=timeline_missed]")).to_be_visible().await.unwrap();
                    expect(open.get_by_text("Missed", true)).to_be_visible().await.unwrap();
                } else {
                    expect(open.locator("[data-marker=timeline_missed]")).to_have_count(0).await.unwrap();
                }
                for appearance in ["light", "dark"] {
                    harness::device_appearance(page, appearance).await;
                    page.evaluate::<()>("async () => { await document.fonts.ready; }", None::<()>).await.unwrap();
                    page.wait_for_function("() => document.getAnimations().every(animation => animation.playState !== 'running' || !Number.isFinite(animation.effect?.getComputedTiming().endTime))", None).await.unwrap();
                    let fits = page.evaluate::<bool>("() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('#dashboard a.btn')].filter(a => a.getClientRects().length).every(a => a.getBoundingClientRect().height >= 44)", None::<()>).await.unwrap();
                    assert!(fits, "dashboard must reflow and retain touch targets at {width}px in {appearance}");
                    page.add_script_tag(Some(playwright_rs::protocol::AddScriptTagOptions::builder().content(engine.clone()).build())).await.unwrap();
                    let violations: serde_json::Value = page.evaluate("async () => { const r = await axe.run(document.querySelector('#dashboard'), {runOnly: {type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']}}); return r.violations; }", None::<&()>).await.unwrap();
                    assert_eq!(violations, serde_json::json!([]), "dashboard accessibility violations at {width}px in {appearance}: {violations}");
                    let medicine = page.locator(".dashboard-timeline-row h3 a").first();
                    medicine.focus().await.unwrap();
                    expect(medicine).to_be_focused().await.unwrap();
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
async fn dashboard_person_chooser_keyboard_keeps_focus_and_the_same_document() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                for (id, avatar_key) in [(73001, 2), (73002, 2), (73003, 7)] {
                    people::ActiveModel {
                        id: Set(id),
                        avatar_key: Set(avatar_key),
                        ..Default::default()
                    }
                    .update(&journey.admin)
                    .await
                    .unwrap();
                }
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
                    page.emulate_media(EmulateMediaOptions::builder().reduced_motion(ReducedMotion::NoPreference).build())
                        .await.unwrap();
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
                    for appearance in ["light", "dark"] {
                        harness::device_appearance(page, appearance).await;
                        let photos = summary.evaluate::<Vec<bool>>(r#"async summary => {
                            const avatar = summary.querySelector('.person-avatar-artwork');
                            const fallback = avatar.querySelector('svg use').getAttribute('href');
                            async function image(src) {
                                const photo = document.createElement('img');
                                photo.dataset.avatarImage = '';
                                avatar.append(photo);
                                photo.src = src;
                                await Promise.race([
                                    photo.decode().catch(() => {}),
                                    new Promise((_, reject) => setTimeout(() => reject(Error('selector photo could not settle')), 2000)),
                                ]);
                                await new Promise(resolve => setTimeout(resolve));
                                return photo;
                            }
                            const valid = await image('data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7');
                            const rect = avatar.getBoundingClientRect();
                            const imageRect = valid.getBoundingClientRect();
                            const loaded = valid.isConnected && valid.naturalWidth > 0 &&
                                rect.x === imageRect.x && rect.y === imageRect.y &&
                                rect.width === imageRect.width && rect.height === imageRect.height;
                            valid.remove();
                            const broken = await image('data:image/gif;base64,broken');
                            const glyph = avatar.querySelector('svg use');
                            return [loaded, !broken.isConnected, glyph.getAttribute('href') === fallback && glyph.getBoundingClientRect().width > 0];
                        }"#, None::<()>).await.unwrap();
                        assert_eq!(photos, [true, true, true], "photos load and failed photos reveal the saved illustration");
                        summary.hover(None).await.unwrap();
                        let contrasts = summary.evaluate::<Vec<f64>>(r#"summary => {
                            const canvas = document.createElement('canvas').getContext('2d', {willReadFrequently:true});
                            const luminance = colour => {
                                canvas.clearRect(0, 0, 1, 1);
                                canvas.fillStyle = colour;
                                canvas.fillRect(0, 0, 1, 1);
                                const [r, g, b] = [...canvas.getImageData(0, 0, 1, 1).data].slice(0, 3)
                                    .map(value => value / 255)
                                    .map(value => value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
                                return 0.2126 * r + 0.7152 * g + 0.0722 * b;
                            };
                            const contrast = (foreground, background) => {
                                const pair = [luminance(foreground), luminance(background)];
                                return (Math.max(...pair) + 0.05) / (Math.min(...pair) + 0.05);
                            };
                            const artwork = [...summary.parentElement.querySelectorAll('.person-avatar-artwork')].map(avatar => {
                                const style = getComputedStyle(avatar);
                                return contrast(style.color, style.backgroundColor);
                            });
                            const focus = getComputedStyle(summary.parentElement.querySelector('a:focus-visible'));
                            return [...artwork, contrast(focus.outlineColor, focus.backgroundColor)];
                        }"#, None::<()>).await.unwrap();
                        let (focus, artwork) = contrasts.split_last().unwrap();
                        assert!(artwork.len() >= 4 && artwork.iter().all(|ratio| *ratio >= 4.5), "{size} {appearance} avatar ratios {artwork:?}");
                        assert!(*focus >= 3.0, "{size} {appearance} focused current option ratio {focus}");
                        page.mouse().move_to(1.0, 1.0, None).await.unwrap();
                        harness::capture(page, &format!("dashboard-person-selector-{size}-{appearance}")).await;
                    }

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

                    summary.press("Enter", None).await.unwrap();
                    expect(links.first()).to_be_visible().await.unwrap();
                    page.locator("#dashboard h1").click(None).await.unwrap();
                    expect(links.first()).to_be_hidden().await.unwrap();
                    summary.focus().await.unwrap();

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
                    summary
                        .evaluate::<()>(
                            "summary => { window.originalDashboardTrigger = summary; }",
                            None::<()>,
                        )
                        .await
                        .unwrap();
                    page.keyboard().press("Enter", None).await.unwrap();
                    expect_page(page)
                        .to_have_url(&format!(
                            "{dashboard}?dashboard_person_id={other}&dashboard_grouping=time"
                        ))
                        .await
                        .unwrap();
                    expect(summary.clone()).to_be_focused().await.unwrap();
                    assert!(
                        summary
                            .evaluate::<bool>(
                                "summary => summary === window.originalDashboardTrigger",
                                None::<()>
                            )
                            .await
                            .unwrap(),
                        "the dashboard and focused trigger survive a keyboard switch"
                    );
                    expect(
                        chooser
                            .locator(format!("a[data-person-id='{other}'][aria-current='true']")),
                    )
                    .to_have_count(1)
                    .await
                    .unwrap();
                    let motion = summary.evaluate::<serde_json::Value>(r#"summary => {
                        const disclosure = summary.parentElement;
                        const menu = disclosure.querySelector('ul');
                        const section = document.querySelector('#dashboard-activity-title');
                        const position = section.getBoundingClientRect().top;
                        const layout = [];
                        const opacity = () => Number(getComputedStyle(menu).opacity);
                        const finish = () => {
                            for (const animation of disclosure.getAnimations({subtree:true})) {
                                if (Number.isFinite(animation.effect.getComputedTiming().endTime)) animation.finish();
                            }
                        };
                        const animate = () => {
                            finish();
                            opacity();
                            summary.click();
                            opacity();
                            const reveal = menu.getAnimations().find(animation => animation.transitionProperty === 'opacity');
                            if (!reveal) throw Error('selector menu did not start a visual transition');
                            reveal.pause();
                            reveal.currentTime = reveal.effect.getComputedTiming().endTime / 2;
                            const middle = opacity();
                            layout.push(section.getBoundingClientRect().top - position);
                            finish();
                            return { middle, end: opacity() };
                        };
                        return { opening: animate(), closing: animate(), layout };
                    }"#, None::<()>).await.unwrap();
                    for direction in ["opening", "closing"] {
                        let opacity = motion[direction]["middle"].as_f64().unwrap();
                        assert!(
                            opacity > 0.0 && opacity < 1.0,
                            "{size} {direction} should render partway through the reveal: {motion}"
                        );
                    }
                    assert_eq!(motion["opening"]["end"], 1);
                    assert_eq!(motion["closing"]["end"], 0);
                    assert!(motion["layout"].as_array().unwrap().iter().all(|value| value.as_f64().unwrap().abs() < 1.0));
                    page.emulate_media(EmulateMediaOptions::builder().reduced_motion(ReducedMotion::Reduce).build())
                        .await.unwrap();
                    let motion = summary.evaluate::<serde_json::Value>(r#"summary => {
                        const disclosure = summary.parentElement;
                        const menu = disclosure.querySelector('ul');
                        const opacity = () => Number(getComputedStyle(menu).opacity);
                        summary.click();
                        const opening = opacity();
                        summary.click();
                        return { reduced: matchMedia('(prefers-reduced-motion: reduce)').matches, opening, closing: opacity() };
                    }"#, None::<()>).await.unwrap();
                    assert_eq!(motion["reduced"], true);
                    assert_eq!(motion["opening"], 1, "reduced-motion opening is immediate");
                    assert_eq!(motion["closing"], 0, "reduced-motion closing is immediate");
                    if size == "mobile" {
                        page.set_viewport_size(Viewport { width, height: 420 }).await.unwrap();
                        let is_scrollable = summary.evaluate::<bool>(r#"summary => {
                            const menu = summary.parentElement.querySelector('ul');
                            const template = menu.firstElementChild;
                            for (let i = 0; i < 20; i++) {
                                const option = template.cloneNode(true);
                                option.querySelector('a').removeAttribute('aria-current');
                                menu.append(option);
                            }
                            summary.click();
                            const rect = menu.getBoundingClientRect();
                            return rect.left >= 0 && rect.right <= innerWidth &&
                                menu.scrollHeight > menu.clientHeight && getComputedStyle(menu).overflowY === 'auto';
                        }"#, None::<()>).await.unwrap();
                        assert!(is_scrollable, "the floating menu itself scrolls on small screens");
                        page.keyboard().press("Tab", None).await.unwrap();
                        page.keyboard().press("End", None).await.unwrap();
                        expect(links.last()).to_be_focused().await.unwrap();
                        assert!(links.last().evaluate::<bool>(r#"last => {
                            const menu = last.closest('ul');
                            const item = last.getBoundingClientRect();
                            const target = document.elementFromPoint(item.x + item.width / 2, item.y + item.height / 2);
                            return menu.scrollTop > 0 && item.bottom <= menu.getBoundingClientRect().bottom + 1 &&
                                item.bottom <= innerHeight && target?.closest('a') === last;
                        }"#, None::<()>).await.unwrap(), "keyboard navigation reveals the last option");
                    }
                }
            })
        },
    )
    .await;
}
