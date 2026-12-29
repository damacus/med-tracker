use crate::harness;
use chrono::Timelike;
use med_tracker::models::_entities::{accounts, medication_takes, medications, schedules};
use med_tracker::models::entities::dose_occurrence;
use playwright_rs::{
    expect, expect_page,
    protocol::{
        Animations, AriaRole, EmulateMediaOptions, ForcedColors, Locator, Page, ReducedMotion,
        ScreenshotOptions, Viewport,
    },
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter,
    prelude::Decimal,
};

pub(super) async fn seed_schedule(
    journey: &harness::Journey,
    medication_id: i64,
    person_id: i64,
    times: &[String],
) -> schedules::Model {
    schedules::Entity::insert(schedules::ActiveModel {
        household_id: Set(72001),
        person_id: Set(person_id),
        medication_id: Set(medication_id),
        active: Set(true),
        start_date: Set(chrono::NaiveDate::from_ymd_opt(2020, 1, 1)),
        end_date: Set(chrono::NaiveDate::from_ymd_opt(2099, 12, 31)),
        dose_amount: Set(Some(Decimal::new(2, 0))),
        dose_unit: Set(Some("tablet".into())),
        schedule_type: Set(0),
        origin_time_zone: Set(Some("UTC".into())),
        schedule_config: Set(serde_json::json!({ "times": times })),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        created_at: Set(chrono::Utc::now().naive_utc()),
        updated_at: Set(chrono::Utc::now().naive_utc()),
        ..Default::default()
    })
    .exec_with_returning(&journey.admin)
    .await
    .expect("seed dashboard timeline schedule")
}

pub(super) async fn seed_medication(journey: &harness::Journey, id: i64, name: &str) {
    let mut account = accounts::Entity::find_by_id(71001)
        .one(&journey.admin)
        .await
        .unwrap()
        .unwrap();
    account.preferences["time_zone"] = serde_json::json!("UTC");
    account
        .into_active_model()
        .update(&journey.admin)
        .await
        .unwrap();
    medications::Entity::insert(medications::ActiveModel {
        id: Set(id),
        household_id: Set(72001),
        location_id: Set(79001),
        name: Set(Some(name.into())),
        current_supply: Set(Some(Decimal::new(10, 0))),
        dose_amount: Set(Some(2.0)),
        dose_unit: Set(Some("tablet".into())),
        created_at: Set(chrono::Utc::now().naive_utc()),
        updated_at: Set(chrono::Utc::now().naive_utc()),
        ..Default::default()
    })
    .exec(&journey.admin)
    .await
    .expect("seed dashboard timeline medication");
}

fn screenshot(name: &str) -> (std::path::PathBuf, ScreenshotOptions) {
    let directory = std::path::Path::new("docs/screenshots/dashboard-timeline");
    std::fs::create_dir_all(directory).unwrap();
    (
        directory.join(name),
        ScreenshotOptions::builder()
            .animations(Animations::Disabled)
            .build(),
    )
}

fn due_before_now(times: &[String]) -> usize {
    let now = chrono::Utc::now();
    let elapsed = now.hour() as i64 * 60 + now.minute() as i64;
    times
        .iter()
        .filter(|time| {
            time.split_once(':').is_some_and(|(hour, minute)| {
                hour.parse::<i64>().unwrap_or(0) * 60 + minute.parse::<i64>().unwrap_or(0)
                    <= elapsed
            })
        })
        .count()
}

