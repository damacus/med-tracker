use crate::harness;
use med_tracker::models::_entities::person_medications;
use playwright_rs::{expect, protocol::Viewport};
use sea_orm::{ActiveModelTrait, Set};

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn report_outcomes_keep_dates_readable_and_scroll_by_keyboard() {
    harness::journey(Viewport { width: 390, height: 844 }, |journey| {
        Box::pin(async move {
            harness::sign_in(journey).await;
            let page = &journey.page;
            page.goto(&format!("{}/households/persistence-fixture/reports", journey.origin), None).await.unwrap();
            expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
            for (size, width, height) in [("mobile",390,844), ("narrow",320,844), ("desktop",1440,1000)] {
                page.set_viewport_size(Viewport { width, height }).await.unwrap();
                let readable: bool = page.evaluate(r#"() => {
                    const cells = [...document.querySelectorAll('[aria-labelledby="daily-title"] tbody th')];
                    return cells.every(cell => {
                        const range = document.createRange();
                        range.selectNodeContents(cell);
                        return range.getBoundingClientRect().height <= parseFloat(getComputedStyle(cell).lineHeight) + 1;
                    }) && document.documentElement.scrollWidth <= innerWidth;
                }"#, None::<&()>).await.unwrap();
                assert!(readable, "dates must stay on one line without widening the page at {size}");
                let table = page.locator("[aria-labelledby='daily-title'] [role='region']");
                table.press("ArrowRight", None).await.unwrap();
                let keyboard_access: bool = page.evaluate(r#"async () => {
                    const region = document.querySelector('[aria-labelledby="daily-title"] [role="region"]');
                    const deadline = performance.now() + 1000;
                    while (region.scrollWidth > region.clientWidth && region.scrollLeft === 0 && performance.now() < deadline) {
                        await new Promise(requestAnimationFrame);
                    }
                    return document.activeElement === region && (region.scrollWidth <= region.clientWidth || region.scrollLeft > 0);
                }"#, None::<&()>).await.unwrap();
                assert!(keyboard_access, "outcomes must be keyboard-scrollable at {size}");
                let restrained_focus: bool = page.evaluate(r#"() => {
                    const style = getComputedStyle(document.activeElement);
                    return style.outlineStyle === 'none' && style.boxShadow !== 'none';
                }"#, None::<&()>).await.unwrap();
                assert!(restrained_focus, "keyboard focus must remain visible without framing the whole table at {size}");
                page.evaluate::<bool>("() => { document.querySelector('[aria-labelledby=\"daily-title\"] [role=\"region\"]').scrollLeft = 0; document.getElementById('daily-title').scrollIntoView({block:'center'}); return true; }", None::<()>).await.unwrap();
                harness::capture(page, &format!("report-outcomes-{size}")).await;
            }

            let cycle_start = chrono::NaiveDate::from_ymd_opt(2026, 7, 6).unwrap();
            person_medications::ActiveModel {
                id: Set(81001),
                administration_kind: Set(0),
                active: Set(true),
                max_daily_doses: Set(Some(1)),
                dose_cycle: Set(Some(1)),
                created_at: Set(cycle_start.and_hms_opt(12, 0, 0).unwrap()),
                ..Default::default()
            }.update(&journey.admin).await.unwrap();

            page.set_viewport_size(Viewport { width: 320, height: 844 }).await.unwrap();
            let url = format!(
                "{}/households/persistence-fixture/reports?person_id=73001&start_date=2026-07-06&end_date=2026-07-12",
                journey.origin
            );
            assert!(page.goto(&url, None).await.unwrap().unwrap().ok());
            let outcomes = page.locator(".table-scroll[aria-labelledby='daily-title']");
            outcomes.focus().await.unwrap();
            page.keyboard().press("Tab", None).await.unwrap();
            let cycles = page.locator("#cycles-title ~ div:has(> table)");
            expect(cycles).to_be_focused().await.unwrap();
            let ready_to_scroll: bool = page.evaluate(r#"() => {
                const region = document.activeElement;
                const dock = document.querySelector('[data-mobile-shortcuts]');
                return region.matches('[role=region][aria-labelledby=cycles-title][tabindex="0"]:focus-visible')
                    && getComputedStyle(region).boxShadow !== 'none'
                    && region.getBoundingClientRect().bottom <= dock.getBoundingClientRect().top
                    && region.scrollLeft === 0
                    && region.scrollWidth > region.clientWidth;
            }"#, None::<&()>).await.unwrap();
            assert!(ready_to_scroll, "cycles must overflow with visible keyboard focus above the dock at 320px");
            page.keyboard().press("ArrowRight", None).await.unwrap();
            page.wait_for_function(
                "() => document.activeElement.scrollLeft > 0",
                None,
            ).await.unwrap();
            harness::capture(page, "report-cycles-keyboard-narrow").await;

            page.set_viewport_size(Viewport { width: 1440, height: 1000 }).await.unwrap();
            page.evaluate::<bool>(
                "() => { document.getElementById('cycles-title').scrollIntoView({ block: 'center' }); return true; }",
                None::<()>,
            ).await.unwrap();
            harness::capture(page, "report-cycles-keyboard-desktop").await;
        })
    }).await;
}
