use med_tracker::models::_entities::{medication_takes, people, schedules};
use playwright_rs::{
    expect,
    protocol::{AriaRole, FulfillOptions, GetByRoleOptions, Viewport},
};
use sea_orm::{ActiveModelTrait, Set};
use serde_json::{Value, json};

use crate::harness;

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn weekly_recap_distinguishes_current_stock_from_the_report_week() {
    use med_tracker::models::_entities::medications;
    use sea_orm::prelude::Decimal;

    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                medications::ActiveModel {
                    id: Set(80001),
                    current_supply: Set(Some(Decimal::ZERO)),
                    ..Default::default()
                }
                .update(&journey.admin)
                .await
                .unwrap();
                harness::sign_in(journey).await;
                let page = &journey.page;
                let reports = format!("{}/households/persistence-fixture/reports", journey.origin);
                page.goto(&format!("{reports}/weekly/2024-12-30"), None)
                    .await
                    .unwrap();
                let refills =
                    page.get_by_role(AriaRole::Region, harness::named("Refills to arrange"));
                expect(refills.get_by_text("Out of stock", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(refills.get_by_text("Based on current stock", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_text("30 Dec 2024 to 5 Jan 2025", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                let reports_link = page
                    .get_by_role(AriaRole::Navigation, harness::named("Breadcrumb"))
                    .get_by_role(AriaRole::Link, harness::named("Reports"));
                let details =
                    page.get_by_role(AriaRole::Link, harness::named("View detailed report"));
                for (width, height, layout) in [(390, 844, "mobile"), (1440, 1000, "desktop")] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    reports_link.press("Tab", None).await.unwrap();
                    expect(details.clone()).to_be_focused().await.unwrap();
                    for mode in ["light", "dark"] {
                        harness::device_appearance(page, mode).await;
                        harness::capture(page, &format!("weekly-recap-activity-{layout}-{mode}"))
                            .await;
                    }
                }
                page.keyboard().press("Enter", None).await.unwrap();
                expect(page.get_by_role(AriaRole::Heading, harness::named("Health Report")))
                    .to_be_visible()
                    .await
                    .unwrap();
                assert_eq!(
                    page.url(),
                    format!(
                        "{reports}?start_date=2024-12-30&end_date=2025-01-05&report_zone=household"
                    )
                );
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn gp_appointment_waits_for_autosave_before_accepting_input() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let url = format!(
                    "{}/households/persistence-fixture/reports/gp-appointment?person_id=73001",
                    journey.origin
                );
                let ready = std::sync::Arc::new(tokio::sync::Notify::new());
                let requested = std::sync::Arc::new(tokio::sync::Notify::new());
                let signal = requested.clone();
                let release = ready.clone();
                page.route("**/assets/*/js/gp-appointment.js", move |route| {
                    signal.notify_one();
                    let release = release.clone();
                    async move {
                        let _ = tokio::time::timeout(
                            std::time::Duration::from_secs(10),
                            release.notified(),
                        )
                        .await;
                        route.continue_(None).await
                    }
                })
                .await
                .unwrap();
                let reason = page.get_by_label("Why I’m here", true);
                let (navigation, disabled) = tokio::join!(page.goto(&url, None), async {
                    tokio::time::timeout(std::time::Duration::from_secs(10), requested.notified())
                        .await
                        .expect("the editor must load the autosave script");
                    let result = reason
                        .evaluate::<bool>("element => element.matches(':disabled')", None::<()>)
                        .await;
                    ready.notify_one();
                    result
                });
                navigation.unwrap();
                assert!(
                    disabled.unwrap(),
                    "editing must wait for the autosave listener"
                );
                page.unroute("**/assets/*/js/gp-appointment.js")
                    .await
                    .unwrap();
                reason.fill("Fictional early input", None).await.unwrap();
                expect(page.get_by_role(AriaRole::Status, None))
                    .to_have_text("Draft saved")
                    .await
                    .unwrap();
                page.reload(None).await.unwrap();
                expect(reason)
                    .to_have_value("Fictional early input")
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn gp_appointment_saves_incomplete_dose_dates_and_explains_preview_limits() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/reports/gp-appointment?person_id=73001",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                page.get_by_label("Why I’m here", true)
                    .fill("A fictional review", None)
                    .await
                    .unwrap();
                let doses = page.get_by_label("Include recorded doses", true);
                let start = page.get_by_label("From", true);
                let end = page.get_by_label("To", true);
                let preview =
                    page.get_by_role(AriaRole::Button, harness::named("Preview A4 brief"));
                let saved = page.get_by_role(AriaRole::Status, None);
                doses.press("Space", None).await.unwrap();
                start.fill("", None).await.unwrap();
                expect(saved.clone())
                    .to_have_text("Draft saved")
                    .await
                    .unwrap();
                expect(preview.clone()).to_be_disabled().await.unwrap();
                page.reload(None).await.unwrap();
                expect(start.clone()).to_have_value("").await.unwrap();
                expect(doses.clone()).to_be_checked().await.unwrap();
                expect(page.get_by_text("Choose both dates to include recorded doses.", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.locator("#gp-preview-instruction"))
                    .to_have_text("")
                    .await
                    .unwrap();
                harness::capture(page, "gp-appointment-dose-dates-mobile").await;
                start.fill("2024-01-01", None).await.unwrap();
                end.fill("2023-12-31", None).await.unwrap();
                expect(saved.clone())
                    .to_have_text("Draft saved")
                    .await
                    .unwrap();
                expect(preview.clone()).to_be_disabled().await.unwrap();
                end.fill("2025-01-01", None).await.unwrap();
                expect(saved.clone())
                    .to_have_text("Draft saved")
                    .await
                    .unwrap();
                expect(preview.clone()).to_be_enabled().await.unwrap();
                end.fill("2025-01-02", None).await.unwrap();
                expect(saved.clone())
                    .to_have_text("Draft saved")
                    .await
                    .unwrap();
                expect(preview.clone()).to_be_disabled().await.unwrap();
                doses.press("Space", None).await.unwrap();
                expect(saved).to_have_text("Draft saved").await.unwrap();
                expect(preview).to_be_enabled().await.unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn gp_appointment_publishes_an_immutable_review() {
    harness::journey(Viewport { width: 390, height: 844 }, |journey| {
        Box::pin(async move {
            let medicine_id = 80224;
            crate::dashboard_timeline::seed_medication(journey, medicine_id, "Synthetic reviewed tablets").await;
            crate::dashboard_timeline::seed_schedule(journey, medicine_id, 73001, &["08:00".into()]).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            page.goto(&format!("{}/households/persistence-fixture/reports", journey.origin), None)
                .await.unwrap();
            page.get_by_role(AriaRole::Link, harness::named("Prepare for a GP appointment"))
                .click(None).await.unwrap();
            page.get_by_label("Person for GP appointment", true)
                .select_option("73001", None).await.unwrap();
            page.get_by_role(AriaRole::Button, harness::named("Continue"))
                .click(None).await.unwrap();
            let approved = "My GP should read this fictional reason.";
            page.get_by_label("Why I’m here", true).fill(approved, None).await.unwrap();
            page.get_by_label("Include current medicines", true).press("Space", None).await.unwrap();
            expect(page.get_by_role(AriaRole::Status, None))
                .to_have_text("Draft saved").await.unwrap();
            let editor = page.evaluate::<String>("() => location.href", None::<()>).await.unwrap();
            page.get_by_role(AriaRole::Button, harness::named("Preview A4 brief"))
                .click(None).await.unwrap();
            expect(page.get_by_text(approved, true)).to_be_visible().await.unwrap();
            expect(page.get_by_text("Synthetic reviewed tablets", true)).to_be_visible().await.unwrap();
            let shared_stylesheet = r#"link[rel="stylesheet"][href$="/css/compiled.css"]"#;
            let preview_stylesheet = page.locator(shared_stylesheet)
                .get_attribute("href").await.unwrap().unwrap();
            assert!(preview_stylesheet.starts_with("/assets/"));
            let head = page.evaluate::<u16>("async () => (await fetch(location.href, {method: 'HEAD', cache: 'no-store'})).status", None::<()>).await.unwrap();
            assert_eq!(head, 200);
            page.get_by_role(AriaRole::Button, harness::named("Publish brief"))
                .click(None).await.unwrap();
            expect(page.get_by_role(AriaRole::Heading, harness::named("GP appointment brief")))
                .to_be_visible().await.unwrap();
            expect(page.get_by_role(AriaRole::Link, harness::named("Inventory")))
                .to_have_count(0).await.unwrap();
            expect(page.get_by_text("Patient review confirmed", true))
                .to_have_count(0).await.unwrap();
            expect(page.locator(shared_stylesheet))
                .to_have_attribute("href", &preview_stylesheet).await.unwrap();
            let (status, cache_control, denied) = page.evaluate::<(u16, String, u16)>(r#"async () => {
                const head = await fetch(location.href, { method: 'HEAD' });
                const wrongViewer = await fetch(location.href, {
                    method: 'HEAD',
                    headers: { 'X-Medtracker-Draft-Viewer': '0' }
                });
                return [head.status, head.headers.get('cache-control'), wrongViewer.status];
            }"#, None::<()>).await.unwrap();
            assert_eq!((status, cache_control.as_str(), denied), (200, "no-store", 403));
            let published = page.evaluate::<String>("() => location.href", None::<()>).await.unwrap();

            med_tracker::models::_entities::medications::ActiveModel {
                id: Set(medicine_id),
                friendly_name: Set(Some("Corrected synthetic tablets".into())),
                ..Default::default()
            }.update(&journey.admin).await.unwrap();
            page.goto(&editor, None).await.unwrap();
            let change = "This later fictional edit must stay in the draft.";
            page.get_by_label("Why I’m here", true).fill(change, None).await.unwrap();
            expect(page.get_by_role(AriaRole::Status, None))
                .to_have_text("Draft saved").await.unwrap();
            page.goto(&published, None).await.unwrap();
            expect(page.get_by_text(approved, true)).to_be_visible().await.unwrap();
            expect(page.get_by_text(change, true)).to_have_count(0).await.unwrap();
            expect(page.get_by_text("Synthetic reviewed tablets", true)).to_be_visible().await.unwrap();
            expect(page.get_by_text("Corrected synthetic tablets", true)).to_have_count(0).await.unwrap();
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn gp_appointment_preview_uses_the_latest_saved_words() {
    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| {
        Box::pin(async move {
            let medicine_id = 80223;
            crate::dashboard_timeline::seed_medication(journey, medicine_id, "Synthetic preview tablets").await;
            crate::dashboard_timeline::seed_schedule(journey, medicine_id, 73001, &["08:00".into()]).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            page.goto(&format!("{}/households/persistence-fixture/reports", journey.origin), None)
                .await.unwrap();
            page.get_by_role(AriaRole::Link, harness::named("Prepare for a GP appointment"))
                .click(None).await.unwrap();
            page.get_by_label("Person for GP appointment", true)
                .select_option("73001", None).await.unwrap();
            page.get_by_role(AriaRole::Button, harness::named("Continue"))
                .click(None).await.unwrap();
            let preview = async |reason: &str| {
                page.get_by_label("Why I’m here", true).fill(reason, None).await.unwrap();
                expect(page.get_by_role(AriaRole::Status, None))
                    .to_have_text("Draft saved").await.unwrap();
                page.get_by_role(AriaRole::Button, harness::named("Preview A4 brief"))
                    .click(None).await.unwrap();
                expect(page.get_by_role(AriaRole::Heading, harness::named("GP appointment preview")))
                    .to_be_visible().await.unwrap();
                expect(page.get_by_text(reason, true)).to_be_visible().await.unwrap();
                expect(page.get_by_role(AriaRole::Heading, harness::named("What we agreed today")))
                    .to_be_visible().await.unwrap();
                expect(page.get_by_role(AriaRole::Heading, harness::named("Current medicines")))
                    .to_have_count(0).await.unwrap();
            };
            let original = "I would like help with my fictional pain.";
            preview(original).await;
            let original_preview = page.evaluate::<String>("() => location.href", None::<()>)
                .await.unwrap();
            page.get_by_role(AriaRole::Link, harness::named("Back to editing"))
                .click(None).await.unwrap();
            preview("I would like help with fictionally disrupted sleep.").await;
            expect(page.get_by_text(original, true)).to_have_count(0).await.unwrap();
            let stale = page.evaluate::<Value>(
                r#"async (url) => {
                    const response = await fetch(url, { cache: 'no-store' });
                    return { status: response.status, disclosed: (await response.text()).includes('fictional pain') };
                }"#,
                Some(original_preview),
            ).await.unwrap();
            assert_eq!(stale, json!({"status": 409, "disclosed": false}));

            page.get_by_role(AriaRole::Link, harness::named("Back to editing"))
                .click(None).await.unwrap();
            let medicines = page.get_by_label("Include current medicines", true);
            expect(medicines.clone()).to_be_enabled().await.unwrap();
            expect(medicines.clone()).not().to_be_checked().await.unwrap();
            medicines.press("Space", None).await.unwrap();
            expect(medicines).to_be_checked().await.unwrap();
            expect(page.get_by_role(AriaRole::Status, None))
                .to_have_text("Draft saved").await.unwrap();
            page.get_by_role(AriaRole::Button, harness::named("Preview A4 brief"))
                .click(None).await.unwrap();
            expect(page.get_by_role(AriaRole::Heading, harness::named("Current medicines")))
                .to_be_visible().await.unwrap();
            expect(page.get_by_text("Synthetic preview tablets", true)).to_be_visible().await.unwrap();
            expect(page.get_by_role(AriaRole::Heading, harness::named("Recorded doses")))
                .to_have_count(0).await.unwrap();
            harness::capture(page, "gp-appointment-preview-desktop").await;
            page.set_viewport_size(Viewport { width: 390, height: 844 }).await.unwrap();
            harness::capture(page, "gp-appointment-preview-mobile").await;
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn gp_appointment_resumes_an_incomplete_private_draft() {
    harness::journey(Viewport { width: 390, height: 844 }, |journey| {
        Box::pin(async move {
            crate::fixtures::browser::seed_dependent_sharing(&journey.admin).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            let reports = format!("{}/households/persistence-fixture/reports", journey.origin);
            let prepare = || {
                page.get_by_role(
                    AriaRole::Link,
                    harness::named("Prepare for a GP appointment"),
                )
            };
            let select = async |id: &str| {
                prepare().click(None).await.unwrap();
                page.get_by_label("Person for GP appointment", true)
                    .select_option(id, None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, harness::named("Continue"))
                    .click(None)
                    .await
                    .unwrap();
            };
            page.goto(&reports, None).await.unwrap();
            select("73001").await;
            expect(page.get_by_role(AriaRole::Heading, harness::named("Synthetic adult")))
                .to_be_visible()
                .await
                .unwrap();

            let question = "Could we talk through my fictional symptoms?";
            let questions = || page.get_by_label("Questions", true);
            let medicines = || page.get_by_label("Include current medicines", true);
            let first = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
            page.route("**/reports/gp-appointment/save", move |route| {
                let first = first.clone();
                async move {
                    if first.swap(false, std::sync::atomic::Ordering::Relaxed) {
                        route.fulfill(FulfillOptions::builder().status(503).build()).await
                    } else {
                        route.continue_(None).await
                    }
                }
            }).await.unwrap();
            questions().fill(question, None).await.unwrap();
            medicines().press("Space", None).await.unwrap();
            let retry = page.get_by_role(AriaRole::Button, harness::named("Retry saving"));
            expect(retry.clone()).to_be_visible().await.unwrap();
            expect(questions()).to_have_value(question).await.unwrap();
            expect(medicines()).to_be_checked().await.unwrap();
            retry.press("Enter", None).await.unwrap();
            expect(page.get_by_role(AriaRole::Status, None))
                .to_have_text("Draft saved")
                .await
                .unwrap();
            expect(page.get_by_role(AriaRole::Link, harness::named("Start another appointment")))
                .to_be_visible().await.unwrap();
            let wrong_person = page.evaluate::<Value>(
                r#"async (phrase) => {
                    const url = new URL(location.href);
                    url.searchParams.set('person_id', '73003');
                    const response = await fetch(url, { cache: 'no-store' });
                    return { status: response.status, disclosed: (await response.text()).includes(phrase) };
                }"#,
                Some(question),
            ).await.unwrap();
            assert_eq!(wrong_person, json!({"status": 404, "disclosed": false}));
            for theme in ["light", "dark"] {
                harness::device_appearance(page, theme).await;
                harness::capture(page, &format!("gp-appointment-draft-mobile-{theme}")).await;
            }

            page.goto(&reports, None).await.unwrap();
            page.set_viewport_size(Viewport { width: 1440, height: 1000 }).await.unwrap();
            select("73003").await;
            expect(questions()).to_have_value("").await.unwrap();
            expect(medicines()).not().to_be_checked().await.unwrap();
            page.get_by_label("Appointment date (optional)", true)
                .fill("2028-05-14", None).await.unwrap();
            expect(page.get_by_role(AriaRole::Status, None)).to_have_text("Draft saved").await.unwrap();

            page.goto(&reports, None).await.unwrap();
            select("73001").await;
            expect(questions()).to_have_value(question).await.unwrap();
            expect(medicines()).to_be_checked().await.unwrap();
            for theme in ["light", "dark"] {
                harness::device_appearance(page, theme).await;
                harness::capture(page, &format!("gp-appointment-draft-desktop-{theme}")).await;
            }
            page.get_by_role(AriaRole::Link, harness::named("Start another appointment")).click(None).await.unwrap();
            questions().fill("Second fictional appointment", None).await.unwrap();
            expect(page.get_by_role(AriaRole::Status, None)).to_have_text("Draft saved").await.unwrap();
            page.goto(&reports, None).await.unwrap();
            select("73001").await;
            expect(questions()).to_have_value("Second fictional appointment").await.unwrap();
            page.get_by_text("Other appointments", true).press("Enter", None).await.unwrap();
            expect(page.locator("[data-gp-appointments] a")).to_have_count(1).await.unwrap();
            expect(page.get_by_role(AriaRole::Link, Some(GetByRoleOptions::default().name("Undated appointment").exact(false))))
                .to_be_visible().await.unwrap();
            harness::capture(page, "gp-appointment-older-drafts-desktop").await;
            page.locator("[data-gp-appointments] a").press("Enter", None).await.unwrap();
            expect(questions()).to_have_value(question).await.unwrap();
            expect(medicines()).to_be_checked().await.unwrap();
            page.goto(&reports, None).await.unwrap();
            select("73003").await;
            expect(page.locator("[data-gp-appointments] a")).to_have_count(0).await.unwrap();
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn report_export_controls_have_separate_readable_rows() {
    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| {
        Box::pin(async move {
            crate::fixtures::browser::seed_dependent_sharing(&journey.admin).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            page.goto(&format!("{}/households/persistence-fixture/reports", journey.origin), None).await.unwrap();
            expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
            let form = page.locator("form[action$='/reports/health-history']");
            let standard = form.get_by_role(AriaRole::Button, harness::named("Download PDF"));
            let weekly = form.get_by_role(AriaRole::Button, harness::named("Download PDF with weekly weight averages"));
            expect(weekly.clone()).to_be_visible().await.unwrap();
            for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844), ("narrow", 320, 844)] {
                page.set_viewport_size(Viewport { width, height }).await.unwrap();
                let layout: Value = page.evaluate(r#"() => {
                    const form = document.querySelector('form[action$="/reports/health-history"]');
                    const label = form.querySelector('label:has(input[type="checkbox"])');
                    const option = label.getBoundingClientRect();
                    const button = form.querySelector('button').getBoundingClientRect();
                    const checkbox = label.querySelector('input').getBoundingClientRect();
                    const text = label.querySelector('span').getBoundingClientRect();
                    return {
                        separateRow: button.top >= option.bottom + 12,
                        readableOption: text.left >= checkbox.right + 8 && text.right <= form.getBoundingClientRect().right + 1,
                        contained: document.documentElement.scrollWidth <= innerWidth
                    };
                }"#, None::<&()>).await.unwrap();
                assert_eq!(layout, json!({"separateRow":true,"readableOption":true,"contained":true}), "{size}");
                page.evaluate::<bool>("() => { document.getElementById('gp-title').scrollIntoView({block:'start'}); return true; }", None::<()>).await.unwrap();
                harness::device_appearance(page, "light").await;
                harness::capture(page, &format!("report-export-{size}")).await;
                if size != "narrow" {
                    harness::device_appearance(page, "dark").await;
                    harness::capture(page, &format!("report-export-{size}-dark")).await;
                }
            }

            let (submitted, mut submissions) = tokio::sync::mpsc::unbounded_channel();
            page.route("**/reports/health-history", move |route| {
                let submitted = submitted.clone();
                async move {
                    let request = route.request();
                    assert_eq!(request.method(), "POST");
                    submitted.send(request.post_data().unwrap()).unwrap();
                    route.fulfill(FulfillOptions::builder().status(204).build()).await
                }
            }).await.unwrap();
            form.locator("select[name=person_id]").select_option("73001", None).await.unwrap();
            weekly.press("Enter", None).await.unwrap();
            let included = tokio::time::timeout(std::time::Duration::from_secs(10), submissions.recv()).await.unwrap().unwrap();
            let included: std::collections::BTreeMap<String, String> = serde_urlencoded::from_str(&included).unwrap();
            assert_eq!(included["weekly_weight"], "1");
            assert_eq!(included["person_id"], "73001");
            form.locator("select[name=person_id]").select_option("73003", None).await.unwrap();
            form.locator("[name=start_date]").fill("2025-12-30", None).await.unwrap();
            standard.press("Enter", None).await.unwrap();
            let ordinary = tokio::time::timeout(std::time::Duration::from_secs(10), submissions.recv()).await.unwrap().unwrap();
            let ordinary: std::collections::BTreeMap<String, String> = serde_urlencoded::from_str(&ordinary).unwrap();
            assert_eq!(ordinary["person_id"], "73003");
            assert_eq!(ordinary["start_date"], "2025-12-30");
            assert!(!ordinary.contains_key("weekly_weight"));
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn report_clarity_distinguishes_empty_days_from_completed_days() {
    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| {
        Box::pin(async move {
            let day = chrono::NaiveDate::from_ymd_opt(2026, 7, 2).unwrap();
            let now = day.and_hms_opt(7, 0, 0).unwrap();
            let schedule = schedules::ActiveModel {
                household_id: Set(72001), person_id: Set(73001), medication_id: Set(80001),
                active: Set(true), dose_amount: Set(Some(sea_orm::prelude::Decimal::new(2, 0))),
                dose_unit: Set(Some("tablet".into())), dose_cycle: Set(Some(0)),
                max_daily_doses: Set(Some(1)), schedule_type: Set(0),
                schedule_config: Set(json!({"times":["08:00"]})),
                start_date: Set(Some(day)), end_date: Set(Some(day)),
                portable_id: Set(uuid::Uuid::new_v4().to_string()),
                created_at: Set(now), updated_at: Set(now), ..Default::default()
            }.insert(&journey.admin).await.unwrap();
            medication_takes::ActiveModel {
                household_id: Set(72001), schedule_id: Set(Some(schedule.id)),
                dose_amount: Set(Some(sea_orm::prelude::Decimal::new(2, 0))),
                dose_unit: Set(Some("tablet".into())), taken_at: Set(Some(now)),
                taken_from_medication_id: Set(Some(80001)),
                portable_id: Set(uuid::Uuid::new_v4().to_string()),
                created_at: Set(now), updated_at: Set(now), ..Default::default()
            }.insert(&journey.admin).await.unwrap();
            harness::sign_in(journey).await;
            let page = &journey.page;
            page.goto(&format!("{}/households/persistence-fixture/reports?person_id=73001&start_date=2026-07-01&end_date=2026-07-02", journey.origin), None).await.unwrap();
            expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
            let rows: Value = page.evaluate("() => [...document.querySelectorAll('section[aria-labelledby=\"daily-title\"] tbody tr')].map(row => [...row.children].map(cell => cell.textContent.trim()))", None::<&()>).await.unwrap();
            assert_eq!(rows, json!([["2026-07-01","0","0","0","0"],["2026-07-02","1","1","0","0"]]));
            let summary = page.locator("section[aria-label='Report summary']");
            expect(summary.clone()).to_contain_text("100%").await.unwrap();
            expect(summary).to_contain_text("1/1").await.unwrap();
            let display: Value = page.evaluate(r#"() => {
                const summary = document.querySelector('section[aria-label="Report summary"]').textContent;
                const chart = document.querySelector('[aria-labelledby="timeline-title"] [role="img"]');
                const description = document.getElementById(chart.getAttribute('aria-describedby'));
                const marker = chart.querySelector('[data-testid="report-no-doses-marker"]');
                return {
                    periodLabels: summary.includes('Period compliance') && summary.includes('Doses logged in period'),
                    emptyMarkers: chart.querySelectorAll('[data-testid="report-no-doses-marker"]').length,
                    completedBars: chart.querySelectorAll('[data-testid="report-compliance-bar"]').length,
                    emptyMeaning: Boolean(marker?.title.includes('2026-07-01: No doses expected')),
                    described: Boolean(description && !chart.contains(description) && description.textContent.includes('2026-07-01: No doses expected') && description.textContent.includes('2026-07-02: 100%'))
                };
            }"#, None::<&()>).await.unwrap();
            assert_eq!(display, json!({"periodLabels":true,"emptyMarkers":1,"completedBars":1,"emptyMeaning":true,"described":true}));
            for appearance in ["light", "dark"] {
                page.set_viewport_size(Viewport { width: 1440, height: 1000 }).await.unwrap();
                harness::device_appearance(page, appearance).await;
                for (size, width, height) in [("desktop",1440,1000),("mobile",390,844)] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    if appearance == "light" {
                        page.evaluate::<bool>("() => { document.querySelector('section[aria-label=\"Report summary\"]').scrollIntoView({block:'center'}); return true; }", None::<()>).await.unwrap();
                        harness::capture(page, &format!("report-period-summary-{size}")).await;
                    }
                    page.evaluate::<bool>("() => { document.getElementById('timeline-title').scrollIntoView({block:'center'}); return true; }", None::<()>).await.unwrap();
                    harness::capture(page, &format!("report-empty-day-{appearance}-{size}")).await;
                    assert!(!page.evaluate::<bool>("() => document.documentElement.scrollWidth > innerWidth", None::<()>).await.unwrap());
                }
            }
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn reports_as_needed_only_shows_the_logged_count_without_compliance() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                let taken_at = chrono::NaiveDate::from_ymd_opt(2026, 7, 2)
                    .unwrap()
                    .and_hms_opt(12, 0, 0)
                    .unwrap();
                medication_takes::ActiveModel {
                    household_id: Set(72001),
                    person_medication_id: Set(Some(81001)),
                    dose_amount: Set(Some(sea_orm::prelude::Decimal::new(2, 0))),
                    dose_unit: Set(Some("tablet".into())),
                    taken_at: Set(Some(taken_at)),
                    taken_from_medication_id: Set(Some(80001)),
                    portable_id: Set(uuid::Uuid::new_v4().to_string()),
                    created_at: Set(taken_at),
                    updated_at: Set(taken_at),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                harness::sign_in(journey).await;
                let page = &journey.page;
                let url = format!(
                    "{}/households/persistence-fixture/reports?person_id=73001&start_date=2026-07-02&end_date=2026-07-02",
                    journey.origin
                );
                page.goto(&url, None).await.unwrap();
                let summary = page.locator("section[aria-label='Report summary']");
                expect(summary.get_by_text("No doses expected", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(summary.get_by_text("1", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(summary).not().to_contain_text("%").await.unwrap();
                expect(page.locator("#timeline-description"))
                    .to_contain_text("2026-07-02: No doses expected")
                    .await
                    .unwrap();
                expect(page.locator("[data-testid='report-compliance-bar']"))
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
async fn reports_everyone_is_named_on_load_and_after_switching_back_in_place() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let base = format!("{}/households/persistence-fixture/reports", journey.origin);
                page.goto(&base, None).await.unwrap();
                let selector = page.locator("[data-dashboard-selector]");
                let trigger = selector.locator("summary");
                expect(trigger.get_by_text("Everyone", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                let gp = page.locator("[data-reports-gp] select[name='person_id']");
                gp.select_option("73001", None).await.unwrap();
                for (id, name) in [("73002", "Synthetic minor"), ("all", "Everyone")] {
                    trigger.press("ArrowDown", None).await.unwrap();
                    selector
                        .locator(format!("a[data-person-id='{id}']"))
                        .press("Enter", None)
                        .await
                        .unwrap();
                    expect(trigger.get_by_text(name, true))
                        .to_be_visible()
                        .await
                        .unwrap();
                    expect(trigger.clone()).to_be_focused().await.unwrap();
                    expect(gp.clone()).to_have_value("73001").await.unwrap();
                }
                expect(page.locator("[data-reports-dates] [name='person_id']"))
                    .to_have_value("")
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn reports_person_switch_keeps_applied_dates_and_explicit_gp_person() {
    use crate::dashboard_timeline::{seed_medication, seed_schedule};
    use playwright_rs::expect_page;

    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| {
        Box::pin(async move {
            for (id, avatar_key) in [(73001, 2), (73002, 7)] {
                people::ActiveModel {
                    id: Set(id),
                    avatar_key: Set(avatar_key),
                    ..Default::default()
                }.update(&journey.admin).await.unwrap();
            }
            seed_medication(journey, 80051, "Synthetic report medicine").await;
            seed_schedule(journey, 80051, 73001, &["08:00".into()]).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            let base = format!("{}/households/persistence-fixture/reports", journey.origin);
            let adult = format!("{base}?person_id=73001&start_date=2026-07-01&end_date=2026-07-02");
            let minor = format!("{base}?person_id=73002&start_date=2026-07-01&end_date=2026-07-02");
            page.goto(&adult, None).await.unwrap();
            let gp = page.locator("form[action$='/reports/health-history'] [name='person_id']");
            assert_eq!(gp.evaluate::<String>("select => select.value", None::<()>).await.unwrap(), "");
            assert!(gp.evaluate::<bool>("select => select.validity.valueMissing", None::<()>).await.unwrap());
            let summary = page.locator("section[aria-label='Report summary']");
            expect(summary.clone()).to_contain_text("0/2").await.unwrap();
            let selector = page.locator("[data-dashboard-selector]");
            let trigger = selector.locator("summary");
            let minor_link = selector.locator("a[data-person-id='73002']");
            expect(trigger.clone()).to_contain_text("Synthetic adult").await.unwrap();
            expect(trigger.locator("[data-avatar-key='flower']")).to_be_visible().await.unwrap();
            assert_eq!(minor_link.evaluate::<String>("link => link.href", None::<()>).await.unwrap(), minor);
            page.evaluate::<()>(r#"() => {
                window.reportDocument = document;
                window.reportTrigger = document.querySelector('[data-dashboard-selector] summary');
                const gp = document.querySelector("form[action$='/reports/health-history'] [name='person_id']");
                gp.value = '73001';
                document.querySelector("form[action$='/reports'] [name='start_date']").value = '2026-06-30';
            }"#, None::<()>).await.unwrap();

            trigger.press("ArrowDown", None).await.unwrap();
            expect(selector.locator("a[aria-current='true']")).to_be_focused().await.unwrap();
            let next_person = selector.locator("a[aria-current='true']").evaluate::<String>(
                "link => link.parentElement.nextElementSibling.querySelector('a').dataset.personId",
                None::<()>
            ).await.unwrap();
            page.keyboard().press("ArrowDown", None).await.unwrap();
            expect(selector.locator(format!("a[data-person-id='{next_person}']"))).to_be_focused().await.unwrap();
            page.keyboard().press("Escape", None).await.unwrap();
            expect(trigger.clone()).to_be_focused().await.unwrap();
            trigger.press("ArrowDown", None).await.unwrap();
            minor_link.press("Enter", None).await.unwrap();
            expect_page(page).to_have_url(&minor).await.unwrap();
            expect(trigger.clone()).to_contain_text("Synthetic minor").await.unwrap();
            expect(trigger.locator("[data-avatar-key='rocket']")).to_be_visible().await.unwrap();
            expect(trigger.clone()).to_be_focused().await.unwrap();
            expect(summary.get_by_text("No doses expected", true)).to_be_visible().await.unwrap();
            expect(summary.get_by_text("0", true)).to_be_visible().await.unwrap();
            expect(summary.clone()).not().to_contain_text("%").await.unwrap();
            let form_state: Value = page.evaluate(r#"() => {
                const dates = document.querySelector("form[action$='/reports']");
                const exportForm = document.querySelector("form[action$='/reports/health-history']");
                return {
                    sameDocument: window.reportDocument === document,
                    sameTrigger: window.reportTrigger === document.activeElement,
                    chartPerson: dates.elements.person_id.value,
                    draftStart: dates.elements.start_date.value,
                    end: dates.elements.end_date.value,
                    gpPerson: new FormData(exportForm).get('person_id')
                };
            }"#, None::<()>).await.unwrap();
            assert_eq!(form_state, json!({
                "sameDocument": true, "sameTrigger": true, "chartPerson": "73002",
                "draftStart": "2026-06-30", "end": "2026-07-02", "gpPerson": "73001"
            }));

            page.evaluate::<()>("() => history.back()", None::<()>).await.unwrap();
            expect_page(page).to_have_url(&adult).await.unwrap();
            expect(trigger.clone()).to_contain_text("Synthetic adult").await.unwrap();
            expect(summary).to_contain_text("0/2").await.unwrap();
            page.evaluate::<()>("() => history.forward()", None::<()>).await.unwrap();
            expect_page(page).to_have_url(&minor).await.unwrap();
            expect(trigger.clone()).to_contain_text("Synthetic minor").await.unwrap();

            for appearance in ["light", "dark"] {
                harness::device_appearance(page, appearance).await;
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    trigger.press("ArrowDown", None).await.unwrap();
                    assert!(!page.evaluate::<bool>("() => document.documentElement.scrollWidth > innerWidth", None::<()>).await.unwrap());
                    harness::capture(page, &format!("reports-person-selector-{size}-{appearance}")).await;
                    page.keyboard().press("Escape", None).await.unwrap();
                }
            }
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn reports_person_switch_retires_overlaps_and_refreshes_revised_access() {
    use med_tracker::models::_entities::household_memberships;
    use playwright_rs::expect_page;
    use sea_orm::{ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter};

    harness::journey(Viewport { width: 390, height: 844 }, |journey| {
        Box::pin(async move {
            crate::fixtures::browser::seed_dependent_sharing(&journey.admin).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            let base = format!("{}/households/persistence-fixture/reports", journey.origin);
            let adult = format!("{base}?person_id=73001&start_date=2026-07-01&end_date=2026-07-02");
            let minor = format!("{base}?person_id=73002&start_date=2026-07-01&end_date=2026-07-02");
            let stale = format!("{base}?person_id=987654321&start_date=2026-07-01&end_date=2026-07-02");
            let selector = page.locator("[data-dashboard-selector]");
            let trigger = selector.locator("summary");
            let choose = |person: &str| selector.locator(format!("a[data-person-id='{person}']"));
            let gp = page.locator("form[action$='/reports/health-history'] select");
            let summary = page.locator("section[aria-label='Report summary']");

            page.goto(&stale, None).await.unwrap();
            expect(summary.clone()).to_have_count(0).await.unwrap();
            page.goto(&stale.replace("2026-07-01", "invalid"), None).await.unwrap();
            expect(summary.clone()).to_have_count(0).await.unwrap();
            page.goto(&adult, None).await.unwrap();
            page.evaluate::<()>(r#"() => {
                window.initialReport = document;
                window.heldReports = [];
                const original = window.fetch;
                window.fetch = (input, options) => {
                    if (!(new URL(input, location.href)).pathname.endsWith('/reports')) return original(input, options);
                    const index = window.heldReports.length;
                    return new Promise(resolve => window.heldReports.push(async () => {
                        const response = await original(input, {...options, signal: undefined});
                        const html = await response.text();
                        response.text = () => Promise.resolve(html);
                        resolve(response);
                        await Promise.resolve();
                        await Promise.resolve();
                        document.body.dataset.releasedReport = String(index);
                    }));
                };
                document.querySelector("form[action$='/reports/health-history'] select").value = '73001';
            }"#, None::<()>).await.unwrap();

            trigger.press("ArrowDown", None).await.unwrap();
            choose("73002").press("Enter", None).await.unwrap();
            expect(page.locator("form[action$='/reports'] button[type='submit']")).to_be_disabled().await.unwrap();
            for name in ["Download PDF", "Download PDF with weekly weight averages"] {
                expect(page.get_by_role(AriaRole::Button, harness::named(name))).to_be_disabled().await.unwrap();
            }
            trigger.press("ArrowDown", None).await.unwrap();
            choose("73001").press("Enter", None).await.unwrap();
            page.evaluate::<()>("async () => window.heldReports[0]()", None::<()>).await.unwrap();
            expect(page.locator("body[data-released-report='0']")).to_have_count(1).await.unwrap();
            expect_page(page).to_have_url(&adult).await.unwrap();
            expect(trigger.clone()).to_contain_text("Synthetic adult").await.unwrap();

            trigger.press("ArrowDown", None).await.unwrap();
            choose("73002").press("Enter", None).await.unwrap();
            gp.select_option("73003", None).await.unwrap();
            page.evaluate::<()>("async () => window.heldReports[1]()", None::<()>).await.unwrap();
            expect(gp.clone()).to_have_value("73003").await.unwrap();
            expect_page(page).to_have_url(&minor).await.unwrap();
            expect(trigger.clone()).to_contain_text("Synthetic minor").await.unwrap();

            trigger.press("ArrowDown", None).await.unwrap();
            choose("all").press("Enter", None).await.unwrap();
            page.evaluate::<()>("() => history.back()", None::<()>).await.unwrap();
            expect_page(page).to_have_url(&adult).await.unwrap();
            expect(summary.clone()).to_be_hidden().await.unwrap();
            expect(gp.clone()).to_be_hidden().await.unwrap();
            page.evaluate::<()>("async () => window.heldReports[3]()", None::<()>).await.unwrap();
            expect(trigger.clone()).to_contain_text("Synthetic adult").await.unwrap();
            page.evaluate::<()>("async () => window.heldReports[2]()", None::<()>).await.unwrap();
            expect_page(page).to_have_url(&adult).await.unwrap();
            expect(trigger.clone()).to_contain_text("Synthetic adult").await.unwrap();
            assert!(page.evaluate::<bool>("() => document === window.initialReport", None::<()>).await.unwrap());

            let membership = household_memberships::Entity::find()
                .filter(household_memberships::Column::HouseholdId.eq(72001))
                .filter(household_memberships::Column::PersonId.eq(73001))
                .one(&journey.admin).await.unwrap().unwrap();
            let mut updated = membership.clone().into_active_model();
            updated.permissions_version = Set(membership.permissions_version + 1);
            updated.update(&journey.admin).await.unwrap();
            trigger.press("ArrowDown", None).await.unwrap();
            choose("73002").press("Enter", None).await.unwrap();
            page.evaluate::<()>("async () => window.heldReports[4]()", None::<()>).await.unwrap();
            expect_page(page).to_have_url(&minor).await.unwrap();
            expect(trigger.clone()).to_contain_text("Synthetic minor").await.unwrap();
            assert!(!page.evaluate::<bool>("() => document === window.initialReport", None::<()>).await.unwrap());
            assert_eq!(gp.evaluate::<String>("select => select.value", None::<()>).await.unwrap(), "");
            gp.select_option("73003", None).await.unwrap();
            let mut dependent = household_memberships::Entity::find()
                .filter(household_memberships::Column::HouseholdId.eq(72001))
                .filter(household_memberships::Column::PersonId.eq(73003))
                .one(&journey.admin).await.unwrap().unwrap().into_active_model();
            dependent.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
            dependent.status = Set("revoked".into());
            dependent.update(&journey.admin).await.unwrap();
            trigger.press("ArrowDown", None).await.unwrap();
            choose("73001").press("Enter", None).await.unwrap();
            expect_page(page).to_have_url(&adult).await.unwrap();
            expect(trigger).to_contain_text("Synthetic adult").await.unwrap();
            expect(choose("73003")).to_have_count(0).await.unwrap();
            expect(gp.locator("option[value='73003']")).to_have_count(0).await.unwrap();
            assert_eq!(gp.evaluate::<String>("select => select.value", None::<()>).await.unwrap(), "");
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn reports_person_switch_keeps_native_links_and_applies_dates_to_current_person() {
    use playwright_rs::{expect_page, protocol::BrowserContextOptions};

    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let context = journey.page.context().unwrap();
                let native_context = context
                    .browser()
                    .unwrap()
                    .new_context_with_options(
                        BrowserContextOptions::builder()
                            .storage_state(context.storage_state(None).await.unwrap())
                            .javascript_enabled(false)
                            .build(),
                    )
                    .await
                    .unwrap();
                let page = native_context.new_page().await.unwrap();
                let base = format!("{}/households/persistence-fixture/reports", journey.origin);
                page.goto(
                    &format!("{base}?person_id=73001&start_date=2026-07-01&end_date=2026-07-02"),
                    None,
                )
                .await
                .unwrap();
                let selector = page.locator("[data-dashboard-selector]");
                selector
                    .locator("summary")
                    .press("Enter", None)
                    .await
                    .unwrap();
                selector
                    .locator("a[data-person-id='73002']")
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect_page(&page)
                    .to_have_url(&format!(
                        "{base}?person_id=73002&start_date=2026-07-01&end_date=2026-07-02"
                    ))
                    .await
                    .unwrap();
                let chart = page.locator("form[action$='/reports']");
                chart
                    .locator("[name='start_date']")
                    .fill("2026-06-30", None)
                    .await
                    .unwrap();
                chart
                    .locator("button[type='submit']")
                    .click(None)
                    .await
                    .unwrap();
                expect_page(&page)
                    .to_have_url(&format!(
                        "{base}?person_id=73002&start_date=2026-06-30&end_date=2026-07-02"
                    ))
                    .await
                    .unwrap();
                expect(selector.locator("summary"))
                    .to_contain_text("Synthetic minor")
                    .await
                    .unwrap();
                let gp = page.locator("form[action$='/reports/health-history'] select");
                expect(gp).to_have_value("").await.unwrap();

                let future = chrono::Utc::now().date_naive() + chrono::Duration::days(21);
                page.goto(&format!("{base}?person_id=73001&start_date={future}"), None)
                    .await
                    .unwrap();
                let error = page.locator("[role='alert']");
                expect(error.clone())
                    .to_contain_text("End date must be on or after start date.")
                    .await
                    .unwrap();
                let effective_end = chart
                    .locator("[name='end_date']")
                    .get_attribute("value")
                    .await
                    .unwrap()
                    .unwrap();
                selector
                    .locator("summary")
                    .press("Enter", None)
                    .await
                    .unwrap();
                selector
                    .locator("a[data-person-id='73002']")
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect_page(&page)
                    .to_have_url(&format!(
                        "{base}?person_id=73002&start_date={future}&end_date={effective_end}"
                    ))
                    .await
                    .unwrap();
                expect(error)
                    .to_contain_text("End date must be on or after start date.")
                    .await
                    .unwrap();
                expect(selector.locator("summary"))
                    .to_contain_text("Synthetic minor")
                    .await
                    .unwrap();
                native_context.close().await.unwrap();
            })
        },
    )
    .await;
}