async fn jump_to_next_dose(page: &Page, capture: bool) -> Locator {
    let jump = page.locator(r##"a[href="#dashboard-next-dose"]"##);
    page.locator("#main").focus().await.unwrap();
    page.keyboard().press("Tab", None).await.unwrap();
    expect(jump.clone()).to_be_focused().await.unwrap();
    expect(jump.clone())
        .to_have_text("Jump to next dose")
        .await
        .unwrap();
    let revealed: bool = jump.evaluate("a => { const r = a.getBoundingClientRect(); const title = a.closest('header').querySelector('h1'); const text = document.createRange(); text.selectNodeContents(title); return r.left > text.getBoundingClientRect().right && r.top >= 0 && r.bottom < innerHeight && r.width > 1 && getComputedStyle(a).outlineStyle !== 'none'; }", None::<&()>).await.unwrap();
    assert!(
        revealed,
        "the jump link must reveal its focus indicator beside the Today title"
    );
    if capture {
        let (file, options) = screenshot("mobile-next-dose-jump-link.png");
        page.screenshot_to_file(&file, options).await.unwrap();
    }
    let viewport_state = "() => ({ url: location.href, x: scrollX, y: scrollY })";
    let before: serde_json::Value = page.evaluate(viewport_state, None::<()>).await.unwrap();
    let notice = page.locator("[data-dashboard-dose-notice]");
    let notice_count = notice.count().await.unwrap();
    page.keyboard().press("Enter", None).await.unwrap();
    let destination = page
        .locator("[data-dashboard-next-action]")
        .get_by_role(AriaRole::Region, harness::named("Next Dose"));
    expect(destination.clone()).to_be_focused().await.unwrap();
    let visible: bool = destination.evaluate("target => { const r = target.getBoundingClientRect(); const dock = document.querySelector('.dock').getBoundingClientRect(); return r.top >= 0 && r.bottom <= dock.top && getComputedStyle(target).outlineStyle !== 'none'; }", None::<&()>).await.unwrap();
    assert!(
        visible,
        "focused dose context must be visible above the dock"
    );
    let after: serde_json::Value = page.evaluate(viewport_state, None::<()>).await.unwrap();
    assert_eq!(
        before, after,
        "the jump must preserve the URL and scroll position"
    );
    expect(page.locator("#record-dose-dialog"))
        .to_be_hidden()
        .await
        .unwrap();
    expect(notice).to_have_count(notice_count).await.unwrap();
    if capture {
        let (file, options) = screenshot("mobile-next-dose-jump-destination.png");
        page.screenshot_to_file(&file, options).await.unwrap();
    }
    destination
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_mobile_next_action_stays_above_dock_and_preserves_dose_flow() {
    harness::journey(Viewport { width: 390, height: 844 }, |journey| {
        Box::pin(async move {
            schedules::Entity::update_many()
                .col_expr(schedules::Column::Active, sea_orm::sea_query::Expr::value(false))
                .filter(schedules::Column::HouseholdId.eq(72001))
                .filter(schedules::Column::PersonId.eq(73001))
                .exec(&journey.admin).await.unwrap();
            let medicine = "Syntheticextendedreleasecombination formulation 125 mg/25 mg";
            seed_medication(journey, 80011, medicine).await;
            for _ in 0..3 {
                seed_schedule(journey, 80011, 73001, &["00:00".into()]).await;
            }
            harness::sign_in(journey).await;
            let page = &journey.page;
            let path = format!("{}/households/persistence-fixture/dashboard?dashboard_person_id=73001&tag=one&tag=two#routine", journey.origin);
            let jump = page.locator(r##"a[href="#dashboard-next-dose"]"##);
            let mut first_key = String::new();
            for (size, width, height) in [("mobile", 390, 844), ("reflow", 320, 700), ("desktop", 1280, 1000)] {
                page.set_viewport_size(Viewport { width, height }).await.unwrap();
                page.goto(&path, None).await.unwrap();
                expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
                page.evaluate::<()>("async () => { await document.fonts.ready; }", None::<()>).await.unwrap();
                let tray = page.locator("[data-dashboard-next-action]");
                if size == "desktop" {
                    expect(jump.clone()).to_be_hidden().await.unwrap();
                    expect(tray).to_be_hidden().await.unwrap();
                    let (file, options) = screenshot("desktop-next-dose-jump.png");
                    page.screenshot_to_file(&file, options).await.unwrap();
                    let panel = page.locator("[data-dashboard-responsive-panel]").first();
                    let panel_link = panel.locator("a[href]").first();
                    panel_link.focus().await.unwrap();
                    page.set_viewport_size(Viewport { width: 390, height: 844 }).await.unwrap();
                    expect(panel_link.clone()).to_be_visible().await.unwrap();
                    expect(panel_link).to_be_focused().await.unwrap();
                    let remains_open: bool = panel.evaluate("panel => panel.open", None::<&()>).await.unwrap();
                    assert!(remains_open, "resizing to mobile must not collapse a panel containing keyboard focus");
                    continue;
                }
                expect(tray.clone()).to_be_visible().await.unwrap();
                let tray_status = tray.locator(".dashboard-status");
                expect(tray_status.clone()).to_be_visible().await.unwrap();
                let glass: bool = tray.evaluate("tray => { const backdrop = document.querySelector('.dashboard-next-action-backdrop'); const style = getComputedStyle(backdrop); const r = backdrop.getBoundingClientRect(); const card = tray.getBoundingClientRect(); return backdrop.getAttribute('aria-hidden') === 'true' && style.pointerEvents === 'none' && (style.backdropFilter.includes('blur(') || style.webkitBackdropFilter?.includes('blur(')) && r.top < card.top && parseInt(style.zIndex) < parseInt(getComputedStyle(tray).zIndex); }", None::<&()>).await.unwrap();
                assert!(glass, "mobile tray must have a non-interactive blurred transition above the card");
                let next: serde_json::Value = page.evaluate("() => { const tray = document.querySelector('[data-dashboard-next-action]'); const link = tray.querySelector('button[data-dose-form-url*=record_occurrence_key]'); const key = new URL(link.dataset.doseFormUrl, location.href).searchParams.get('record_occurrence_key'); const first = [...document.querySelectorAll('.dashboard-timeline-row[data-status=available]')].find(row => row.dataset.occurrenceKey); const visible = [...document.querySelectorAll('button[data-dose-form-url*=record_occurrence_key]')].filter(a => a.getClientRects().length && new URL(a.dataset.doseFormUrl, location.href).searchParams.get('record_occurrence_key') === key); return {key, expected: first?.dataset.occurrenceKey, count: visible.length}; }", None::<&()>).await.unwrap();
                assert_eq!(next["key"], next["expected"], "tray must select the first due scheduled occurrence");
                assert_eq!(next["count"], 1, "selected occurrence must have exactly one visible record action");
                first_key = next["key"].as_str().unwrap().to_owned();
                let timeline_status = page.locator(format!(".dashboard-timeline-row[data-occurrence-key='{first_key}'] .dashboard-status"));
                assert_eq!(tray_status.text_content().await.unwrap(), timeline_status.text_content().await.unwrap());
                let history = tray.locator("h2 a[href*='/doses?']");
                expect(history.clone()).to_be_visible().await.unwrap();
                assert_eq!(history.text_content().await.unwrap().as_deref(), Some(medicine));
                assert_eq!(page.locator(format!("[data-occurrence-key='{first_key}'] a:visible:text-is('Skip')")).count().await.unwrap(), 1);
                assert_eq!(tray.locator("summary").count().await.unwrap(), 0);
                let (file, options) = screenshot(&format!("tray-links-{size}.png"));
                page.screenshot_to_file(&file, options).await.unwrap();
                let readable: bool = tray.evaluate("tray => { const content = tray.querySelector('h2').parentElement; return content.scrollWidth <= content.clientWidth && content.scrollHeight <= content.clientHeight; }", None::<&()>).await.unwrap();
                assert!(readable, "the complete medicine and dose must be visible at {width}px");
                if size == "mobile" {
                    let (file, options) = screenshot("mobile-next-action-top.png");
                    page.screenshot_to_file(&file, options).await.unwrap();
                    page.set_viewport_size(Viewport { width: 390, height: 654 }).await.unwrap();
                    let reference_fits: bool = tray.evaluate("tray => { const r = tray.getBoundingClientRect(); const dock = document.querySelector('.dock').getBoundingClientRect(); return r.top >= 60 && r.bottom <= dock.top && document.documentElement.scrollWidth <= innerWidth; }", None::<&()>).await.unwrap();
                    assert!(reference_fits, "next action must fit the reference viewport above the dock");
                    let (file, options) = screenshot("mobile-next-action-reference.png");
                    page.screenshot_to_file(&file, options).await.unwrap();
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                }
                let destination = jump_to_next_dose(page, size == "mobile").await;
                let take = tray.locator("button[data-dashboard-action]");
                page.keyboard().press("Tab", None).await.unwrap();
                expect(take).to_be_focused().await.unwrap();
                page.keyboard().press("Shift+Tab", None).await.unwrap();
                expect(destination).to_be_focused().await.unwrap();
                page.keyboard().press("Shift+Tab", None).await.unwrap();
                expect(history).to_be_focused().await.unwrap();
                page.evaluate::<()>("() => { window.scrollTo(0, document.documentElement.scrollHeight); }", None::<()>).await.unwrap();
                let clear: bool = tray.evaluate("tray => { const r = tray.getBoundingClientRect(); const dock = document.querySelector('.dock').getBoundingClientRect(); return r.top >= 60 && r.bottom <= dock.top && r.left >= 0 && r.right <= innerWidth && r.height > 0; }", None::<&()>).await.unwrap();
                assert!(clear, "tray must remain visible above the dock at the page end ({width}px)");
                let (file, options) = screenshot(&format!("mobile-next-action-{size}.png"));
                page.screenshot_to_file(&file, options).await.unwrap();
                let stock = page.locator("[data-dashboard-disclosure=stock]");
                let reachable = r#"el => {
                    const rect = el.getBoundingClientRect();
                    const tray = document.querySelector('[data-dashboard-next-action]').getBoundingClientRect();
                    return rect.bottom <= tray.top &&
                        el.contains(document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2));
                }"#;
                let summary = stock.locator("summary");
                assert!(summary.evaluate::<bool>(reachable, None::<&()>).await.unwrap(), "stock summary must be reachable above the next dose at {width}px");
                summary.press("Enter", None).await.unwrap();
                stock.evaluate::<()>("async el => { await Promise.all(el.getAnimations({ subtree: true }).map(a => a.finished)); window.scrollTo({top: document.documentElement.scrollHeight, behavior: 'instant'}); }", None::<()>).await.unwrap();
                let inventory = stock.get_by_role(AriaRole::Link, harness::named("Inventory"));
                assert!(inventory.evaluate::<bool>(reachable, None::<&()>).await.unwrap(), "inventory link must be reachable above the next dose at {width}px");
                summary.press("Enter", None).await.unwrap();
                for cancel in ["escape", "button"] {
                    let opener = tray.locator("button[data-dose-form-url*='record_occurrence_key=']");
                    opener.press("Enter", None).await.unwrap();
                    let dialog = page.locator("#record-dose-dialog");
                    expect(dialog.clone()).to_be_visible().await.unwrap();
                    page.evaluate::<()>("() => { const url = new URL(location.href); url.searchParams.set('tag', 'one'); url.searchParams.append('tag', 'two'); url.hash = 'routine'; history.replaceState({retained: true}, '', url); }", None::<()>).await.unwrap();
                    if cancel == "escape" { page.keyboard().press("Escape", None).await.unwrap(); }
                    else { dialog.locator("[data-dialog-close]").press("Enter", None).await.unwrap(); }
                    expect(dialog).to_be_hidden().await.unwrap();
                    expect(opener.clone()).to_be_focused().await.unwrap();
                    let restored: bool = opener.evaluate("a => { const r = a.getBoundingClientRect(); const dock = document.querySelector('.dock').getBoundingClientRect(); const url = new URL(location.href); return r.top >= 60 && r.bottom <= dock.top && url.searchParams.getAll('tag').join(',') === 'one,two' && url.hash === '#routine' && !url.searchParams.has('record_occurrence_key') && !url.searchParams.has('record_occurrence_etag') && history.state.retained === true; }", None::<&()>).await.unwrap();
                    assert!(restored, "cancel must preserve navigation state and focus the visible tray opener");
                }
                let opener = if size == "mobile" { "[data-dashboard-action]" } else { "[data-dashboard-skip]" };
                tray.locator(opener).press("Enter", None).await.unwrap();
                expect(page.locator("#record-dose-dialog[open]")).to_be_visible().await.unwrap();
                page.evaluate::<()>("async () => { document.documentElement.style.fontSize = '200%'; await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))); }", None::<()>).await.unwrap();
                let row = page.locator(format!(".dashboard-timeline-row[data-occurrence-key='{first_key}']"));
                expect(tray.clone()).to_be_hidden().await.unwrap();
                page.keyboard().press("Escape", None).await.unwrap();
                expect(row.locator(opener)).to_be_focused().await.unwrap();
                jump.focus().await.unwrap();
                page.keyboard().press("Enter", None).await.unwrap();
                let name = row.locator("h3 a");
                expect(name.clone()).to_be_focused().await.unwrap();
                assert_eq!(name.text_content().await.unwrap().as_deref(), Some(medicine));
                let readable: bool = row.evaluate("row => { const content = row.querySelector('h3').parentElement; return document.documentElement.scrollWidth <= innerWidth && content.scrollHeight <= content.clientHeight && content.scrollWidth <= content.clientWidth; }", None::<&()>).await.unwrap();
                assert!(readable, "the full medicine and dose must reflow with the page at {width}px");
                for theme in ["dark", "light"] {
                    harness::device_appearance(page, theme).await;
                    let (file, options) = screenshot(&format!("next-dose-{size}-200-percent-{theme}.png"));
                    page.screenshot_to_file(&file, options).await.unwrap();
                }
                for selector in ["[data-dashboard-action]", "[data-dashboard-skip]"] {
                    page.keyboard().press("Tab", None).await.unwrap();
                    let action = row.locator(selector);
                    expect(action.clone()).to_be_focused().await.unwrap();
                    let visible: bool = action.evaluate("el => { const r = el.getBoundingClientRect(); return r.top >= document.querySelector('.shell-header').getBoundingClientRect().bottom && r.bottom <= document.querySelector('.dock').getBoundingClientRect().top && el.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)); }", None::<&()>).await.unwrap();
                    assert!(visible, "enlarged dose actions must remain unobscured at {width}px");
                }
                let (file, options) = screenshot(&format!("next-dose-{size}-200-percent-actions.png"));
                page.screenshot_to_file(&file, options).await.unwrap();
                page.evaluate::<()>("async () => { document.documentElement.style.fontSize = ''; await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))); }", None::<()>).await.unwrap();
                expect(tray.clone()).to_be_visible().await.unwrap();
                expect(row.locator("[data-dashboard-action]")).to_be_hidden().await.unwrap();
                expect(tray.locator("[data-dashboard-skip]")).to_be_focused().await.unwrap();
            }
            page.set_viewport_size(Viewport { width: 390, height: 654 }).await.unwrap();
            page.goto(&path, None).await.unwrap();
            page.set_viewport_size(Viewport { width: 1023, height: 844 }).await.unwrap();
            jump_to_next_dose(page, false).await;
            page.set_viewport_size(Viewport { width: 1024, height: 844 }).await.unwrap();
            expect(jump.clone()).to_be_hidden().await.unwrap();
            expect(page.locator("[data-dashboard-next-action]")).to_be_hidden().await.unwrap();
            page.set_viewport_size(Viewport { width: 390, height: 654 }).await.unwrap();
            for remaining in [2, 1, 0] {
                let tray = page.locator("[data-dashboard-next-action]");
                expect(tray.clone()).to_be_visible().await.unwrap();
                let action = tray.locator("button[data-dose-form-url*='record_occurrence_key=']");
                let key: String = action.evaluate("a => new URL(a.dataset.doseFormUrl, location.href).searchParams.get('record_occurrence_key')", None::<&()>).await.unwrap();
                if remaining < 2 {
                    assert_ne!(key, first_key, "recording must advance to the next due occurrence");
                    jump_to_next_dose(page, false).await;
                    page.keyboard().press("Tab", None).await.unwrap();
                    expect(action.clone()).to_be_focused().await.unwrap();
                }
                if remaining == 1 {
                    page.emulate_media(EmulateMediaOptions::builder().forced_colors(ForcedColors::Active).build()).await.unwrap();
                }
                action.press("Enter", None).await.unwrap();
                let form = page.locator("#record-dose-dialog form[data-dose-form]");
                expect(form.clone()).to_be_visible().await.unwrap();
                let start = if remaining == 2 { 40 } else { 360 };
                page.evaluate::<()>("start => { window.doseMobileShell = document.querySelector('.dock'); window.scrollTo(0, start); document.querySelector('.dashboard-as-needed').open = false; }", Some(&start)).await.unwrap();
                form.locator("[name=actual_dose_amount]").fill("2", None).await.unwrap();
                if remaining > 0 {
                    page.evaluate::<()>(r"() => {
                        const fetchOriginal = window.fetch;
                        window.fetch = async (url, options) => {
                            const response = await fetchOriginal(url, options);
                            if (options?.method === 'POST') {
                                window.fetch = fetchOriginal;
                                const text = response.text.bind(response);
                                response.text = () => new Promise(resolve => {
                                    window.releaseDoseBody = () => resolve(text());
                                });
                            }
                            return response;
                        };
                    }", None::<()>).await.unwrap();
                }
                if remaining == 2 {
                    page.evaluate::<()>(r"() => {
                        const tray = document.querySelector('[data-dashboard-next-action]');
                        const animate = tray.animate.bind(tray);
                        tray.animate = (...options) => {
                            const departure = animate(...options);
                            departure.pause();
                            window.doseDeparture = departure;
                            return departure;
                        };
                    }", None::<()>).await.unwrap();
                }
                if remaining == 0 {
                    page.emulate_media(EmulateMediaOptions::builder().reduced_motion(ReducedMotion::Reduce).build()).await.unwrap();
                    page.evaluate::<()>(r"() => {
                        const tray = document.querySelector('[data-dashboard-next-action]');
                        const animate = tray.animate.bind(tray);
                        tray.animate = (...options) => {
                            window.doseAnimatedWithReducedMotion = true;
                            return animate(...options);
                        };
                    }", None::<()>).await.unwrap();
                }
                form.locator("button[type=submit]").press("Enter", None).await.unwrap();
                let announcement = page.locator("[data-dashboard-dose-announcement]");
                expect(announcement).to_have_text("Dose recorded.").await.unwrap();
                expect(page.locator("[data-dashboard-dose-notice]")).to_have_count(0).await.unwrap();
                if remaining > 0 {
                    page.wait_for_function("() => typeof window.releaseDoseBody === 'function'", None).await.unwrap();
                    expect(tray.clone()).to_have_attribute("data-occurrence-key", &key).await.unwrap();
                    let before: i64 = page.evaluate(
                        "remaining => { if (remaining === 1) window.scrollBy({top: 120, behavior: 'instant'}); return scrollY; }",
                        Some(&remaining),
                    ).await.unwrap();
                    page.evaluate::<()>("() => { window.releaseDoseBody(); delete window.releaseDoseBody; }", None::<()>).await.unwrap();
                    if remaining == 2 {
                        page.wait_for_function("() => !!window.doseDeparture", None).await.unwrap();
                        expect(tray.clone()).to_have_attribute("data-occurrence-key", &key).await.unwrap();
                        page.evaluate::<()>("() => { window.doseDeparture.play(); delete window.doseDeparture; }", None::<()>).await.unwrap();
                    }
                    expect(page.locator(format!("[data-dashboard-next-action][data-occurrence-key='{key}']"))).to_have_count(0).await.unwrap();
                    let after: i64 = page.evaluate("() => scrollY", None::<()>).await.unwrap();
                    assert_eq!(before, after, "the completed save must preserve the current scroll position");
                }
                let recorded_row = page.locator(format!(".dashboard-timeline-row[data-occurrence-key='{key}']"));
                expect(recorded_row.locator("[data-dashboard-taken]")).to_contain_text("Taken").await.unwrap();
                expect(page.locator("[data-dashboard-action][data-pending-dose]")).to_have_count(0).await.unwrap();
                let shell_preserved: bool = page.evaluate(
                    "() => window.doseMobileShell === document.querySelector('.dock') && !document.querySelector('.dashboard-as-needed').open",
                    None::<()>,
                ).await.unwrap();
                assert!(shell_preserved, "the save keeps the shell and disclosure state");
                if remaining == 2 {
                    expect(tray.locator("#dashboard-next-dose")).to_be_focused().await.unwrap();
                    let (file, options) = screenshot("recorded-in-place-mobile.png");
                    page.screenshot_to_file(&file, options).await.unwrap();
                }
                if remaining == 1 {
                    expect(page.locator(".dashboard-next-action-backdrop")).to_be_hidden().await.unwrap();
                    expect(tray).to_be_visible().await.unwrap();
                    page.emulate_media(EmulateMediaOptions::builder().forced_colors(ForcedColors::None_).build()).await.unwrap();
                }
                if remaining == 0 {
                    let visible_focus: bool = page.evaluate(r"() => {
                        const focused = document.activeElement;
                        const bounds = focused.getBoundingClientRect();
                        const header = document.querySelector('.shell-header').getBoundingClientRect();
                        const dock = document.querySelector('.dock').getBoundingClientRect();
                        return !window.doseAnimatedWithReducedMotion && focused.matches('summary, h3 a')
                            && bounds.top >= header.bottom && bounds.bottom <= dock.top;
                    }", None::<()>).await.unwrap();
                    assert!(visible_focus, "reduced motion skips the departure and the last save leaves visible keyboard focus");
                }
            }
            expect(page.locator("[data-dashboard-next-action]")).to_be_hidden().await.unwrap();
            expect(jump.clone()).to_have_count(0).await.unwrap();
            let medicine = medications::Entity::find_by_id(80011).one(&journey.admin).await.unwrap().unwrap();
            assert_eq!(medicine.current_supply, Some(Decimal::new(4, 0)), "three dose submissions deduct stock exactly once each");
            let count = medication_takes::Entity::find().filter(medication_takes::Column::TakenFromMedicationId.eq(80011)).all(&journey.admin).await.unwrap().len();
            assert_eq!(count, 3, "cancelling must not create doses");
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_mobile_next_action_reads_the_upcoming_dose() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                schedules::Entity::update_many()
                    .col_expr(
                        schedules::Column::Active,
                        sea_orm::sea_query::Expr::value(false),
                    )
                    .filter(schedules::Column::HouseholdId.eq(72001))
                    .filter(schedules::Column::PersonId.eq(73001))
                    .exec(&journey.admin)
                    .await
                    .unwrap();
                seed_medication(journey, 80012, "Synthetic upcoming medicine").await;
                let now = chrono::Utc::now();
                let (time_zone, local_now) = if now.hour() < 12 {
                    ("UTC", now)
                } else {
                    ("Etc/GMT+12", now - chrono::TimeDelta::hours(12))
                };
                let upcoming = (local_now + chrono::TimeDelta::hours(2))
                    .format("%H:%M")
                    .to_string();
                let scheduled =
                    seed_schedule(journey, 80012, 73001, std::slice::from_ref(&upcoming)).await;
                let mut scheduled = scheduled.into_active_model();
                scheduled.origin_time_zone = Set(Some(time_zone.into()));
                scheduled.update(&journey.admin).await.unwrap();
                let mut account = accounts::Entity::find_by_id(71001)
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                account.preferences["time_zone"] = serde_json::json!(time_zone);
                accounts::ActiveModel {
                    id: Set(account.id),
                    preferences: Set(account.preferences),
                    ..Default::default()
                }
                .update(&journey.admin)
                .await
                .unwrap();
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/dashboard?dashboard_person_id=73001",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                let destination = jump_to_next_dose(page, false).await;
                let tray = page.locator("[data-dashboard-next-action]");
                expect(tray.locator("h2"))
                    .to_contain_text("Synthetic upcoming medicine")
                    .await
                    .unwrap();
                let time = destination.locator("time[datetime]");
                expect(time.clone()).to_be_visible().await.unwrap();
                expect(time).to_have_text(&upcoming).await.unwrap();
                expect(tray.locator("[data-dashboard-action]"))
                    .to_have_count(0)
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_everyone_distinguishes_shared_initials_and_stock_levels() {
    harness::journey(Viewport { width: 1280, height: 1000 }, |journey| {
        Box::pin(async move {
            use med_tracker::models::_entities::people;
            for (id, name) in [(73001, "Alex Stone"), (73002, "Avery Stone")] {
                people::ActiveModel {
                    id: Set(id), name: Set(name.into()), avatar_key: Set(2), ..Default::default()
                }.update(&journey.admin).await.unwrap();
            }
            seed_medication(journey, 80012, "Synthetic capsules").await;
            seed_medication(journey, 80013, "Synthetic liquid").await;
            let avery_schedule = seed_schedule(journey, 80012, 73002, &["00:00".into()]).await;
            let alex_schedule = seed_schedule(journey, 80012, 73001, &["00:00".into()]).await;
            let mut liquid = seed_schedule(journey, 80013, 73002, &["00:01".into()]).await.into_active_model();
            liquid.dose_unit = Set(Some("ml".into()));
            liquid.update(&journey.admin).await.unwrap();
            seed_medication(journey, 80014, "Synthetic as-needed drops").await;
            let mut prn_sources = Vec::new();
            for (person_id, name) in [(73001, "Alex Stone"), (73002, "Avery Stone")] {
                let mut source = seed_schedule(journey, 80014, person_id, &[]).await.into_active_model();
                source.schedule_type = Set(4);
                prn_sources.push((person_id, name, source.update(&journey.admin).await.unwrap().id));
            }
            for (id, supply, baseline, unit) in [
                (80001, 0, None, "tablet"),
                (80012, 10, None, "tablet"),
                (80013, 15, Some(60), "ml"),
            ] {
                medications::ActiveModel {
                    id: Set(id), current_supply: Set(Some(Decimal::from(supply))),
                    supply_at_last_restock: Set(baseline.map(Decimal::from)),
                    reorder_threshold: Set(Decimal::TEN), dose_unit: Set(Some(unit.into())),
                    ..Default::default()
                }.update(&journey.admin).await.unwrap();
            }
            harness::sign_in(journey).await;
            let page = &journey.page;
            let url = format!("{}/households/persistence-fixture/dashboard?dashboard_person_id=", journey.origin);
            let mut missing = Vec::new();
            for (size, width, height, appearance) in [("desktop", 1440, 1000, "light"), ("desktop", 1440, 1000, "dark"), ("mobile", 390, 844, "light"), ("mobile", 390, 844, "dark")] {
                page.set_viewport_size(Viewport { width, height }).await.unwrap();
                page.goto(&format!("{url}all"), None).await.unwrap();
                expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
                harness::device_appearance(page, appearance).await;
                let chooser = page.locator("[data-dashboard-selector]");
                chooser.locator("summary").press("Enter", None).await.unwrap();
                for name in ["Alex Stone", "Avery Stone"] {
                    expect(chooser.get_by_text(name, true)).to_be_visible().await.unwrap();
                }
                for (target, symbol) in [("summary", "everyone"), ("[data-person-id=all]", "everyone"), ("[data-person-id='73001']", "flower"), ("[data-person-id='73002']", "flower")] {
                    let icon = chooser.locator(target).locator("svg use");
                    let href = format!("/static/person-avatars.svg#{symbol}");
                    expect(icon).to_have_attribute("href", &href).await.unwrap();
                }
                page.keyboard().press("Escape", None).await.unwrap();
                let directory = std::path::Path::new("docs/screenshots/person-avatars");
                std::fs::create_dir_all(directory).unwrap();
                page.screenshot_to_file(&directory.join(format!("everyone-{size}-{appearance}.png")), ScreenshotOptions::builder().animations(Animations::Disabled).build()).await.unwrap();
                for (person_id, name, verb, source) in [(73001, "Alex Stone", "Take", alex_schedule.id), (73002, "Avery Stone", "Give", avery_schedule.id)] {
                    let card = page.locator(format!("article:has(h3 a:text-is('Synthetic capsules')):has(:text-is('{name}'))"));
                    assert_eq!(card.count().await.unwrap(), 1);
                    let visible = card.get_by_text(name, true);
                    if visible.count().await.unwrap() != 1 || !visible.is_visible().await.unwrap() {
                        missing.push(format!("{size} {name}"));
                    }
                    expect(card.locator("svg use[href^='/static/person-avatars.svg#']")).to_have_attribute("href", "/static/person-avatars.svg#flower").await.unwrap();
                    let status = card.locator(".dashboard-status");
                    expect(status.clone()).to_be_visible().await.unwrap();
                    assert!(status.evaluate::<bool>("s => s.tabIndex < 0 && !s.closest('a,button,summary')", None::<()>).await.unwrap());
                    expect(card.locator("[data-dashboard-action]")).to_contain_text(verb).await.unwrap();
                    let action = if size == "mobile" && verb == "Take" {
                        let tray = page.locator("[data-dashboard-next-action]");
                        expect(tray.get_by_text(name, true)).to_be_visible().await.unwrap();
                        expect(tray.locator("svg use[href^='/static/person-avatars.svg#']")).to_have_attribute("href", "/static/person-avatars.svg#flower").await.unwrap();
                        tray
                    } else {
                        card
                    };
                    let href = action.locator("[data-dashboard-action]").get_attribute("data-dose-form-url").await.unwrap().unwrap();
                    assert!(href.contains(&format!("record_person_id={person_id}&")));
                    assert!(href.contains(&format!("record_source_id={source}&")));
                    assert!(action.evaluate::<bool>(r#"card => {
                        const primary = card.querySelector('[data-dashboard-action]');
                        return primary.getBoundingClientRect().height >= 44 &&
                            !card.querySelector('summary') && !!card.querySelector('h2 a[href*="/doses?"], h3 a[href*="/doses?"]');
                    }"#, None::<()>).await.unwrap());
                }
                for (person_id, name, source) in &prn_sources {
                    let card = page.locator(format!("[data-dashboard-task]:has(h3 a:text-is('Synthetic as-needed drops')):has(:text-is('{name}'))"));
                    expect(card.get_by_text(name, true)).to_be_visible().await.unwrap();
                    expect(card.locator("svg use[href^='/static/person-avatars.svg#']")).to_have_attribute("href", "/static/person-avatars.svg#flower").await.unwrap();
                    let href = card.locator("[data-dashboard-action]").get_attribute("data-dose-form-url").await.unwrap().unwrap();
                    assert!(href.contains(&format!("record_person_id={person_id}&")));
                    assert!(href.contains(&format!("record_source_id={source}&")));
                }
                let stock = page.locator("[data-dashboard-disclosure=stock]");
                if size == "mobile" {
                    stock.locator("summary").press("Enter", None).await.unwrap();
                    stock.evaluate::<()>("async node => { await Promise.all(node.getAnimations({subtree:true}).map(a => a.finished)); node.scrollIntoView({block:'center', behavior:'instant'}); }", None::<()>).await.unwrap();
                    if appearance == "dark" {
                        let (file, options) = screenshot("stock-mobile.png");
                        page.screenshot_to_file(&file, options).await.unwrap();
                    }
                }
                for (id, count, label) in [(80001, "0 units", "Out of stock"), (80012, "10 units", "Low stock"), (80013, "15 ml", "In stock")] {
                    let item = stock.locator(format!("li:has(a[href$='/{id}'])"));
                    expect(item.get_by_text(count, true)).to_be_visible().await.unwrap();
                    if !item.get_by_text(label, true).is_visible().await.unwrap() {
                        missing.push(format!("{size} {label}"));
                    }
                }
                let bars = stock.locator("progress");
                if bars.count().await.unwrap() != 1 || bars.evaluate::<f64>("bar => bar.position", None::<()>).await.unwrap() != 0.25 {
                    missing.push(format!("{size} expected only one quarter-full stock bar"));
                }
            }
            assert!(missing.is_empty(), "missing visible information: {missing:?}");
            medications::ActiveModel {
                id: Set(80012), current_supply: Set(None), ..Default::default()
            }.update(&journey.admin).await.unwrap();
            page.goto(&format!("{url}73001"), None).await.unwrap();
            let stock = page.locator("[data-dashboard-disclosure=stock]");
            stock.locator("summary").press("Enter", None).await.unwrap();
            let item = stock.locator("li:has(a[href$='/80012'])");
            expect(item.clone()).to_contain_text("Untracked").await.unwrap();
            assert_eq!(item.locator("progress").count().await.unwrap(), 0);
            assert_eq!(page.locator("article").get_by_text("Alex Stone", true).count().await.unwrap(), 0);
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_compact_cards_keep_identity_and_keyboard_secondary_actions() {
    harness::journey(Viewport { width: 1280, height: 1000 }, |journey| {
        Box::pin(async move {
            use med_tracker::models::_entities::people;
            let person_name = "Alexandra Synthetic Person With A Long Readable Name";
            people::Entity::update_many()
                .col_expr(people::Column::Name, sea_orm::sea_query::Expr::value(person_name))
                .filter(people::Column::Id.eq(73001))
                .exec(&journey.admin).await.unwrap();
            seed_medication(journey, 80008, "Synthetic compact medicine").await;
            seed_schedule(journey, 80008, 73001, &["00:00".into(), "00:01".into(), "00:02".into()]).await;
            seed_medication(journey, 80009, "Synthetic medicine with a long formulation name and a clearly readable strength").await;
            seed_schedule(journey, 80009, 73001, &["23:59".into()]).await;
            seed_medication(journey, 80010, "Synthetic completed medicine").await;
            let completed = seed_schedule(journey, 80010, 73001, &["00:00".into()]).await;
            medication_takes::Entity::insert(medication_takes::ActiveModel {
                household_id: Set(72001), schedule_id: Set(Some(completed.id)),
                dose_amount: Set(Some(Decimal::new(2, 0))), dose_unit: Set(Some("tablet".into())),
                taken_at: Set(Some(chrono::Utc::now().naive_utc())),
                portable_id: Set(uuid::Uuid::new_v4().to_string()),
                created_at: Set(chrono::Utc::now().naive_utc()), updated_at: Set(chrono::Utc::now().naive_utc()),
                ..Default::default()
            }).exec(&journey.admin).await.unwrap();
            harness::sign_in(journey).await;
            let page = &journey.page;
            let taken = page.locator(".dashboard-timeline-row:has(h3 a:text-is('Synthetic completed medicine')):has([data-marker=timeline_taken])");
            for (size, width, height) in [("desktop", 1280, 1000), ("mobile", 360, 800)] {
                page.set_viewport_size(Viewport { width, height }).await.unwrap();
                page.goto(&format!("{}/households/persistence-fixture/dashboard?dashboard_person_id=all", journey.origin), None).await.unwrap();
                expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
                page.evaluate::<()>("async () => { await document.fonts.ready; }", None::<()>).await.unwrap();
                let compact = page.locator(".dashboard-timeline-row:has(h3 a:text-is('Synthetic compact medicine'))");
                assert_eq!(compact.count().await.unwrap(), 3);
                let geometry: serde_json::Value = page.evaluate("() => { const rows = [...document.querySelectorAll('.dashboard-timeline-row')].filter(row => row.querySelector('h3')?.textContent === 'Synthetic compact medicine'); return { heights: rows.map(row => row.getBoundingClientRect().height), fits: document.documentElement.scrollWidth <= innerWidth, patientLinks: [...document.querySelectorAll('.dashboard-timeline-card a[href], .dashboard-prn-card a[href]')].filter(link => /[/]people[/][0-9]+$/.test(new URL(link.href).pathname)).length, addPerson: document.querySelectorAll('#dashboard a[href$=\"/people/new\"]').length }; }", None::<&()>).await.unwrap();
                assert_eq!(geometry["fits"], true, "cards must reflow at {width}px");
                assert_eq!(geometry["patientLinks"], 0, "card identity must not navigate away");
                assert_eq!(geometry["addPerson"], 0, "dashboard must not offer Add person");
                if size == "desktop" {
                    assert!(geometry["heights"].as_array().unwrap().iter().all(|height| height.as_f64().unwrap() <= 150.0), "ordinary desktop rows must stay compact: {geometry}");
                }
                let timeline_line: serde_json::Value = page.locator(".dashboard-timeline").evaluate(r#"timeline => {
                    const rows = [...timeline.children];
                    const nowIndex = rows.findIndex(row => row.getAttribute('aria-current') === 'time');
                    const rails = rows.map(row => row.querySelector('.dashboard-timeline-rail'));
                    const bounds = rails.map(rail => rail.getBoundingClientRect());
                    const firstColour = getComputedStyle(rails[0]).backgroundColor;
                    const nowGradient = getComputedStyle(rails[nowIndex]).backgroundImage;
                    const elapsed = rails.slice(0, nowIndex);
                    const future = rails.slice(nowIndex + 1);
                    const center = rect => rect.x + rect.width / 2;
                    return {
                        elapsed: elapsed.length > 0 && elapsed.every(rail => getComputedStyle(rail).backgroundColor === firstColour),
                        future: future.every(rail => getComputedStyle(rail).backgroundColor !== firstColour),
                        nowJoinsElapsed: nowGradient.includes(firstColour),
                        startsAtRoot: Math.abs(bounds[0].top - timeline.getBoundingClientRect().top) < 1,
                        contiguous: bounds.slice(1).every((rail, index) => Math.abs(rail.top - bounds[index].bottom) < 1),
                        aligned: rows.every((row, index) => Math.abs(center(bounds[index]) - center(row.querySelector('.dashboard-timeline-node').getBoundingClientRect())) < 1),
                    };
                }"#, None::<&()>).await.unwrap();
                for check in ["elapsed", "future", "nowJoinsElapsed", "startsAtRoot", "contiguous", "aligned"] {
                    assert_eq!(timeline_line[check], true, "{check} failed at {width}px: {timeline_line}");
                }
                let name = compact.first().get_by_text(person_name, true);
                expect(name.clone()).to_be_visible().await.unwrap();
                assert!(name.evaluate::<bool>("node => !node.closest('[aria-hidden=true]')", None::<()>).await.unwrap(), "the complete person name must be available to assistive technology");
                let corner: bool = compact.first().evaluate("row => { const card = row.querySelector('.dashboard-timeline-card').getBoundingClientRect(); const avatar = row.querySelector('.dashboard-identity').getBoundingClientRect(); return avatar.top >= card.top && avatar.top - card.top <= 24 && avatar.right <= card.right && card.right - avatar.right <= 24; }", None::<&()>).await.unwrap();
                assert!(corner, "patient avatar must stay in the card's top-right corner at {width}px");
                expect(taken.locator("[data-marker=timeline_taken]")).to_be_visible().await.unwrap();
                assert_eq!(taken.get_by_role(AriaRole::Button, None).count().await.unwrap(), 0,
                    "completed doses must show a status label without a button");
                let status = taken.get_by_text(
                    &format!("Taken · Synthetic completed medicine · {person_name} · 00:00"),
                    true,
                );
                expect(status.clone()).to_be_visible().await.unwrap();
                assert!(status.evaluate::<bool>(
                    "status => !status.closest('[aria-hidden=true], [inert]') && status.tabIndex < 0",
                    None::<()>,
                ).await.unwrap(), "Taken must be readable by assistive technology and skipped by keyboard focus");
                expect(taken.locator("article time")).to_be_visible().await.unwrap();
                assert!(taken.locator("article time").evaluate::<bool>(
                    r"time => /^\d\d:\d\d$/.test(time.innerText) && !!time.dateTime", None::<()>
                ).await.unwrap());
                if size == "mobile" {
                    expect(page.locator("[data-dashboard-next-action]")).to_be_visible().await.unwrap();
                }
                let controls = if size == "desktop" { compact.first() } else { page.locator("[data-dashboard-next-action]") };
                let skip = controls.get_by_role(AriaRole::Link, Some(playwright_rs::protocol::GetByRoleOptions::default().name("Skip · Synthetic compact medicine · Alexandra Synthetic Person With A Long Readable Name · ").exact(false)));
                expect(skip).to_be_visible().await.unwrap();
                assert_eq!(taken.locator("a:text-is('Skip')").count().await.unwrap(), 0);
                page.add_script_tag(Some(playwright_rs::protocol::AddScriptTagOptions::builder().content(std::fs::read_to_string("node_modules/axe-core/axe.min.js").unwrap()).build())).await.unwrap();
                let violations: serde_json::Value = page.evaluate("async () => { const r = await axe.run(document.querySelector('#dashboard'), {runOnly: {type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']}}); return r.violations; }", None::<&()>).await.unwrap();
                assert_eq!(violations, serde_json::json!([]), "dose links accessibility at {width}px: {violations}");
                let (path, options) = screenshot(&format!("compact-{size}.png"));
                page.screenshot_to_file(&path, options).await.unwrap();
            }
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_timeline_lists_every_today_occurrence_once_in_order() {
    harness::journey(Viewport { width: 1280, height: 900 }, |journey| {
        Box::pin(async move {
            seed_medication(journey, 80003, "Synthetic timeline medicine").await;
            let times = ["00:00", "12:00", "23:59"].map(str::to_string);
            let scheduled = seed_schedule(journey, 80003, 73001, &times).await;
            medication_takes::Entity::insert(medication_takes::ActiveModel {
                household_id: Set(72001),
                schedule_id: Set(Some(scheduled.id)),
                dose_amount: Set(Some(Decimal::new(3, 0))),
                dose_unit: Set(Some("tablet".into())),
                taken_at: Set(Some(chrono::Utc::now().naive_utc())),
                portable_id: Set(uuid::Uuid::new_v4().to_string()),
                created_at: Set(chrono::Utc::now().naive_utc()),
                updated_at: Set(chrono::Utc::now().naive_utc()),
                ..Default::default()
            })
            .exec(&journey.admin)
            .await
            .unwrap();
            harness::sign_in(journey).await;
            let page = &journey.page;
            page.goto(&format!("{}/households/persistence-fixture/dashboard", journey.origin), None).await.unwrap();
            expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();

            let timeline: serde_json::Value = page.evaluate(
                "() => {
                    const rows = [...document.querySelectorAll('#dashboard [data-dashboard-task]')];
                    const links = [...document.querySelectorAll('#dashboard button[data-dose-form-url*=\"record_occurrence_key=\"]')].filter(anchor => anchor.getClientRects().length).map(anchor => {
                        const url = new URL(anchor.dataset.doseFormUrl, location.href);
                        return {
                            key: url.searchParams.get('record_occurrence_key'),
                            source: url.searchParams.get('record_source_id'),
                            kind: url.searchParams.get('record_source_type'),
                            person: url.searchParams.get('record_person_id'),
                        };
                    });
                    return {
                        rows: rows.length,
                        slots: rows.filter(row => row.textContent.includes('Synthetic timeline medicine')).length,
                        times: rows
                            .filter(row => row.textContent.includes('Synthetic timeline medicine'))
                            .map(row => (row.querySelector('time') || {}).textContent || null),
                        links,
                    };
                }",
                None::<&()>,
            ).await.unwrap();
            let slots = timeline["slots"].as_u64().unwrap() as usize;
            assert_eq!(slots, 3, "each of the three daily slots must render once: {timeline}");
            let links: Vec<_> = timeline["links"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|link| link["source"].as_str() == Some(scheduled.id.to_string().as_str()))
                .collect();
            let keys: std::collections::HashSet<_> =
                links.iter().filter_map(|link| link["key"].as_str()).collect();
            assert_eq!(links.len(), keys.len(), "occurrence keys must be unique per slot: {links:?}");
            assert!(
                links.iter().all(|link| link["kind"] == "schedule" && link["person"] == "73001"),
                "default view is the signed-in person's timeline: {links:?}"
            );
            let due = due_before_now(&times);
            assert!(
                links.len() <= due,
                "future occurrences stay visible but cannot be recorded yet: {links:?}"
            );
            let rendered: Vec<_> = timeline["times"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|time| time.as_str().map(str::to_owned))
                .collect();
            assert_eq!(rendered, times.to_vec(), "every scheduled time must be present in chronological order: {timeline}");

            expect(page.locator("[data-dashboard-taken]").first()).to_be_visible().await.unwrap();
            expect(page.get_by_text("As needed", true).first()).to_be_visible().await.unwrap();
            expect(page.locator("#dashboard button[data-dose-form-url*='record_source_type=person_medication']")).to_be_visible().await.unwrap();
            assert_eq!(
                page.locator("#dashboard a[href*='dashboard_date=']").count().await.unwrap(),
                0,
                "the timeline must not offer date navigation"
            );
            expect(page.locator("#dashboard-insights-title")).to_have_count(0).await.unwrap();
            expect(page.locator("#dashboard .dashboard-stock").get_by_role(AriaRole::Link, harness::named("Inventory"))).to_be_visible().await.unwrap();

            for (size, viewport) in [("desktop", Viewport { width: 1280, height: 900 }), ("mobile", Viewport { width: 360, height: 800 })] {
                page.set_viewport_size(viewport).await.unwrap();
                let overflow: bool = page.evaluate(
                    "() => document.documentElement.scrollWidth > document.documentElement.clientWidth",
                    None::<&()>,
                ).await.unwrap();
                assert!(!overflow, "horizontal overflow at {size} viewport");
                let (path, options) = screenshot(&format!("timeline-{size}.png"));
                page.screenshot_to_file(&path, options).await.unwrap();
            }

            page.goto(&format!("{}/households/persistence-fixture/dashboard?dashboard_person_id=all", journey.origin), None).await.unwrap();
            expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
            let (path, options) = screenshot("timeline-everyone.png");
            page.screenshot_to_file(&path, options).await.unwrap();
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_timeline_records_a_dose_against_its_occurrence() {
    harness::journey(
        Viewport {
            width: 1280,
            height: 900,
        },
        |journey| {
            Box::pin(async move {
                seed_medication(journey, 80004, "Synthetic recorded medicine").await;
                let times = ["00:00", "23:59"].map(str::to_string);
                let scheduled = seed_schedule(journey, 80004, 73001, &times).await;
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/dashboard?dashboard_person_id=73001&dashboard_grouping=time",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("body[data-navigation-ready]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                let action = page
                    .locator(format!(
                        "#dashboard button[data-dose-form-url*='record_source_id={}'][data-dose-form-url*='record_occurrence_key=']:visible",
                        scheduled.id
                    ))
                    .first();
                action.press("Enter", None).await.unwrap();
                let dialog = page.locator("#record-dose-dialog");
                let form = dialog.locator("form[data-dose-form]");
                expect(form.clone()).to_be_visible().await.unwrap();
                let stock = form.locator("select[name=taken_from_medication_id]");
                expect(stock.clone()).to_have_value("80004").await.unwrap();
                assert_eq!(stock.locator("option").count().await.unwrap(), 1);
                let (path, options) = screenshot("record-dialog.png");
                page.screenshot_to_file(&path, options).await.unwrap();
                let key = form.locator("[name=record_occurrence_key]").get_attribute("value").await.unwrap().unwrap();
                page.evaluate::<()>("() => { window.doseShell = document.querySelector('.app-sidebar'); const url = new URL(location.href); url.searchParams.append('tag', 'keep'); url.hash = 'routine'; history.replaceState({retained: true}, '', url); }", None::<()>).await.unwrap();
                form.locator("[name=actual_dose_amount]")
                    .fill("3", None)
                    .await
                    .unwrap();
                let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
                page.on_request(move |request| {
                    if request.is_navigation_request() || matches!(request.resource_type(), "xhr" | "fetch") {
                        let _ = send.send((request.method(), request.url().ends_with("/dashboard/doses/80004"), request.is_navigation_request()));
                    }
                    async { Ok(()) }
                }).await.unwrap();
                form.locator("button[type=submit]")
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("#dashboard"))
                    .to_be_visible()
                    .await
                    .unwrap();

                let recorded_row = page.locator(format!(".dashboard-timeline-row[data-occurrence-key='{key}']"));
                expect(recorded_row.locator("[data-dashboard-taken]")).to_contain_text("Taken").await.unwrap();
                expect(page.locator("[data-dashboard-dose-announcement]")).to_have_text("Dose recorded.").await.unwrap();
                expect(page.locator("[data-dashboard-dose-notice]")).to_have_count(0).await.unwrap();
                let shell_preserved: bool = page.evaluate("() => window.doseShell === document.querySelector('.app-sidebar') && history.state.retained === true && location.hash === '#routine'", None::<&()>).await.unwrap();
                assert!(shell_preserved, "the existing document shell and history survive the save");
                assert_eq!(page.url(), format!("{}/households/persistence-fixture/dashboard?dashboard_person_id=73001&dashboard_grouping=time&tag=keep#routine", journey.origin));

                let takes = medication_takes::Entity::find()
                    .filter(medication_takes::Column::ScheduleId.eq(scheduled.id))
                    .all(&journey.admin)
                    .await
                    .unwrap();
                assert_eq!(
                    takes.len(),
                    1,
                    "one dose recorded against the schedule: {takes:?}"
                );
                assert_eq!(
                    takes[0].dose_amount,
                    Some(Decimal::new(3, 0)),
                    "the actual amount given is preserved"
                );
                assert!(!takes[0].historical_entry);
                let occurrence = dose_occurrence::Entity::find().filter(dose_occurrence::Column::MedicationTakeId.eq(takes[0].id))
                    .one(&journey.admin).await.unwrap().unwrap();
                assert_eq!(occurrence.schedule_id, Some(scheduled.id));
                assert_eq!(occurrence.position, 1);
                assert_eq!(occurrence.outcome, "taken");
                expect(recorded_row).to_have_attribute("data-medication-take-id", &takes[0].id.to_string()).await.unwrap();
                expect(page.locator(".dashboard-stock li:has(a[href$='/80004'])").get_by_text("7 units", true)).to_be_visible().await.unwrap();
                let observed: Vec<_> = std::iter::from_fn(|| requests.try_recv().ok()).collect();
                assert_eq!(observed, [("POST".to_owned(), true, false)]);
                crate::interaction::expect_no_follow_up(&mut requests).await.unwrap();
                let medication = medications::Entity::find_by_id(80004)
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    medication.current_supply,
                    Some(Decimal::new(7, 0)),
                    "stock is deducted once"
                );

                expect(
                    page.locator(".dashboard-timeline-row[data-status=taken] .dashboard-row-content > p")
                        .first(),
                )
                .to_contain_text("3 tablets")
                .await
                .unwrap();
                assert_eq!(
                    page.locator(format!(
                        "#dashboard button[data-dose-form-url*='record_source_id={}'][data-dose-form-url*='record_occurrence_key=']:visible",
                        scheduled.id
                    ))
                    .count()
                    .await
                    .unwrap(),
                    due_before_now(&times) - 1,
                    "only the still-open due occurrences keep record actions"
                );
                let (path, options) = screenshot("recorded-in-place-desktop.png");
                page.screenshot_to_file(&path, options).await.unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_timeline_cancelling_record_dialog_restores_occurrence_focus() {
    harness::journey(Viewport { width: 1280, height: 900 }, |journey| {
        Box::pin(async move {
            seed_medication(journey, 80005, "Synthetic focus medicine").await;
            let mut source = seed_schedule(journey, 80005, 73001, &[]).await.into_active_model();
            source.max_daily_doses = Set(Some(2));
            let scheduled = source.update(&journey.admin).await.unwrap();
            harness::sign_in(journey).await;
            let page = &journey.page;
            let selector = format!(
                "#dashboard button[data-dose-form-url*='record_source_id={}'][data-dose-form-url*='record_occurrence_key=']:visible",
                scheduled.id
            );
            for (size, width, height) in [("desktop", 1280, 900)] {
                page.set_viewport_size(Viewport { width, height }).await.unwrap();
                for cancel in ["escape", "button"] {
                    page.goto(&format!("{}/households/persistence-fixture/dashboard", journey.origin), None).await.unwrap();
                    expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
                    let links = page.locator(&selector);
                    assert_eq!(links.count().await.unwrap(), 2, "both untimed daily slots must be available");
                    let action = links.nth(1);
                    let href: String = action.evaluate("button => button.dataset.doseFormUrl", None::<&()>).await.unwrap();
                    action.press("Enter", None).await.unwrap();
                    let dialog = page.locator("#record-dose-dialog");
                    expect(dialog.clone()).to_be_visible().await.unwrap();
                    if cancel == "escape" {
                        page.keyboard().press("Escape", None).await.unwrap();
                    } else {
                        dialog.locator("[data-dialog-close]").press("Enter", None).await.unwrap();
                    }
                    expect(dialog).to_be_hidden().await.unwrap();
                    let focused: String = page.evaluate("() => document.activeElement instanceof HTMLButtonElement ? document.activeElement.dataset.doseFormUrl : ''", None::<&()>).await.unwrap();
                    assert_eq!(focused, href, "focus must return to the second occurrence's action");
                    let clear: bool = page.evaluate("() => { const a = document.activeElement; const r = a.getBoundingClientRect(); return r.top >= 60 && r.bottom <= innerHeight - 90 && document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) === a; }", None::<&()>).await.unwrap();
                    assert!(clear, "the restored occurrence action must be clear of fixed navigation");
                    let (path, options) = screenshot(&format!("focus-{size}-{cancel}.png"));
                    page.screenshot_to_file(&path, options).await.unwrap();
                }
            }
        })
    }).await;
}

async fn seed_skip_dashboard(journey: &harness::Journey) -> schedules::Model {
    schedules::Entity::delete_many()
        .filter(schedules::Column::HouseholdId.eq(72001))
        .filter(schedules::Column::PersonId.eq(73001))
        .exec(&journey.admin)
        .await
        .unwrap();
    seed_medication(journey, 80006, "Synthetic outcome medicine").await;
    let times = ["00:00", "23:59"].map(str::to_string);
    let source = seed_schedule(journey, 80006, 73001, &times).await;
    harness::sign_in(journey).await;
    source
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_skip_falls_back_to_the_exact_dose_without_dashboard_script() {
    harness::journey(Viewport { width: 360, height: 800 }, |journey| {
        Box::pin(async move {
            seed_skip_dashboard(journey).await;
            let page = &journey.page;
            page.route("**/assets/*/js/dashboard.js", |route| async move { route.abort(None).await }).await.unwrap();
            let url = format!("{}/households/persistence-fixture/dashboard?dashboard_person_id=73001&dashboard_grouping=time#routine", journey.origin);
            page.goto(&url, None).await.unwrap();
            let mut budget = crate::interaction::Interaction::observe(journey).await;
            budget.begin();
            page.locator("[data-dashboard-next-action] a[data-dashboard-skip]").press("Enter", None).await.unwrap();
            let target = page.locator("article:target");
            expect(target.clone()).to_be_focused().await.unwrap();
            budget.assert_requests(journey, "open native Skip", &[("GET", true)], 35).await;
            target.locator("button[data-dialog-open^='dose-not_taken-']").press("Enter", None).await.unwrap();
            let form = page.locator("dialog[open] form[data-outcome-action=not_taken]");
            form.locator("textarea[name=note]").fill("Synthetic note", None).await.unwrap();
            form.locator("select[name=reason]").select_option("refused", None).await.unwrap();
            form.locator("button[type=submit]").press("Enter", None).await.unwrap();
            expect(page.locator("[data-dose-outcome]").first()).to_contain_text("Not taken").await.unwrap();
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_timeline_not_taken_targets_its_exact_occurrence() {
    harness::journey(
        Viewport {
            width: 360,
            height: 800,
        },
        |journey| {
            Box::pin(async move {
                let source = seed_skip_dashboard(journey).await;
                let page = &journey.page;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/dashboard?dashboard_person_id=73001&dashboard_grouping=time#routine",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("body[data-navigation-ready]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                let key = page.locator("[data-dashboard-next-action]").get_attribute("data-occurrence-key").await.unwrap().unwrap();
                let row = page.locator(format!(
                    "[data-occurrence-key='{key}']:has(a:visible:text-is('Skip'))"
                ));
                let action = row.get_by_role(AriaRole::Link, Some(playwright_rs::protocol::GetByRoleOptions::default().name("Skip · Synthetic outcome medicine").exact(false)));
                let mut budget = crate::interaction::Interaction::observe(journey).await;
                page.evaluate::<()>(r"() => {
                    window.skipUrl = location.href;
                    const tray = document.querySelector('[data-dashboard-next-action]');
                    const animate = tray.animate.bind(tray);
                    tray.animate = (...args) => {
                        window.skipDeparture = true;
                        return animate(...args);
                    };
                }", None::<()>).await.unwrap();
                let fallback: String = action.evaluate("a => a.href", None::<&()>).await.unwrap();
                let form = page.locator("dialog[open] form[data-outcome-action=not_taken]");
                for (width, height) in [(1280, 960), (360, 800)] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    action.press("Enter", None).await.unwrap();
                    expect(form.clone()).to_be_visible().await.unwrap();
                    page.keyboard().press("Escape", None).await.unwrap();
                    expect(action.clone()).to_be_focused().await.unwrap();
                }
                budget.begin();
                action.press("Enter", None).await.unwrap();
                expect(form.clone()).to_be_visible().await.unwrap();
                budget.assert_requests(journey, "open Skip", &[("GET", false)], 35).await;
                let bytes: u64 = page.evaluate("() => performance.getEntriesByType('resource').filter(entry => new URL(entry.name).pathname.endsWith('/doses')).at(-1).decodedBodySize", None::<()>).await.unwrap();
                assert!((1..=3000).contains(&bytes), "Skip dialog used {bytes} bytes");
                for (size, width, height) in [("desktop", 1280, 960), ("mobile", 360, 800)] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    for theme in ["dark", "light"] {
                        harness::device_appearance(page, theme).await;
                        let (path, options) = screenshot(&format!("skip-{size}-{theme}.png"));
                        page.screenshot_to_file(&path, options).await.unwrap();
                    }
                }
                form.locator("textarea[name=note]").fill("Synthetic note", None).await.unwrap();
                form.evaluate::<()>("form => { const reason = form.elements.reason; reason.add(new Option('Unknown', 'unknown', true, true)); }", None::<&()>).await.unwrap();
                form.locator("button[type=submit]").press("Enter", None).await.unwrap();
                expect(form.locator("[data-dialog-error-focus]")).to_be_focused().await.unwrap();
                assert!(page.evaluate::<bool>("() => !window.skipDeparture && location.href === window.skipUrl", None::<()>).await.unwrap());
                form.locator("select[name=reason]")
                    .select_option("refused", None)
                    .await
                    .unwrap();
                budget.begin();
                form.locator("button[type=submit]")
                    .press("Enter", None)
                    .await
                    .unwrap();
                let skipped = page.locator(".dashboard-timeline-row[data-status=not_taken]");
                expect(skipped.locator("[data-marker=timeline_skipped]")).to_be_visible().await.unwrap();
                expect(skipped.get_by_text("Skipped", true)).to_be_visible().await.unwrap();
                budget.assert_save(journey, "skip scheduled occurrence", false, 94).await;
                let bytes: u64 = page.evaluate("() => performance.getEntriesByType('resource').filter(entry => new URL(entry.name).pathname.endsWith('/dashboard')).at(-1).decodedBodySize", None::<()>).await.unwrap();
                assert!((1..=20_000).contains(&bytes), "Skip refresh used {bytes} bytes");
                assert!(page.evaluate::<bool>("() => window.skipDeparture && location.href === window.skipUrl", None::<()>).await.unwrap());
                let outcomes = dose_occurrence::Entity::find()
                    .filter(dose_occurrence::Column::ScheduleId.eq(source.id))
                    .all(&journey.admin)
                    .await
                    .unwrap();
                assert_eq!(outcomes.len(), 1);
                assert_eq!(outcomes[0].position, 1);
                assert_eq!(outcomes[0].outcome, "not_taken");
                assert_eq!(outcomes[0].reason.as_deref(), Some("refused"));
                assert_eq!(outcomes[0].note.as_deref(), Some("Synthetic note"));
                let medicine = medications::Entity::find_by_id(80006)
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(medicine.current_supply, Some(Decimal::new(10, 0)));
                assert_eq!(
                    medication_takes::Entity::find()
                        .filter(medication_takes::Column::ScheduleId.eq(source.id))
                        .all(&journey.admin)
                        .await
                        .unwrap()
                        .len(),
                    0
                );
                page.goto(&fallback, None).await.unwrap();
                let target = page.locator("article:target");
                expect(target.clone()).to_be_focused().await.unwrap();
                expect(target.locator("[data-dose-outcome]")).to_contain_text("Not taken").await.unwrap();
                assert!(target.evaluate::<bool>("article => article.getBoundingClientRect().top >= 60", None::<&()>).await.unwrap());
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_timeline_as_needed_dialog_selects_source_and_stock_without_an_occurrence() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                seed_medication(journey, 80004, "Synthetic as-needed medicine").await;
                seed_medication(journey, 80005, "Synthetic replacement stock").await;
                for id in [80004, 80005] {
                    let mut medicine = medications::Entity::find_by_id(id)
                        .one(&journey.admin)
                        .await
                        .unwrap()
                        .unwrap()
                        .into_active_model();
                    medicine.dmd_system = Set(Some("https://dmd.nhs.uk".into()));
                    medicine.dmd_concept_class = Set(Some("AMP".into()));
                    medicine.dmd_code = Set(Some("123456789".into()));
                    if id == 80004 {
                        medicine.current_supply = Set(Some(Decimal::ZERO));
                    }
                    medicine.update(&journey.admin).await.unwrap();
                }
                let mut source = seed_schedule(journey, 80004, 73001, &[])
                    .await
                    .into_active_model();
                source.schedule_type = Set(4);
                let source = source.update(&journey.admin).await.unwrap();
                seed_medication(journey, 80006, "Synthetic as-needed medicine on cooldown").await;
                let mut waiting = seed_schedule(journey, 80006, 73001, &[]).await.into_active_model();
                waiting.schedule_type = Set(4);
                waiting.min_hours_between_doses = Set(Some(2));
                let waiting = waiting.update(&journey.admin).await.unwrap();
                seed_schedule(journey, 80006, 73001, &["23:59".into()]).await;
                let now = chrono::Utc::now().naive_utc();
                medication_takes::Entity::insert(medication_takes::ActiveModel {
                    household_id: Set(72001),
                    schedule_id: Set(Some(waiting.id)),
                    dose_amount: Set(Some(Decimal::ONE)),
                    dose_unit: Set(Some("tablet".into())),
                    taken_at: Set(Some(now - chrono::Duration::minutes(40))),
                    portable_id: Set(uuid::Uuid::new_v4().to_string()),
                    created_at: Set(now), updated_at: Set(now),
                    ..Default::default()
                }).exec(&journey.admin).await.unwrap();
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/dashboard",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("body[data-navigation-ready]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                let section = page.locator("details:has(.dashboard-as-needed-choices)");
                let card = section.locator(format!("[data-row-id='schedule-{}-as-needed']", waiting.id));
                expect(card.locator(".dashboard-status")).to_have_text("Wait 1 hour 20 minutes").await.unwrap();
                assert!(card.locator(".dashboard-status").evaluate::<bool>("s => s.tabIndex < 0 && !s.closest('a,button,summary')", None::<()>).await.unwrap());
                assert_eq!(card.locator("[data-dashboard-action]").count().await.unwrap(), 0);
                assert_eq!(section.locator("article summary, a:text-is('Skip')").count().await.unwrap(), 0);
                expect(card.locator("h3 a[href*='/doses']")).to_be_visible().await.unwrap();
                for (width, height, size) in [(1280, 900, "desktop"), (390, 844, "mobile")] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    section.evaluate::<bool>("section => { section.scrollIntoView({block: 'center', behavior: 'instant'}); return true; }", None::<()>).await.unwrap();
                    let (path, options) = screenshot(&format!("as-needed-controls-{size}.png"));
                    page.screenshot_to_file(&path, options).await.unwrap();
                    harness::device_appearance(page, "dark").await;
                    let toggle = section.locator("summary");
                    toggle.press("Enter", None).await.unwrap();
                    expect(card.clone()).to_be_hidden().await.unwrap();
                    section.evaluate::<()>("async el => { await Promise.all(el.getAnimations({subtree:true}).map(a => a.finished)); el.scrollIntoView({block:'center', behavior:'instant'}); }", None::<()>).await.unwrap();
                    let (path, options) = screenshot(&format!("as-needed-collapsed-{size}.png"));
                    page.screenshot_to_file(&path, options).await.unwrap();
                    toggle.press("Enter", None).await.unwrap();
                    expect(card.clone()).to_be_visible().await.unwrap();
                    harness::device_appearance(page, "light").await;
                }
                let scheduled = page.locator(".dashboard-timeline-row:has(time:text-is('23:59')):has(h3 a:text-is('Synthetic as-needed medicine on cooldown'))");
                assert!(scheduled.evaluate::<bool>(r"row => {
                    const due = Date.parse(row.querySelector('time').dateTime);
                    const now = Date.parse(document.querySelector('[aria-current=time] time').dateTime);
                    const label = row.querySelector('[data-status=cooldown]').innerText;
                    const hours = Number(label.match(/(\d+) hours?/)?.[1] ?? 0);
                    const minutes = Number(label.match(/(\d+) minutes?/)?.[1] ?? 0);
                    return hours * 60 + minutes === Math.max(80, Math.ceil((due - now) / 60000));
                }", None::<()>).await.unwrap(), "Wait must cover both dose spacing and the scheduled time");
                section
                    .locator(format!("button[data-dose-form-url*='record_source_id={}']", source.id))
                    .click(None)
                    .await
                    .unwrap();
                let form = page.locator("#record-dose-dialog form[data-dose-form]");
                expect(form.clone()).to_be_visible().await.unwrap();
                expect(form.get_by_text("As-needed medication", true)).to_be_visible().await.unwrap();
                expect(form.locator("[name=source_id]"))
                    .to_have_value(&source.id.to_string())
                    .await
                    .unwrap();
                expect(form.locator("[name=source_type]"))
                    .to_have_value("schedule")
                    .await
                    .unwrap();
                let stock = form.locator("select[name=taken_from_medication_id]");
                expect(stock.clone()).to_have_value("80005").await.unwrap();
                assert_eq!(stock.locator("option").count().await.unwrap(), 1);
                assert_eq!(
                    form.locator("[name=record_occurrence_key]")
                        .count()
                        .await
                        .unwrap(),
                    0
                );
                assert_eq!(
                    form.locator("[name=record_occurrence_etag]")
                        .count()
                        .await
                        .unwrap(),
                    0
                );
                let (path, options) = screenshot("as-needed-dialog-mobile.png");
                page.screenshot_to_file(&path, options).await.unwrap();
                form.locator("button[type=submit]")
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("[data-dashboard-dose-announcement]")).to_have_text("Dose recorded.").await.unwrap();
                expect(page.locator("[data-dashboard-action][data-pending-dose]")).to_have_count(0).await.unwrap();
                expect(page.locator("[data-dashboard-dose-notice]")).to_have_count(0).await.unwrap();
                let stock = medications::Entity::find_by_id(80005)
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(stock.current_supply, Some(Decimal::new(8, 0)));
                let takes = medication_takes::Entity::find()
                    .filter(medication_takes::Column::ScheduleId.eq(source.id))
                    .all(&journey.admin)
                    .await
                    .unwrap();
                assert_eq!(takes.len(), 1);
                assert_eq!(takes[0].taken_from_medication_id, Some(80005));
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_skip_rejects_a_resolved_dose_without_blocking_other_actions() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                let source = seed_skip_dashboard(journey).await;
                seed_medication(journey, 80007, "Synthetic second medicine").await;
                let other = seed_schedule(journey, 80007, 73001, &["00:00".into()]).await;
                let page = &journey.page;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/dashboard?dashboard_person_id=73001",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                let action = |id: i64| {
                    page.locator(format!(
                        "a[data-dashboard-skip][href*='/schedules/{id}/doses?']:visible"
                    ))
                    .first()
                };
                let skip = action(source.id);
                skip.clone().press("Enter", None).await.unwrap();
                let dialog = page.locator("#record-dose-dialog[open]");
                let form = dialog.locator("form[data-outcome-action=not_taken]");
                expect(form.clone()).to_be_visible().await.unwrap();
                let saved: bool = form
                    .evaluate(
                        r"async form => {
                            const body = new URLSearchParams(new FormData(form));
                            body.set('reason', 'asleep');
                            const result = await fetch(form.action, { method: 'POST', body });
                            return result.ok && result.redirected;
                        }",
                        None::<&()>,
                    )
                    .await
                    .unwrap();
                assert!(saved);
                form.locator("select[name=reason]")
                    .select_option("refused", None)
                    .await
                    .unwrap();
                form.locator("button[type=submit]")
                    .press("Enter", None)
                    .await
                    .unwrap();
                let rejection = dialog.locator("[data-dialog-error-focus]");
                expect(rejection.clone()).to_be_focused().await.unwrap();
                expect(rejection)
                    .to_contain_text("Dose record changed")
                    .await
                    .unwrap();
                expect(dialog.locator("button[type=submit]"))
                    .to_have_count(0)
                    .await
                    .unwrap();
                page.keyboard().press("Escape", None).await.unwrap();
                expect(skip).to_be_focused().await.unwrap();
                expect(page.locator("[data-dashboard-dose-notice]"))
                    .to_have_count(0)
                    .await
                    .unwrap();
                action(other.id).press("Enter", None).await.unwrap();
                expect(dialog)
                    .to_contain_text("Synthetic second medicine")
                    .await
                    .unwrap();
                let decisions = dose_occurrence::Entity::find()
                    .filter(dose_occurrence::Column::ScheduleId.eq(source.id))
                    .all(&journey.admin)
                    .await
                    .unwrap();
                assert_eq!(decisions.len(), 1);
                assert_eq!(decisions[0].reason.as_deref(), Some("asleep"));
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_skip_distinguishes_a_lost_response_from_a_failed_refresh() {
    harness::journey(Viewport { width: 320, height: 760 }, |journey| {
        Box::pin(async move {
            seed_medication(journey, 80006, "Syntheticextendedreleasecombinationformulation").await;
            let source = seed_schedule(journey, 80006, 73001, &["00:00".into()]).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            let url = format!("{}/households/persistence-fixture/dashboard?dashboard_person_id=73001", journey.origin);
            let action = page.locator(format!("a[data-dashboard-skip][href*='/schedules/{}/doses?']:visible", source.id));
            let dialog = page.locator("dialog[open]:has(form[data-outcome-action=not_taken])");
            let submit = dialog.locator("button[type=submit]");
            let outcomes = || dose_occurrence::Entity::find().filter(dose_occurrence::Column::ScheduleId.eq(source.id)).all(&journey.admin);
            page.goto(&url, None).await.unwrap();
            page.evaluate::<()>("() => { document.querySelector('#dashboard').dataset.dashboardViewer = 'stale'; }", None::<()>).await.unwrap();
            action.press("Enter", None).await.unwrap();
            page.wait_for_function("() => document.querySelector('#dashboard')?.dataset.dashboardViewer !== 'stale' && document.body.hasAttribute('data-navigation-ready')", None).await.unwrap();
            expect(dialog.clone()).to_have_count(0).await.unwrap();
            assert!(outcomes().await.unwrap().is_empty());
            action.press("Enter", None).await.unwrap();
            expect(dialog.clone()).to_be_visible().await.unwrap();
            assert!(dialog.locator(".modal-box").evaluate::<bool>("box => box.scrollWidth <= box.clientWidth", None::<&()>).await.unwrap());
            page.evaluate::<()>(r"() => {
                const original = window.fetch;
                window.skipPosts = 0;
                window.fetch = (url, options) => {
                    if (options?.method !== 'POST') return original(url, options);
                    window.skipPosts++;
                    return Promise.reject(new TypeError('lost response'));
                };
            }", None::<()>).await.unwrap();
            submit.press("Enter", None).await.unwrap();
            let unknown = dialog.locator("[data-dashboard-dose-notice]");
            expect(unknown.clone()).to_be_focused().await.unwrap();
            expect(unknown.clone()).to_contain_text("whether the dose was marked as skipped").await.unwrap();
            expect(submit.clone()).to_be_hidden().await.unwrap();
            dialog.locator("form").evaluate::<()>("form => { form.requestSubmit(); }", None::<&()>).await.unwrap();
            assert_eq!(page.evaluate::<i32>("() => window.skipPosts", None::<()>).await.unwrap(), 1);
            assert!(outcomes().await.unwrap().is_empty());
            page.reload(None).await.unwrap();
            action.press("Enter", None).await.unwrap();
            expect(dialog.clone()).to_be_visible().await.unwrap();
            page.evaluate::<()>(r"() => {
                const original = window.fetch;
                window.fetch = (url, options) => new Headers(options?.headers).has('X-MedTracker-Dashboard-Fragment')
                    ? Promise.reject(new TypeError('lost refresh')) : original(url, options);
            }", None::<()>).await.unwrap();
            submit.press("Enter", None).await.unwrap();
            let confirmed = page.locator("[data-dashboard-dose-fallback] [data-dashboard-dose-notice]");
            expect(confirmed.clone()).to_contain_text("Dose marked as skipped. Refresh Today").await.unwrap();
            expect(page.locator("[data-dashboard-skip][href], button[data-dashboard-action]:enabled")).to_have_count(0).await.unwrap();
            confirmed.locator("a").press("Enter", None).await.unwrap();
            expect(page.locator("[data-marker=timeline_skipped]")).to_be_visible().await.unwrap();
            assert_eq!(outcomes().await.unwrap().len(), 1);
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_dose_network_recovery_distinguishes_confirmed_and_unknown_saves() {
    harness::journey(Viewport { width: 1280, height: 900 }, |journey| {
        Box::pin(async move {
            seed_medication(journey, 80004, "Synthetic network recovery medicine").await;
            let scheduled = seed_schedule(journey, 80004, 73001, &["00:00".into()]).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            let url = format!("{}/households/persistence-fixture/dashboard?dashboard_person_id=73001&dashboard_grouping=time", journey.origin);
            page.goto(&url, None).await.unwrap();
            let opener = page.locator("#dashboard button[data-dose-form-url*='record_occurrence_key=']:visible").first();
            let dialog = page.locator("#record-dose-dialog");
            let form = dialog.locator("form[data-dose-form]");
            let amount = form.locator("[name=actual_dose_amount]");
            let submit = form.locator("button[type=submit]");
            opener.press("Enter", None).await.unwrap();
            expect(form.clone()).to_be_visible().await.unwrap();
            amount.fill("3", None).await.unwrap();

            // An actual server rejection preserves the draft and focuses the error summary.
            let key = form.locator("[name=record_occurrence_key]");
            let original = key.get_attribute("value").await.unwrap().unwrap();
            key.evaluate::<()>("key => { key.value = 'invalid'; }", None::<&()>).await.unwrap();
            page.evaluate::<()>("() => { const original = window.fetch; window.fetch = (url, options) => { if (options?.method !== 'POST') return original(url, options); return new Promise(resolve => { window.releaseDose = () => { window.fetch = original; resolve(original(url, options)); }; }); }; }", None::<()>).await.unwrap();
            submit.press("Enter", None).await.unwrap();
            expect(dialog.locator("[data-dashboard-dose-saving]")).to_contain_text("Saving").await.unwrap();
            page.keyboard().press("Escape", None).await.unwrap();
            expect(dialog.clone()).to_be_visible().await.unwrap();
            let cancel_disabled: bool = dialog.locator("[data-dialog-close]").evaluate("button => button.disabled", None::<&()>).await.unwrap();
            assert!(cancel_disabled, "the submitted draft stays available until the save outcome is known");
            page.evaluate::<()>("() => { window.releaseDose(); }", None::<()>).await.unwrap();
            expect(dialog.locator("[data-dialog-error-focus]")).to_be_focused().await.unwrap();
            expect(amount.clone()).to_have_value("3").await.unwrap();
            let cancel_disabled: bool = dialog.locator("[data-dialog-close]").evaluate("button => button.disabled", None::<&()>).await.unwrap();
            assert!(!cancel_disabled, "a definitive rejection restores ordinary cancellation");
            key.evaluate::<()>("(key, original) => { key.value = original; }", Some(&original)).await.unwrap();

            // Losing the POST response gives neither a success claim nor a retry action.
            page.evaluate::<()>("() => { window.dosePosts = 0; const fetchOriginal = window.fetch; window.fetch = (url, options) => { if (options?.method === 'POST' && new Headers(options.headers).has('X-MedTracker-Dashboard-Dose')) { window.dosePosts++; return Promise.reject(new TypeError('connection lost')); } return fetchOriginal(url, options); }; }", None::<()>).await.unwrap();
            submit.press("Enter", None).await.unwrap();
            let unknown = dialog.locator("[data-dashboard-dose-notice][role=alert]");
            expect(unknown.clone()).to_be_focused().await.unwrap();
            expect(unknown.clone()).to_contain_text("confirm whether the dose was recorded").await.unwrap();
            expect(amount.clone()).to_have_value("3").await.unwrap();
            expect(submit.clone()).to_be_hidden().await.unwrap();
            assert!(form.get_attribute("aria-busy").await.unwrap().is_none());
            form.evaluate::<()>("form => { form.requestSubmit(); }", None::<&()>).await.unwrap();
            let posts: i32 = page.evaluate("() => window.dosePosts", None::<&()>).await.unwrap();
            assert_eq!(posts, 1);
            let take_count = || medication_takes::Entity::find().filter(medication_takes::Column::ScheduleId.eq(scheduled.id)).all(&journey.admin);
            assert!(take_count().await.unwrap().is_empty());
            unknown.locator("a").press("Enter", None).await.unwrap();
            page.wait_for_function(
                "() => document.readyState === 'complete' && typeof window.dosePosts === 'undefined'",
                None,
            ).await.unwrap();
            assert_eq!(page.url(), url);

            // A successful POST followed by a lost GET gives a confirmed save and a safe refresh.
            opener.press("Enter", None).await.unwrap();
            expect(form.clone()).to_be_visible().await.unwrap();
            amount.fill("3", None).await.unwrap();
            page.evaluate::<()>("() => { const fetchOriginal = window.fetch; window.fetch = (url, options) => { if (options?.method === 'POST') return fetchOriginal(url, options).then(r => new Response('', {headers: r.headers})); return fetchOriginal(url, options); }; }", None::<()>).await.unwrap();
            submit.press("Enter", None).await.unwrap();
            let confirmed = page.locator("[data-dashboard-dose-fallback] [data-dashboard-dose-notice]");
            expect(confirmed.clone()).to_be_focused().await.unwrap();
            expect(confirmed.clone()).to_contain_text("Dose recorded. Refresh Today to update the timeline.").await.unwrap();
            expect(dialog).to_be_hidden().await.unwrap();
            expect(page.locator("button[data-dashboard-action]:enabled")).to_have_count(0).await.unwrap();
            assert_eq!(take_count().await.unwrap().len(), 1);
            expect(page.locator(".dashboard-timeline-row[data-status=taken]")).to_be_hidden().await.unwrap();
            confirmed.locator("a").press("Enter", None).await.unwrap();
            assert_eq!(page.url(), url);
            expect(page.locator(".dashboard-timeline-row[data-status=taken]")).to_be_visible().await.unwrap();
            assert_eq!(take_count().await.unwrap().len(), 1);

            seed_medication(journey, 80005, "Synthetic native fallback medicine").await;
            let next = seed_schedule(journey, 80005, 73001, &["00:00".into()]).await;
            let next_opener = page.locator(format!("#dashboard button[data-dose-form-url*='record_source_id={}&'][data-dose-form-url*='record_occurrence_key=']:visible", next.id));
            page.goto(&url, None).await.unwrap();
            next_opener.press("Enter", None).await.unwrap();
            expect(form.clone()).to_be_visible().await.unwrap();
            page.context().unwrap().clear_cookies(None).await.unwrap();
            submit.press("Enter", None).await.unwrap();
            expect_page(page).to_have_url(&format!("{}/login", journey.origin)).await.unwrap();
            expect(page.locator("#dashboard")).to_be_hidden().await.unwrap();

            harness::sign_in(journey).await;
            page.route("**/assets/*/js/dashboard.js", |route| async move { route.abort(None).await }).await.unwrap();
            page.goto(&url, None).await.unwrap();
            next_opener.press("Enter", None).await.unwrap();
            expect_page(page).to_have_url(&url).await.unwrap();
            expect(form).to_have_count(0).await.unwrap();
            let next_takes = medication_takes::Entity::find().filter(medication_takes::Column::ScheduleId.eq(next.id)).all(&journey.admin).await.unwrap();
            assert!(next_takes.is_empty());
        })
    }).await;
}
