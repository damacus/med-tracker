use crate::accessibility_level_a::{assert_no_violations, audit};
use crate::db::OwnedDatabase;
use crate::harness::{self, named};
use crate::{fixtures, template};
use axum::{Json, Router, routing::post};
use chrono::NaiveDate;
use med_tracker::models::_entities::{
    accounts, health_event_dose_links, health_event_entries, health_events, household_memberships,
    households, identity_onboarding, medication_takes, medications, people, person_medications,
    versions,
};
use playwright_rs::{
    Playwright, expect,
    protocol::{
        Animations, AriaRole, FulfillOptions, GetByRoleOptions, Page, ScreenshotOptions, Viewport,
    },
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait,
    IntoActiveModel, QueryFilter, QueryOrder, entity::prelude::Decimal,
};
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

async fn capture(page: &Page, name: &str) {
    if name.starts_with("weight-widget-") || name.starts_with("weight-trend-readings-") {
        page.wait_for_function(
            r"async () => {
                await document.fonts.ready;
                await Promise.allSettled(document.getAnimations()
                    .filter(animation => animation instanceof CSSTransition)
                    .map(animation => animation.finished));
                const plot = document.querySelector('[data-weight-plot]');
                for (let frame = 0; frame < 2; frame++) {
                    await new Promise(requestAnimationFrame);
                    if (!plot?.clientWidth || plot.querySelector('svg')?.clientWidth !== plot.clientWidth) return false;
                }
                return document.documentElement.scrollWidth <= innerWidth;
            }",
            None,
        )
        .await
        .unwrap();
    }
    expect(page.locator("body[data-navigation-ready]"))
        .to_be_visible()
        .await
        .unwrap();
    let directory = Path::new("docs/screenshots/typed-care-operations");
    std::fs::create_dir_all(directory).unwrap();
    page.screenshot_to_file(
        &directory.join(format!("{name}.png")),
        ScreenshotOptions::builder()
            .animations(Animations::Disabled)
            .full_page(true)
            .build(),
    )
    .await
    .unwrap();
}

async fn capture_both(page: &Page, name: &str) {
    capture_sizes(page, name, 844).await;
}

async fn capture_sizes(page: &Page, name: &str, mobile_height: u32) {
    for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, mobile_height)] {
        page.set_viewport_size(Viewport { width, height })
            .await
            .unwrap();
        capture(page, &format!("{name}-{size}")).await;
    }
}

async fn capture_trend(page: &Page, mode: &str) {
    for theme in ["light", "dark"] {
        harness::device_appearance(page, theme).await;
        for (size, width, height) in [("desktop", 1440, 1100), ("mobile", 390, 1440)] {
            page.set_viewport_size(Viewport { width, height })
                .await
                .unwrap();
            capture(page, &format!("weight-trend-{mode}-{theme}-{size}")).await;
        }
    }
}

async fn capture_episode_journal(page: &Page, state: &str) {
    for theme in ["light", "dark"] {
        harness::device_appearance(page, theme).await;
        capture_sizes(page, &format!("episode-journal-{state}-{theme}"), 1060).await;
    }
}

async fn open_weight_entry(page: &Page) {
    page.get_by_role(AriaRole::Link, named("Record weight"))
        .press("Enter", None)
        .await
        .unwrap();
    expect(page.get_by_role(AriaRole::Dialog, named("Record weight")))
        .to_be_visible()
        .await
        .unwrap();
}

async fn show_weight_history(page: &Page) {
    page.get_by_role(AriaRole::Link, named("Reading history"))
        .press("Enter", None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Show readings"))
        .press("Enter", None)
        .await
        .unwrap();
    expect(page.get_by_role(AriaRole::Heading, named("Weight history")))
        .to_be_visible()
        .await
        .unwrap();
}

const CHART_ROUTE: &str = "**/measurements/trend?*part=chart*";

async fn trend_requests(page: &Page) -> Vec<String> {
    page.wait_for_function(
        "() => performance.getEntriesByType('resource').some(r => new URL(r.name).searchParams.get('part') === 'state')",
        None,
    ).await.unwrap();
    page.evaluate(
        "() => performance.getEntriesByType('resource').map(r => new URL(r.name)).filter(url => url.pathname.endsWith('/measurements/trend')).map(url => url.searchParams.get('part'))",
        None::<()>,
    ).await.unwrap()
}

async fn delay_numeric_chart(page: &Page) -> (Arc<Notify>, Arc<Notify>, Arc<Notify>) {
    let captured = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let delivered = Arc::new(Notify::new());
    page.route(CHART_ROUTE, {
        let captured = Arc::clone(&captured);
        let release = Arc::clone(&release);
        let delivered = Arc::clone(&delivered);
        move |route| {
            let captured = Arc::clone(&captured);
            let release = Arc::clone(&release);
            let delivered = Arc::clone(&delivered);
            async move {
                let response = route.fetch(None).await?;
                if response.status() != 200 || !response.text()?.contains("73.24") {
                    return route.continue_(None).await;
                }
                captured.notify_one();
                release.notified().await;
                let options = FulfillOptions::builder()
                    .status(response.status())
                    .headers(response.headers().iter().cloned().collect())
                    .body(response.body().to_vec())
                    .build();
                let _ = route.fulfill(options).await;
                delivered.notify_one();
                Ok(())
            }
        }
    })
    .await
    .unwrap();
    (captured, release, delivered)
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn typed_health_event_browser_reference_search() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let history = format!(
                    "{}/households/persistence-fixture/people/73001/health_events",
                    journey.origin
                );
                for (kind, title) in [
                    ("illness", "Summer cold"),
                    ("suspected_side_effect", "Skin reaction"),
                ] {
                    page.goto(&format!("{history}/new?event_kind={kind}&locale=en"), None)
                        .await
                        .unwrap();
                    page.get_by_label("Title", true)
                        .fill(title, None)
                        .await
                        .unwrap();
                    page.get_by_label("Start date", true)
                        .fill("2026-06-17", None)
                        .await
                        .unwrap();
                    if kind == "illness" {
                        page.locator("textarea[name=notes]")
                            .fill("I had a sore throat before bed.", None)
                            .await
                            .unwrap();
                        page.locator("input[name=ongoing]")
                            .uncheck(None)
                            .await
                            .unwrap();
                        page.get_by_label("End date", true)
                            .fill("2026-06-19", None)
                            .await
                            .unwrap();
                    } else {
                        page.locator("input[name='medication_80001']")
                            .check(None)
                            .await
                            .unwrap();
                    }
                    page.get_by_role(AriaRole::Button, named("Save"))
                        .click(None)
                        .await
                        .unwrap();
                    expect(page.locator("main"))
                        .to_contain_text(title)
                        .await
                        .unwrap();
                }
                let url = page.url();
                let search = page.locator("input[type=search][data-health-search]");
                let status = page.locator("[data-health-status]");
                let empty = page.locator("[data-health-empty]");
                let visible = page.locator("main article:visible");
                expect(search.clone()).to_be_visible().await.unwrap();
                expect(visible.clone()).to_have_count(2).await.unwrap();
                search.fill("SuMMer", None).await.unwrap();
                expect(visible.clone()).to_have_count(1).await.unwrap();
                expect(visible.clone())
                    .to_contain_text("Summer cold")
                    .await
                    .unwrap();
                search.fill("tablets", None).await.unwrap();
                expect(visible.clone())
                    .to_contain_text("Skin reaction")
                    .await
                    .unwrap();
                assert_eq!(page.url(), url);
                for theme in ["light", "dark"] {
                    harness::device_appearance(page, theme).await;
                    capture_sizes(page, &format!("health-search-{theme}"), 1240).await;
                }
                page.set_viewport_size(Viewport {
                    width: 390,
                    height: 844,
                })
                .await
                .unwrap();
                let title = visible.get_by_role(
                    AriaRole::Link,
                    named("Skin reaction Ongoing since 17 June 2026"),
                );
                let edit =
                    visible.get_by_role(AriaRole::Link, named("Edit Skin reaction · 17 June 2026"));
                let delete = visible.locator("button[data-dialog-open]");
                title.press("Tab", None).await.unwrap();
                expect(edit.clone()).to_be_focused().await.unwrap();
                edit.press("Tab", None).await.unwrap();
                expect(delete.clone()).to_be_focused().await.unwrap();
                delete.press("Enter", None).await.unwrap();
                let confirmation = page.locator("dialog[open]");
                expect(confirmation.clone()).to_be_visible().await.unwrap();
                page.keyboard().press("Escape", None).await.unwrap();
                expect(confirmation).to_have_count(0).await.unwrap();
                expect(delete).to_be_focused().await.unwrap();
                search.fill("sore throat", None).await.unwrap();
                expect(visible.clone()).to_have_count(1).await.unwrap();
                expect(visible.clone())
                    .to_contain_text("Summer cold")
                    .await
                    .unwrap();
                status.select_option("ended", None).await.unwrap();
                search.fill("tablets", None).await.unwrap();
                expect(visible.clone()).to_have_count(0).await.unwrap();
                expect(empty.clone()).to_be_visible().await.unwrap();
                search.fill("", None).await.unwrap();
                expect(visible.clone())
                    .to_contain_text("Summer cold")
                    .await
                    .unwrap();
                status.select_option("ongoing", None).await.unwrap();
                expect(visible.clone())
                    .to_contain_text("Skin reaction")
                    .await
                    .unwrap();
                title.press("Enter", None).await.unwrap();
                for visit in 0..2 {
                    if visit == 1 {
                        page.go_forward(None).await.unwrap();
                    }
                    expect(page.get_by_role(AriaRole::Heading, named("Skin reaction")))
                        .to_be_visible()
                        .await
                        .unwrap();
                    page.go_back(None).await.unwrap();
                    assert_eq!(
                        page.evaluate::<String>(
                            "() => JSON.stringify(history.state?.healthList?.status ?? null)",
                            None::<()>
                        )
                        .await
                        .unwrap(),
                        "\"ongoing\""
                    );
                    expect(status.clone())
                        .to_have_value("ongoing")
                        .await
                        .unwrap();
                    expect(page.locator("li[id^=event-]:focus"))
                        .to_contain_text("Skin reaction")
                        .await
                        .unwrap();
                }
                search.fill("delete this health event", None).await.unwrap();
                expect(visible.clone()).to_have_count(0).await.unwrap();
                expect(empty.clone()).to_be_visible().await.unwrap();
                assert_eq!(page.url(), url);
                page.locator("[data-health-clear]")
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(search).to_have_value("").await.unwrap();
                expect(status).to_have_value("all").await.unwrap();
                expect(empty).to_be_hidden().await.unwrap();
                expect(visible.clone()).to_have_count(2).await.unwrap();
                assert_eq!(page.url(), url);
                let mut budget = crate::interaction::Interaction::observe(journey).await;
                page.locator("[data-health-search]")
                    .fill("Skin reaction", None)
                    .await
                    .unwrap();
                page.locator("[data-event-menu] summary")
                    .press("Enter", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Record notable illness"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                let dialog = page.locator("main dialog[open]");
                dialog
                    .locator("input[name=title]")
                    .fill("Autumn cold", None)
                    .await
                    .unwrap();
                page.get_by_label("Start date", true)
                    .fill("2026-09-01", None)
                    .await
                    .unwrap();
                budget.begin();
                dialog
                    .get_by_role(AriaRole::Button, named("Save"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("[data-record-success]"))
                    .to_have_text("Health event recorded.")
                    .await
                    .unwrap();
                expect(visible.clone()).to_have_count(1).await.unwrap();
                expect(visible)
                    .to_contain_text("Skin reaction")
                    .await
                    .unwrap();
                budget
                    .assert_save(journey, "record filtered illness", false, 171)
                    .await;
                page.locator("[data-health-clear]")
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Autumn cold")
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

async fn record_illness(page: &Page, history: &str, title: &str, date: &str) {
    page.goto(&format!("{history}/new?event_kind=illness&locale=en"), None)
        .await
        .unwrap();
    page.get_by_label("Title", true)
        .fill(title, None)
        .await
        .unwrap();
    page.get_by_label("Start date", true)
        .fill(date, None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Save"))
        .click(None)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn health_episode_detail_future_start_has_no_end_action() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let history = format!(
                    "{}/households/persistence-fixture/people/73001/health_events",
                    journey.origin
                );
                record_illness(page, &history, "Future episode", "2099-12-31").await;
                page.locator("main article h2 a")
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Future episode")))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Button, named("End episode")))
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
async fn health_episode_detail_ends_the_original_episode_from_search() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let history = format!(
                    "{}/households/persistence-fixture/people/73001/health_events",
                    journey.origin
                );
                let recurrence_labels = [
                    "Recurring cold Ongoing since 21 March 2026",
                    "Recurring cold Ongoing since 12 June 2026",
                ];
                for date in ["2026-03-21", "2026-06-12"] {
                    record_illness(page, &history, "Recurring cold", date).await;
                }
                for label in recurrence_labels {
                    expect(page.get_by_role(AriaRole::Link, named(label)))
                        .to_be_visible()
                        .await
                        .unwrap();
                }
                page.goto(
                    &format!("{history}/new?event_kind=suspected_side_effect&locale=en"),
                    None,
                )
                .await
                .unwrap();
                page.get_by_label("Title", true)
                    .fill("Synthetic episode", None)
                    .await
                    .unwrap();
                page.get_by_label("Start date", true)
                    .fill("2026-06-17", None)
                    .await
                    .unwrap();
                page.locator("textarea[name=notes]")
                    .fill("First line\n[Literal note]", None)
                    .await
                    .unwrap();
                page.locator("textarea[name=action_taken]")
                    .fill("Rested until morning.", None)
                    .await
                    .unwrap();
                page.locator("input[name='medication_80001']")
                    .check(None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Save"))
                    .click(None)
                    .await
                    .unwrap();

                page.locator("[data-health-search]")
                    .fill("synthetic", None)
                    .await
                    .unwrap();
                let title = page.get_by_role(
                    AriaRole::Link,
                    named("Synthetic episode Ongoing since 17 June 2026"),
                );
                expect(title.clone()).to_be_visible().await.unwrap();
                title.press("Enter", None).await.unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Synthetic episode")))
                    .to_be_visible()
                    .await
                    .unwrap();
                let document_title: String = page
                    .evaluate("() => document.title", None::<&()>)
                    .await
                    .unwrap();
                assert!(
                    document_title.contains("Episode details"),
                    "{document_title}"
                );
                assert!(!document_title.contains("Synthetic episode"));
                assert!(!page.url().contains("Synthetic%20episode"));
                expect(page.locator("main"))
                    .to_contain_text("[Literal note]")
                    .await
                    .unwrap();
                for label in recurrence_labels {
                    expect(page.get_by_role(AriaRole::Link, named(label)))
                        .to_be_visible()
                        .await
                        .unwrap();
                }
                for theme in ["light", "dark"] {
                    harness::device_appearance(page, theme).await;
                    capture_sizes(page, &format!("health-detail-{theme}"), 1240).await;
                }
                page.set_viewport_size(Viewport {
                    width: 390,
                    height: 844,
                })
                .await
                .unwrap();
                let detail = page.url();
                let end = page.get_by_role(AriaRole::Button, named("End episode"));
                end.press("Enter", None).await.unwrap();
                let dialog = page.get_by_role(AriaRole::Dialog, named("End episode"));
                expect(dialog.clone()).to_be_visible().await.unwrap();
                dialog
                    .get_by_label("End date", true)
                    .fill("2026-06-19", None)
                    .await
                    .unwrap();
                dialog
                    .get_by_role(AriaRole::Button, named("Save"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(end).to_have_count(0).await.unwrap();
                expect(page.locator("main"))
                    .to_contain_text("[Literal note]")
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Rested until morning.")
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("19 June 2026")
                    .await
                    .unwrap();
                assert_eq!(page.url(), detail);
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn health_episode_journal_preserves_same_day_timed_and_untimed_notes() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                accounts::ActiveModel {
                    id: Set(71001),
                    preferences: Set(json!({"time_zone":"America/Los_Angeles"})),
                    ..Default::default()
                }
                .update(&journey.admin)
                .await
                .unwrap();
                households::ActiveModel {
                    id: Set(72001),
                    timezone: Set("Europe/London".into()),
                    ..Default::default()
                }
                .update(&journey.admin)
                .await
                .unwrap();
                harness::sign_in(journey).await;
                let page = &journey.page;
                let history = format!(
                    "{}/households/persistence-fixture/people/73001/health_events",
                    journey.origin
                );
                record_illness(page, &history, "Synthetic journal episode", "2026-06-17").await;
                page.locator("main article h2 a")
                    .press("Enter", None)
                    .await
                    .unwrap();
                for (note, time) in [
                    ("[Literal original text]\nFirst separate note.", None),
                    ("Second separate note.", Some("08:45")),
                ] {
                    page.get_by_role(AriaRole::Button, named("Add update"))
                        .press("Enter", None)
                        .await
                        .unwrap();
                    let dialog = page.get_by_role(AriaRole::Dialog, named("Add update"));
                    expect(dialog.clone()).to_be_visible().await.unwrap();
                    expect(dialog.clone())
                        .to_contain_text("Europe/London")
                        .await
                        .unwrap();
                    dialog
                        .locator("input[name=occurred_on]")
                        .fill("2026-06-19", None)
                        .await
                        .unwrap();
                    if let Some(time) = time {
                        dialog
                            .locator("input[name=occurred_time]")
                            .fill(time, None)
                            .await
                            .unwrap();
                    } else {
                        expect(dialog.locator("input[name=occurred_time]"))
                            .to_have_value("")
                            .await
                            .unwrap();
                    }
                    dialog
                        .locator("textarea[name=body]")
                        .fill(note, None)
                        .await
                        .unwrap();
                    if time.is_some() {
                        capture_episode_journal(page, "entry").await;
                    }
                    dialog
                        .get_by_role(AriaRole::Button, named("Save"))
                        .press("Enter", None)
                        .await
                        .unwrap();
                    expect(dialog).not().to_be_visible().await.unwrap();
                    expect(page.get_by_text(note, true))
                        .to_be_visible()
                        .await
                        .unwrap();
                }
                let main = page.locator("main");
                expect(main.clone())
                    .to_contain_text("[Literal original text]")
                    .await
                    .unwrap();
                expect(main.clone())
                    .to_contain_text("First separate note.")
                    .await
                    .unwrap();
                expect(main.clone())
                    .to_contain_text("Second separate note.")
                    .await
                    .unwrap();
                expect(main.clone())
                    .to_contain_text("19 June 2026")
                    .await
                    .unwrap();
                expect(main.clone()).to_contain_text("08:45").await.unwrap();
                expect(main).not().to_contain_text("00:00").await.unwrap();
                capture_episode_journal(page, "timeline").await;
                page.get_by_role(AriaRole::Button, named("End episode"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                let end = page.get_by_role(AriaRole::Dialog, named("End episode"));
                expect(end.locator("input[name=ended_on]"))
                    .to_have_attribute("min", "2026-06-19")
                    .await
                    .unwrap();
                page.keyboard().press("Escape", None).await.unwrap();
                expect(page.locator("main"))
                    .to_contain_text("08:45 Europe/London")
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn health_episode_history_search_opens_matching_journal_update() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                accounts::ActiveModel {
                    id: Set(71001),
                    preferences: Set(json!({"time_zone":"America/Los_Angeles"})),
                    ..Default::default()
                }
                .update(&journey.admin)
                .await
                .unwrap();
                households::ActiveModel {
                    id: Set(72001),
                    timezone: Set("Europe/London".into()),
                    ..Default::default()
                }
                .update(&journey.admin)
                .await
                .unwrap();
                harness::sign_in(journey).await;
                let page = &journey.page;
                let profile = format!(
                    "{}/households/persistence-fixture/people/73001",
                    journey.origin
                );
                let history = format!("{profile}/health_events");
                record_illness(page, &history, "Weather-related episode", "2026-06-15").await;
                page.locator("main article h2 a")
                    .press("Enter", None)
                    .await
                    .unwrap();
                let earliest = "Steam eased the cough in the morning.";
                let earlier = "Steam made breathing easier that evening.";
                let literal = "Steam eased breathing after dinner.";
                let html_like = "Steam helped before bed <em>again</em>. ΔΥΣΠΝΟΙΑ";
                let prefix = "The rest of the afternoon was uneventful. ".repeat(7);
                let latest = format!("{prefix}{literal}");
                for (date, note, time) in [
                    ("2026-06-16", earliest, None),
                    ("2026-06-17", earlier, Some("18:40")),
                    ("2026-06-18", html_like, None),
                    ("2026-06-19", latest.as_str(), None),
                ] {
                    page.get_by_role(AriaRole::Button, named("Add update"))
                        .press("Enter", None)
                        .await
                        .unwrap();
                    let dialog = page.get_by_role(AriaRole::Dialog, named("Add update"));
                    dialog
                        .locator("input[name=occurred_on]")
                        .fill(date, None)
                        .await
                        .unwrap();
                    if let Some(time) = time {
                        dialog
                            .locator("input[name=occurred_time]")
                            .fill(time, None)
                            .await
                            .unwrap();
                    }
                    dialog
                        .locator("textarea[name=body]")
                        .fill(note, None)
                        .await
                        .unwrap();
                    dialog
                        .get_by_role(AriaRole::Button, named("Save"))
                        .press("Enter", None)
                        .await
                        .unwrap();
                    expect(dialog).not().to_be_visible().await.unwrap();
                    expect(page.get_by_text(note, true))
                        .to_be_visible()
                        .await
                        .unwrap();
                }
                record_illness(page, &history, "Unrelated episode", "2026-06-16").await;

                let unrelated = page
                    .get_by_role(
                        AriaRole::Link,
                        named("Unrelated episode Ongoing since 16 June 2026"),
                    )
                    .get_attribute("href")
                    .await
                    .unwrap()
                    .unwrap();
                for path in [
                    format!("{profile}/health?locale=en"),
                    format!("{}{unrelated}", journey.origin),
                    format!(
                        "{}/households/persistence-fixture/people/73002/health_events?locale=en",
                        journey.origin
                    ),
                ] {
                    let response = page.goto(&path, None).await.unwrap().unwrap();
                    assert_eq!(response.status(), 200);
                    assert!(!response.text().await.unwrap().contains("after dinner"));
                }
                let full = page
                    .goto(&format!("{history}?locale=en"), None)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    full.header_value("cache-control").await.unwrap().as_deref(),
                    Some("no-store")
                );
                let url = page.url();
                let visible = page.locator("main article:visible");
                let search = page.locator("[data-health-search]");
                let status = page.locator("[data-health-status]");
                expect(visible.clone()).to_have_count(2).await.unwrap();
                expect(page.locator("main"))
                    .not()
                    .to_contain_text(literal)
                    .await
                    .unwrap();
                search.fill("δυσ", None).await.unwrap();
                expect(visible.clone()).to_have_count(1).await.unwrap();
                expect(visible.clone())
                    .to_contain_text("ΔΥΣΠΝΟΙΑ")
                    .await
                    .unwrap();
                search.fill("sTeAm", None).await.unwrap();
                expect(visible.clone()).to_have_count(1).await.unwrap();
                expect(page.locator("[data-health-count]"))
                    .to_have_text("1")
                    .await
                    .unwrap();
                expect(visible.clone())
                    .to_contain_text("19 June 2026")
                    .await
                    .unwrap();
                expect(visible.clone())
                    .to_contain_text(literal)
                    .await
                    .unwrap();
                expect(visible.clone())
                    .to_contain_text(earlier)
                    .await
                    .unwrap();
                expect(visible.clone())
                    .to_contain_text(html_like)
                    .await
                    .unwrap();
                expect(visible.locator("a[href*='#']:has-text('Steam made breathing')"))
                    .to_contain_text("18:40 Europe/London")
                    .await
                    .unwrap();
                let earliest_link =
                    visible.locator("a[href*='#']:has-text('Steam eased the cough')");
                expect(earliest_link.clone()).to_be_visible().await.unwrap();
                expect(earliest_link.clone())
                    .to_contain_text("16 June 2026")
                    .await
                    .unwrap();
                let updates = visible.locator("a[href*='#']");
                expect(updates.clone()).to_have_count(4).await.unwrap();
                updates.nth(2).press("Tab", None).await.unwrap();
                expect(earliest_link).to_be_focused().await.unwrap();
                expect(visible.clone())
                    .not()
                    .to_contain_text(&prefix)
                    .await
                    .unwrap();
                assert_eq!(page.url(), url);
                search.fill("breathing", None).await.unwrap();
                for theme in ["light", "dark"] {
                    harness::device_appearance(page, theme).await;
                    capture_sizes(page, &format!("episode-journal-search-{theme}"), 1060).await;
                }
                status.select_option("ended", None).await.unwrap();
                expect(visible.clone()).to_have_count(0).await.unwrap();
                expect(page.locator("[data-health-count]"))
                    .to_have_text("0")
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .not()
                    .to_contain_text(literal)
                    .await
                    .unwrap();
                let clear = page.locator("[data-health-clear]");
                clear.press("Enter", None).await.unwrap();
                expect(search.clone()).to_be_focused().await.unwrap();
                expect(search.clone()).to_have_value("").await.unwrap();
                expect(status).to_have_value("all").await.unwrap();
                expect(visible.clone()).to_have_count(2).await.unwrap();
                search.fill("after dinner", None).await.unwrap();
                let link = visible.locator("a[href*='#']:has-text('after dinner')");
                visible
                    .get_by_role(
                        AriaRole::Link,
                        named("Weather-related episode Ongoing since 15 June 2026"),
                    )
                    .press("Tab", None)
                    .await
                    .unwrap();
                expect(link.clone()).to_be_focused().await.unwrap();
                link.press("Enter", None).await.unwrap();
                expect(page.locator("main :focus"))
                    .to_contain_text(literal)
                    .await
                    .unwrap();
                expect(page.locator("main :focus"))
                    .to_contain_text("19 June 2026")
                    .await
                    .unwrap();
                assert!(!page.url().contains("dinner"));
                page.go_back(None).await.unwrap();
                expect(search.clone()).to_have_value("").await.unwrap();
                expect(page.locator("main"))
                    .not()
                    .to_contain_text(literal)
                    .await
                    .unwrap();

                search.fill("after dinner", None).await.unwrap();
                expect(visible).to_contain_text(literal).await.unwrap();
                page.locator("[data-app-drawer]")
                    .press("Enter", None)
                    .await
                    .unwrap();
                let logout = page.locator("#app-drawer[open] form[action='/logout'] button");
                expect(logout.clone()).to_be_visible().await.unwrap();
                logout.press("Enter", None).await.unwrap();
                let sign_in = page.get_by_role(AriaRole::Heading, named("Welcome back"));
                expect(sign_in.clone()).to_be_visible().await.unwrap();
                page.go_back(None).await.unwrap();
                expect(sign_in).to_be_visible().await.unwrap();
                expect(page.locator("main"))
                    .not()
                    .to_contain_text(literal)
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn weight_trend_direction_only_survives_reading_history_and_back_navigation() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let weight = format!(
                    "{}/households/persistence-fixture/people/73001/measurements",
                    journey.origin
                );
                let overview = weight.trim_end_matches("/measurements");
                page.goto(&format!("{overview}/health?locale=en"), None)
                    .await
                    .unwrap();
                open_measurements_overview(page).await;
                page.get_by_role(AriaRole::Link, named("Weight"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                assert_eq!(trend_requests(page).await, ["state"]);
                let mut budget = crate::interaction::Interaction::observe(journey).await;
                open_weight_entry(page).await;
                capture_trend(page, "entry").await;
                page.get_by_label("Weight", true)
                    .fill("75.63", None)
                    .await
                    .unwrap();
                page.locator("textarea[name=note]")
                    .fill("Discarded fictional draft", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Cancel"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Reading history")))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Record weight")))
                    .to_be_focused()
                    .await
                    .unwrap();
                open_weight_entry(page).await;
                expect(page.get_by_label("Weight", true))
                    .to_have_value("")
                    .await
                    .unwrap();
                expect(page.locator("textarea[name=note]"))
                    .to_have_value("")
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Cancel"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                let today = chrono::Utc::now().date_naive();
                for (days_ago, value) in [
                    (13, "76.38"),
                    (12, "76.31"),
                    (11, "75.81"),
                    (9, "76.05"),
                    (7, "75.4"),
                    (6, "75.77"),
                    (4, "75.12"),
                    (3, "74.78"),
                    (1, "73.88"),
                    (0, "73.24"),
                ] {
                    open_weight_entry(page).await;
                    let entry = page.content().await.unwrap();
                    assert!(
                        !entry.contains("76.31")
                            && !entry.contains("Private fictional observation")
                    );
                    let date = today - chrono::Days::new(days_ago);
                    page.locator("input[name=local]")
                        .fill(&format!("{date}T09:00"), None)
                        .await
                        .unwrap();
                    page.get_by_label("Weight", true)
                        .fill(value, None)
                        .await
                        .unwrap();
                    page.locator("textarea[name=note]")
                        .fill("Private fictional observation", None)
                        .await
                        .unwrap();
                    budget.begin();
                    page.get_by_role(AriaRole::Button, named("Save reading"))
                        .press("Enter", None)
                        .await
                        .unwrap();
                    expect(page.locator("main dialog[open]"))
                        .to_have_count(0)
                        .await
                        .unwrap();
                    expect(page.get_by_role(AriaRole::Link, named("Reading history")))
                        .to_be_visible()
                        .await
                        .unwrap();
                    expect(page.locator("[data-weight-trend-content] > :first-child"))
                        .to_be_visible()
                        .await
                        .unwrap();
                    budget
                        .assert_requests(
                            journey,
                            "record weight",
                            &[("POST", false), ("GET", false), ("GET", false)],
                            166,
                        )
                        .await;
                    let trend = page.content().await.unwrap();
                    assert!(
                        !trend.contains(value) && !trend.contains("Private fictional observation")
                    );
                }

                let assert_hidden = || async {
                    expect(page.locator("main"))
                        .to_contain_text("Down overall")
                        .await
                        .unwrap();
                    let html = page.content().await.unwrap();
                    for sensitive in ["73.24", "76.31", "Private fictional observation"] {
                        assert!(!html.contains(sensitive), "hidden figure or note in HTML");
                    }
                };
                assert_hidden().await;
                page.get_by_role(AriaRole::Button, named("Readings + average"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("73.24")
                    .await
                    .unwrap();
                expect(page.locator("[data-weight-plot] svg"))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.locator("[data-weight-plot]"))
                    .to_have_count(1)
                    .await
                    .unwrap();
                capture_trend(page, "readings").await;
                assert_eq!(trend_requests(page).await, ["chart", "state"]);
                let raw = page.locator("main details:has(> summary:text-is('Readings'))");
                let readings = raw.locator("ul");
                expect(readings.clone()).to_be_hidden().await.unwrap();
                raw.locator("summary").press("Enter", None).await.unwrap();
                expect(readings.clone()).to_be_visible().await.unwrap();
                expect(readings.clone())
                    .to_contain_text("73.24 kg")
                    .await
                    .unwrap();
                expect(readings).to_contain_text("76.31 kg").await.unwrap();
                page.get_by_role(AriaRole::Button, named("Average only"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("button[value=average_only][aria-pressed=true]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("73.97")
                    .await
                    .unwrap();
                expect(raw.clone()).to_have_count(0).await.unwrap();
                assert!(!page.content().await.unwrap().contains("73.24"));
                page.get_by_role(AriaRole::Button, named("Calendar weeks"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                for mode in ["Readings + average", "Average only"] {
                    page.get_by_role(AriaRole::Button, named(mode))
                        .press("Enter", None)
                        .await
                        .unwrap();
                    expect(page.locator("button[value=calendar_week][aria-pressed=true]"))
                        .to_be_visible()
                        .await
                        .unwrap();
                }
                page.get_by_role(AriaRole::Link, named("Previous period"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Next period"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Button, named("Next period")))
                    .to_be_disabled()
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Latest"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Rolling 7 days"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Direction only"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                assert_hidden().await;
                expect(raw).to_have_count(0).await.unwrap();
                capture_trend(page, "direction").await;

                let history = page.get_by_role(AriaRole::Link, named("Reading history"));
                history.press("Enter", None).await.unwrap();
                let confirmation =
                    page.get_by_role(AriaRole::Dialog, named("Show individual weights?"));
                expect(confirmation.clone()).to_be_visible().await.unwrap();
                confirmation
                    .get_by_role(AriaRole::Button, named("Cancel"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                assert_hidden().await;

                history.press("Enter", None).await.unwrap();
                confirmation
                    .get_by_role(AriaRole::Button, named("Show readings"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("section[aria-labelledby=readings] ol"))
                    .to_contain_text("73.24")
                    .await
                    .unwrap();
                page.evaluate::<()>("() => { history.back(); }", None::<()>)
                    .await
                    .unwrap();
                assert_hidden().await;
                page.evaluate::<()>("() => { history.back(); }", None::<()>)
                    .await
                    .unwrap();
                assert_hidden().await;

                let second = page.context().unwrap().new_page().await.unwrap();
                let trend = format!("{weight}/trend?locale=en");
                let state_route = "**/measurements/trend?*part=state*";
                let waiting = Arc::new(Notify::new());
                let release_state = Arc::new(Notify::new());
                second
                    .route(state_route, {
                        let waiting = Arc::clone(&waiting);
                        let release_state = Arc::clone(&release_state);
                        move |route| {
                            let waiting = Arc::clone(&waiting);
                            let release_state = Arc::clone(&release_state);
                            async move {
                                waiting.notify_one();
                                release_state.notified().await;
                                route
                                    .fulfill(FulfillOptions::builder().status(403).build())
                                    .await
                            }
                        }
                    })
                    .await
                    .unwrap();
                second.goto(&trend, None).await.unwrap();
                tokio::time::timeout(Duration::from_secs(10), waiting.notified())
                    .await
                    .unwrap();
                expect(second.locator("#weight-trend-summary"))
                    .to_have_count(0)
                    .await
                    .unwrap();
                release_state.notify_one();
                expect(second.locator("[data-weight-trend-invalidated]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(second.locator("#weight-trend-summary"))
                    .to_have_count(0)
                    .await
                    .unwrap();
                second.unroute(state_route).await.unwrap();
                second.goto(&trend, None).await.unwrap();
                second
                    .get_by_role(AriaRole::Button, named("Readings + average"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(second.locator("main"))
                    .to_contain_text("73.24")
                    .await
                    .unwrap();

                let (captured, release, delivered) = delay_numeric_chart(page).await;
                page.bring_to_front().await.unwrap();
                page.goto(&trend, None).await.unwrap();
                tokio::time::timeout(Duration::from_secs(10), captured.notified())
                    .await
                    .unwrap();
                second
                    .get_by_role(AriaRole::Button, named("Direction only"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(second.locator("main"))
                    .to_contain_text("Down overall")
                    .await
                    .unwrap();
                release.notify_one();
                tokio::time::timeout(Duration::from_secs(10), delivered.notified())
                    .await
                    .unwrap();
                page.bring_to_front().await.unwrap();
                assert_hidden().await;
                page.unroute(CHART_ROUTE).await.unwrap();

                second
                    .get_by_role(AriaRole::Button, named("Readings + average"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(second.locator("main"))
                    .to_contain_text("73.24")
                    .await
                    .unwrap();
                let denied = page.context().unwrap().new_page().await.unwrap();
                denied
                    .add_init_script(
                        "window.sawNumericTrend = false;
                    new MutationObserver(records => {
                      if (records.some(record => [...record.addedNodes].some(node =>
                        node.textContent?.includes('73.24')
                      ))) window.sawNumericTrend = true;
                    }).observe(document, {subtree: true, childList: true});",
                    )
                    .await
                    .unwrap();
                let (captured, release, delivered) = delay_numeric_chart(&denied).await;
                denied
                    .route("**/measurements/trend?*part=state*", |route| async move {
                        route
                            .fulfill(FulfillOptions::builder().status(403).build())
                            .await
                    })
                    .await
                    .unwrap();
                denied.bring_to_front().await.unwrap();
                denied.goto(&trend, None).await.unwrap();
                tokio::time::timeout(Duration::from_secs(10), captured.notified())
                    .await
                    .unwrap();
                release.notify_one();
                tokio::time::timeout(Duration::from_secs(10), delivered.notified())
                    .await
                    .unwrap();
                expect(denied.locator("[data-weight-trend-invalidated]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                assert!(!denied.content().await.unwrap().contains("73.24"));
                assert!(
                    !denied
                        .evaluate::<bool>("() => window.sawNumericTrend", None::<()>)
                        .await
                        .unwrap()
                );
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn measurements_show_latest_weight_once_when_changing_tiles() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let person = format!(
                    "{}/households/persistence-fixture/people/73001",
                    journey.origin
                );
                page.goto(&format!("{person}/health?locale=en"), None)
                    .await
                    .unwrap();
                open_measurements_overview(page).await;
                page.get_by_role(AriaRole::Link, named("Weight"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                open_weight_entry(page).await;
                page.get_by_label("Weight", true)
                    .fill("72.325", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Save reading"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("main [role=alert]"))
                    .to_contain_text("two decimal places")
                    .await
                    .unwrap();
                for (value, measured_at, note) in [
                    ("72.35", "2026-12-08T08:15", "Before breakfast"),
                    ("73.68", "2026-12-15T09:30", "After breakfast"),
                ] {
                    page.locator("input[name=local]")
                        .fill(measured_at, None)
                        .await
                        .unwrap();
                    page.locator("textarea[name=note]")
                        .fill(note, None)
                        .await
                        .unwrap();
                    page.get_by_label("Weight", true)
                        .fill(value, None)
                        .await
                        .unwrap();
                    page.get_by_role(AriaRole::Button, named("Save reading"))
                        .press("Enter", None)
                        .await
                        .unwrap();
                    expect(page.locator("main dialog[open]")).to_have_count(0).await.unwrap();
                    expect(page.get_by_role(AriaRole::Link, named("Record weight")))
                        .to_be_visible()
                        .await
                        .unwrap();
                    assert!(!page.content().await.unwrap().contains(value));
                    if value == "72.35" {
                        open_weight_entry(page).await;
                        page.get_by_label("Weight", true)
                            .fill("73.681", None)
                            .await
                            .unwrap();
                        page.get_by_role(AriaRole::Button, named("Save reading"))
                            .press("Enter", None)
                            .await
                            .unwrap();
                        expect(page.locator("main [role=alert]"))
                            .to_contain_text("two decimal places")
                            .await
                            .unwrap();
                        let entry = page.content().await.unwrap();
                        assert!(!entry.contains("72.35") && !entry.contains("Before breakfast"));
                    }
                }
                show_weight_history(page).await;
                for theme in ["light", "dark"] {
                    harness::device_appearance(page, theme).await;
                    for (size, width, height) in [("desktop", 1440, 1100), ("mobile", 390, 1440)] {
                        page.set_viewport_size(Viewport { width, height })
                            .await
                            .unwrap();
                        capture(page, &format!("weight-history-{theme}-{size}")).await;
                    }
                    let ratios = page.locator("section[aria-labelledby=readings] li").first().evaluate::<Vec<f64>>(r#"row => {
                        const canvas = document.createElement('canvas').getContext('2d', {willReadFrequently:true});
                        const luminance = colour => {
                            canvas.fillStyle = colour;
                            canvas.fillRect(0, 0, 1, 1);
                            const [r, g, b] = Array.from(canvas.getImageData(0, 0, 1, 1).data, byte => {
                                const v = byte / 255;
                                return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
                            });
                            return 0.2126 * r + 0.7152 * g + 0.0722 * b;
                        };
                        return [...row.querySelectorAll('button[value=edit], button[data-dialog-open]')].map(button => {
                            const style = getComputedStyle(button);
                            const pair = [luminance(style.color), luminance(style.backgroundColor)];
                            return (Math.max(...pair) + 0.05) / (Math.min(...pair) + 0.05);
                        });
                    }"#, None::<()>).await.unwrap();
                    assert_eq!(ratios.len(), 2);
                    assert!(ratios.iter().all(|ratio| *ratio >= 4.5), "{theme} reading action contrast {ratios:?}");
                }
                page.goto(
                    &format!("{}/profile/care-history/73001/measurements", journey.origin),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("72.35")
                    .await
                    .unwrap();
                for theme in ["light", "dark"] {
                    harness::device_appearance(page, theme).await;
                    capture_both(page, &format!("personal-weight-history-{theme}")).await;
                }
                let overview = format!("{person}/health?locale=en");
                page.goto(&overview, None).await.unwrap();
                let html = page.content().await.unwrap();
                assert!(!html.contains("72.35"));
                let summary = page.locator("[data-tile=measurements]");
                expect(summary.clone()).to_contain_text("73.68 kg").await.unwrap();
                expect(summary.locator("[data-summary-kind=weight]")).to_be_visible().await.unwrap();
                for theme in ["light", "dark"] {
                    harness::device_appearance(page, theme).await;
                    capture_sizes(page, &format!("health-weight-{theme}"), 1120).await;
                }
                assert!(!html.contains("breakfast"));
                assert!(!html.contains("Show figures") && !html.contains("Hide figures"));
                let edit = page.get_by_role(AriaRole::Button, named("Edit dashboard"));
                let editor = page.get_by_role(AriaRole::Dialog, named("Edit dashboard"));
                let size = editor.get_by_role(AriaRole::Combobox, named("Weight"));
                let save = editor.get_by_role(AriaRole::Button, named("Save layout"));
                edit.press("Enter", None).await.unwrap();
                let weight_choice = editor.get_by_role(AriaRole::Checkbox, named("Weight"));
                weight_choice.press("Space", None).await.unwrap();
                size.select_option("1", None).await.unwrap();
                save.click(None).await.unwrap();
                let tile = page.get_by_role(AriaRole::Link, named("Weight"));
                expect(tile.clone()).to_contain_text("73.68 kg").await.unwrap();
                expect(summary.locator("[data-summary-kind=weight]")).to_be_hidden().await.unwrap();
                tile.press("Enter", None).await.unwrap();
                page.get_by_role(AriaRole::Button, named("Readings + average")).press("Enter", None).await.unwrap();
                expect(page.locator("[data-weight-plot] svg")).to_be_visible().await.unwrap();
                page.goto(&overview, None).await.unwrap();
                expect(tile.clone()).to_contain_text("73.68 kg").await.unwrap();
                page.reload(None).await.unwrap();
                expect(tile.clone()).to_be_visible().await.unwrap();
                expect(summary.clone()).to_be_visible().await.unwrap();
                expect(summary.locator("[data-summary-kind=weight]")).to_be_hidden().await.unwrap();
                let reading = tile.inner_text().await.unwrap();
                assert!(reading.contains("73.68 kg") && !reading.contains("72.35") && !reading.contains("09:30"));
                assert!(!page.evaluate::<bool>("() => performance.getEntriesByType('resource').some(r => new URL(r.name).searchParams.has('part'))", None::<()>).await.unwrap());
                edit.press("Enter", None).await.unwrap();
                size.select_option("2", None).await.unwrap();
                save.click(None).await.unwrap();
                expect(page.locator("[data-weight-widget] [data-weight-plot] svg")).to_be_visible().await.unwrap();
                assert_eq!(trend_requests(page).await, ["chart", "state"]);
                let start = page.locator("[data-weight-zoom] [data-start]");
                expect(start.clone()).to_have_value("2026-12-08").await.unwrap();
                start.fill("2026-12-11", None).await.unwrap();
                start.press("Tab", None).await.unwrap();
                expect(start.clone()).to_have_value("2026-12-11").await.unwrap();
                page.get_by_role(AriaRole::Button, named("All dates")).press("Enter", None).await.unwrap();
                expect(start).to_have_value("2026-12-08").await.unwrap();
                for theme in ["light", "dark"] {
                    harness::device_appearance(page, theme).await;
                    page.evaluate::<Value>("() => window.scrollTo(0, 0)", None::<()>).await.unwrap();
                    capture_sizes(page, &format!("weight-widget-{theme}"), 1480).await;
                }
                tile.press("Enter", None).await.unwrap();
                page.get_by_role(AriaRole::Button, named("Direction only")).press("Enter", None).await.unwrap();
                expect(page.locator("#weight-trend-summary")).to_be_visible().await.unwrap();
                page.goto(&overview, None).await.unwrap();
                expect(page.locator("[data-weight-widget] #weight-trend-summary")).to_be_visible().await.unwrap();
                assert!(!page.content().await.unwrap().contains("73.68"));
                tile.press("Enter", None).await.unwrap();
                page.get_by_role(AriaRole::Button, named("Readings + average")).press("Enter", None).await.unwrap();
                expect(page.locator("[data-weight-plot] svg")).to_be_visible().await.unwrap();
                page.goto(&overview, None).await.unwrap();
                expect(page.locator("[data-weight-widget] [data-weight-plot] svg")).to_be_visible().await.unwrap();
                edit.press("Enter", None).await.unwrap();
                weight_choice.press("Space", None).await.unwrap();
                save.click(None).await.unwrap();
                expect(page.locator("[data-weight-selected]")).to_have_count(0).await.unwrap();
                expect(summary.locator("[data-summary-kind=weight]")).to_be_visible().await.unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Weight history")))
                    .to_have_count(0)
                    .await
                    .unwrap();
                open_measurements_overview(page).await;
                page.get_by_role(AriaRole::Link, named("Weight"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Reading history"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Weight history")))
                    .to_be_visible()
                    .await
                    .unwrap();
                for reading in ["72.35 kg", "73.68 kg"] {
                    expect(page.locator("section[aria-labelledby=readings] ol"))
                        .to_contain_text(reading)
                        .await
                        .unwrap();
                }
                let html = page.content().await.unwrap();
                assert!(!html.contains("Show figures") && !html.contains("Hide figures"));
                page.locator("button[value=edit]")
                    .first()
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_label("Weight", true)
                    .fill("74.875", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Save correction"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("main [role=alert]"))
                    .to_contain_text("two decimal places")
                    .await
                    .unwrap();
                page.get_by_label("Weight", true)
                    .fill("74,88", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Save correction"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("74.88")
                    .await
                    .unwrap();
                let delete = page.locator("main button[data-dialog-open]").first();
                delete.press("Enter", None).await.unwrap();
                let dialog = page.locator("main dialog[open]");
                expect(dialog.clone())
                    .to_contain_text("74.88")
                    .await
                    .unwrap();
                dialog
                    .locator("[data-dialog-close]")
                    .click(None)
                    .await
                    .unwrap();
                expect(delete.clone()).to_be_focused().await.unwrap();
                delete.click(None).await.unwrap();
                dialog
                    .locator("button[value=delete]")
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("main button[value=edit]"))
                    .to_have_count(1)
                    .await
                    .unwrap();
                assert!(!page.content().await.unwrap().contains("74.88"));
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn measurement_mass_correction_keeps_microsecond_observation() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                use crate::fixtures::browser::{GUARDIAN_SESSION_TOKEN, seed_dependent_sharing};

                seed_dependent_sharing(&journey.admin).await;
                let person = people::Entity::find_by_id(73001)
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                let id = uuid::Uuid::new_v4();
                let observed_at = "2026-10-25T01:30:00.123456+01:00";
                let client = reqwest::Client::builder().no_proxy().build().unwrap();
                let endpoint = format!("{}/api/v1/households/72001/measurements", journey.origin);
                let created = client
                    .post(&endpoint)
                    .bearer_auth(GUARDIAN_SESSION_TOKEN)
                    .json(&json!({"measurement": {
                        "portable_id": id,
                        "person_id": person.portable_id,
                        "kind": "body_weight",
                        "observed_at": observed_at,
                        "time_zone": "Europe/London",
                        "components": [{"code": "mass", "value": "72.326", "unit": "kg"}]
                    }}))
                    .send()
                    .await
                    .unwrap();
                assert_eq!(created.status(), reqwest::StatusCode::CREATED);

                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/people/73001/measurements",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                page.locator(format!("button[data-reading='{id}']"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("input[name=local]"))
                    .to_have_value("2026-10-25T01:30:00.123")
                    .await
                    .unwrap();
                expect(page.locator("select[name=offset]"))
                    .to_have_value("+01:00")
                    .await
                    .unwrap();
                expect(page.get_by_label("Weight", true))
                    .to_have_value("72.33")
                    .await
                    .unwrap();
                page.locator("textarea[name=note]")
                    .fill("Note only", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Save correction"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("72.33 kg")
                    .await
                    .unwrap();
                let unchanged = client
                    .get(format!("{endpoint}/{id}"))
                    .bearer_auth(GUARDIAN_SESSION_TOKEN)
                    .send()
                    .await
                    .unwrap()
                    .error_for_status()
                    .unwrap()
                    .json::<Value>()
                    .await
                    .unwrap();
                assert_eq!(unchanged["data"]["components"][0]["value"], "72.326");
                assert_eq!(unchanged["data"]["note"], "Note only");
                page.locator(format!("button[data-reading='{id}']"))
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_label("Weight", true)
                    .fill("74.88", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Save correction"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("74.88")
                    .await
                    .unwrap();
                let saved = client
                    .get(format!("{endpoint}/{id}"))
                    .bearer_auth(GUARDIAN_SESSION_TOKEN)
                    .send()
                    .await
                    .unwrap()
                    .error_for_status()
                    .unwrap()
                    .json::<Value>()
                    .await
                    .unwrap();
                assert_eq!(saved["data"]["components"][0]["value"], "74.88");
                assert_eq!(saved["data"]["observed_at"], observed_at);
                assert_eq!(saved["data"]["time_zone"], "Europe/London");
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn typed_pause_browser_reference() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/people/73001/treatments",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                let assignment =
                    page.locator("section[aria-labelledby='assignments-heading'] article");
                expect(assignment.clone())
                    .to_contain_text("Synthetic tablets")
                    .await
                    .unwrap();
                assignment
                    .get_by_text("Pause options", true)
                    .click(None)
                    .await
                    .unwrap();
                assignment
                    .get_by_label("Pause reason", true)
                    .select_option("clinician_advice", None)
                    .await
                    .unwrap();
                assignment
                    .get_by_label("Pause note", true)
                    .fill("Synthetic temporary pause", None)
                    .await
                    .unwrap();
                assignment
                    .get_by_role(AriaRole::Button, named("Pause treatment"))
                    .click(None)
                    .await
                    .unwrap();
                expect(assignment.clone())
                    .to_contain_text("Synthetic temporary pause")
                    .await
                    .unwrap();
                capture_both(page, "paused").await;
                assignment
                    .get_by_role(AriaRole::Button, named("Resume treatment"))
                    .click(None)
                    .await
                    .unwrap();
                expect(assignment.clone())
                    .to_contain_text("Active")
                    .await
                    .unwrap();
                expect(assignment.get_by_role(AriaRole::Button, named("Resume treatment")))
                    .to_have_count(0)
                    .await
                    .unwrap();
                capture_both(page, "resumed").await;
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn typed_occurrence_browser_reference() {
    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| Box::pin(async move {
        person_medications::ActiveModel {
            id: Set(81001),
            administration_kind: Set(0),
            ..Default::default()
        }
        .update(&journey.admin)
        .await
        .unwrap();
        harness::sign_in(journey).await;
        let page = &journey.page;
        page.goto(&format!("{}/households/persistence-fixture/people/73001/treatments/assignments/81001/doses", journey.origin), None).await.unwrap();
        let row = page.locator("article[aria-label^='Dose ']").first();
        expect(row.clone()).to_be_visible().await.unwrap();
        row.get_by_role(AriaRole::Button, named("Record not taken")).click(None).await.unwrap();
        row.get_by_label("Reason", true).select_option("refused", None).await.unwrap();
        row.get_by_label("Note (optional)", true).fill("Synthetic missed dose", None).await.unwrap();
        row.get_by_role(AriaRole::Button, named("Confirm not taken")).click(None).await.unwrap();
        expect(row.clone()).to_contain_text("Synthetic missed dose").await.unwrap();
        capture_both(page, "not-taken").await;
        row.get_by_role(AriaRole::Button, named("Reopen dose")).click(None).await.unwrap();
        row.get_by_role(AriaRole::Button, named("Confirm reopening")).click(None).await.unwrap();
        expect(row.locator("[data-dose-outcome]")).to_contain_text("Open").await.unwrap();
        capture_both(page, "reopened").await;
    })).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn health_overview_back_rejects_the_wrong_person_on_a_direct_url() {
    harness::journey(Viewport { width: 390, height: 844 }, |journey| {
        Box::pin(async move {
            harness::sign_in(journey).await;
            let page = &journey.page;
            let url = format!("{}/households/persistence-fixture/people/73001/health", journey.origin);
            page.goto(&url, None).await.unwrap();
            expect(page.locator("[data-health-overview='73001']")).to_be_visible().await.unwrap();
            assert!(page.evaluate::<bool>(r##"async () => {
                const root = document.querySelector('[data-health-overview]');
                let switches = 0;
                document.addEventListener('health-person-changing', () => switches++);
                const traverse = action => new Promise(resolve => {
                    window.addEventListener('popstate', () => resolve(), { once: true });
                    action();
                });
                await traverse(() => document.querySelector('a[href="#main"]').click());
                if (location.hash !== '#main' || root.querySelector('[data-health-tiles]').hidden) return false;
                await traverse(() => history.back());
                return !location.hash && root.isConnected && switches === 0;
            }"##, None::<()>).await.unwrap());
            page.locator("[data-health-overview] [data-dashboard-selector] summary").press("ArrowDown", None).await.unwrap();
            page.locator("[data-person-id='73002']").press("Enter", None).await.unwrap();
            expect(page.locator("[data-health-overview='73002']")).to_be_visible().await.unwrap();
            page.evaluate::<bool>(r#"() => {
                const wrong = document.querySelector('[data-health-overview]').outerHTML;
                const original = window.fetch;
                window.fetch = (url, options) => String(url).endsWith('/73001/health')
                    ? Promise.resolve(new Response(wrong, { headers: { 'Content-Type': 'text/html' } }))
                    : original(url, options);
                return true;
            }"#, None::<()>).await.unwrap();
            page.go_back(None).await.unwrap();
            expect(page.locator("[data-health-overview='73001']")).to_be_visible().await.unwrap();
            assert_eq!(page.url(), url);
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn typed_health_event_browser_reference() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.get_by_role(AriaRole::Link, named("Health"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                let mut budget = crate::interaction::Interaction::observe(journey).await;
                let selector = page.locator("[data-health-overview] [data-dashboard-selector] summary");
                expect(page.locator("[data-health-overview='73001']")).to_be_visible().await.unwrap();
                let edit = page.get_by_role(AriaRole::Button, named("Edit dashboard"));
                let weight = page.get_by_role(AriaRole::Link, named("Weight"));
                edit.press("Enter", None).await.unwrap();
                let editor = page.get_by_role(AriaRole::Dialog, named("Edit dashboard"));
                let toggle = editor.get_by_role(AriaRole::Checkbox, named("Weight"));
                for theme in ["light", "dark"] {
                    harness::device_appearance(page, theme).await;
                    capture_sizes(page, &format!("health-layout-{theme}"), 1120).await;
                }
                editor.get_by_role(AriaRole::Button, named("Move up · Measurements")).press("Enter", None).await.unwrap();
                expect(editor.locator("li").first()).to_contain_text("Measurements").await.unwrap();
                toggle.press("Space", None).await.unwrap();
                toggle.press("Escape", None).await.unwrap();
                expect(edit.clone()).to_be_focused().await.unwrap();
                expect(weight.clone()).to_be_hidden().await.unwrap();
                edit.press("Enter", None).await.unwrap();
                editor.get_by_role(AriaRole::Checkbox, named("Temperature")).press("Space", None).await.unwrap();
                editor.get_by_role(AriaRole::Button, named("Move up · Measurements")).press("Enter", None).await.unwrap();
                editor.get_by_role(AriaRole::Button, named("Save layout")).press("Enter", None).await.unwrap();
                page.reload(None).await.unwrap();
                expect(weight.clone()).to_be_hidden().await.unwrap();
                expect(page.locator("[data-health-tiles] > :visible").first()).to_contain_text("Measurements").await.unwrap();
                let temperature = page.get_by_role(AriaRole::Link, named("Temperature"));
                expect(temperature.clone()).to_be_visible().await.unwrap();
                selector.press("ArrowDown", None).await.unwrap();
                expect(page.locator("[data-person-id='73001']")).to_be_focused().await.unwrap();
                expect(page.locator("[data-person-id='all']")).to_have_count(0).await.unwrap();
                for theme in ["light", "dark"] {
                    harness::device_appearance(page, theme).await;
                    capture_both(page, &format!("health-selector-{theme}")).await;
                }
                let (send, mut switched) = tokio::sync::mpsc::unbounded_channel();
                page.on_response(move |response| {
                    if response.url().contains("/people/73002/health?") {
                        let _ = send.send(response);
                    }
                    async { Ok(()) }
                }).await.unwrap();
                budget.begin();
                page.evaluate::<bool>("() => { window.sameHealthDocument = true; return true; }", None::<()>).await.unwrap();
                page.locator("[data-person-id='73002']").press("Enter", None).await.unwrap();
                expect(page.locator("[data-health-overview='73002']")).to_be_visible().await.unwrap();
                assert!(page.url().contains("/people/73002/health"));
                assert!(page.evaluate::<bool>("() => !!window.sameHealthDocument", None::<()>).await.unwrap());
                budget.assert_requests(journey, "switch person", &[("GET", false)], 25).await;
                let response = tokio::time::timeout(std::time::Duration::from_secs(3), switched.recv()).await.unwrap().unwrap();
                let panel = String::from_utf8(response.body().await.unwrap()).unwrap();
                println!("Health switch response: {} bytes", panel.len());
                assert!(panel.contains("data-health-overview=\"73002\""));
                assert!(!panel.contains("<html") && !panel.contains("<main") && !panel.contains("<script"));
                assert!(panel.len() <= 18 * 1024);
                expect(weight.clone()).to_be_hidden().await.unwrap();
                expect(temperature.clone()).to_be_hidden().await.unwrap();
                page.go_back(None).await.unwrap();
                expect(page.locator("[data-health-overview='73001']")).to_be_visible().await.unwrap();
                expect(weight.clone()).to_be_hidden().await.unwrap();
                edit.press("Enter", None).await.unwrap();
                editor.get_by_role(AriaRole::Button, named("Restore defaults")).click(None).await.unwrap();
                editor.get_by_role(AriaRole::Button, named("Save layout")).click(None).await.unwrap();
                expect(weight).to_be_hidden().await.unwrap();
                expect(temperature).to_be_hidden().await.unwrap();
                page.go_forward(None).await.unwrap();
                expect(page.locator("[data-health-overview='73002']")).to_be_visible().await.unwrap();
                page.locator("main").get_by_role(AriaRole::Link, named("Conditions")).click(None).await.unwrap();
                let home = page.get_by_role(AriaRole::Navigation, named("Breadcrumb")).get_by_role(AriaRole::Link, named("Health"));
                expect(home).to_have_attribute("href", "/households/persistence-fixture/people/73002/health?locale=en").await.unwrap();
                page.set_viewport_size(Viewport {
                    width: 320,
                    height: 720,
                })
                .await
                .unwrap();
                let today = format!(
                    "{}/households/persistence-fixture/dashboard",
                    journey.origin
                );
                for selection in ["all", "73002"] {
                    page.goto(&format!("{today}?dashboard_person_id={selection}"), None)
                        .await
                        .unwrap();
                    page.locator("main")
                        .get_by_role(AriaRole::Link, named("Health"))
                        .press("Enter", None)
                        .await
                        .unwrap();
                    expect(page.locator("[data-health-overview='73001']"))
                        .to_be_visible()
                        .await
                        .unwrap();
                    assert!(
                        page.evaluate::<bool>(
                            "() => document.documentElement.scrollWidth <= innerWidth",
                            None::<()>
                        )
                        .await
                        .unwrap()
                    );
                }
                edit.press("Enter", None).await.unwrap();
                editor.get_by_role(AriaRole::Checkbox, named("Care history")).press("Space", None).await.unwrap();
                editor.get_by_role(AriaRole::Button, named("Save layout")).click(None).await.unwrap();
                expect(page.locator("[data-care-selected]")).to_be_visible().await.unwrap();
                page.locator("[data-tile=care]").press("Enter", None).await.unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Care history"))).to_be_visible().await.unwrap();
                harness::device_appearance(page, "light").await;
                page.set_viewport_size(Viewport {
                    width: 1440,
                    height: 1000,
                })
                .await
                .unwrap();
                let person = format!(
                    "{}/households/persistence-fixture/people/73001",
                    journey.origin
                );
                page.goto(&format!("{person}?lang=en"), None).await.unwrap();
                page.get_by_role(AriaRole::Link, named("Health overview"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Health overview")))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("No health events recorded yet.")
                    .await
                    .unwrap();
                let menu = page.locator("[data-event-menu] summary");
                menu.press("Enter", None).await.unwrap();
                page.get_by_role(AriaRole::Link, named("Record suspected side effect")).press("Tab", None).await.unwrap();
                expect(page.locator("[data-event-menu][open]")).to_have_count(0).await.unwrap();
                menu.press("Enter", None).await.unwrap();
                for theme in ["light", "dark"] {
                    harness::device_appearance(page, theme).await;
                    capture_both(page, &format!("health-record-menu-{theme}")).await;
                }
                let illness = page.get_by_role(AriaRole::Link, named("Record notable illness"));
                illness.press("Enter", None).await.unwrap();
                let dialog = page.locator("main dialog[open]");
                expect(dialog.clone()).to_be_visible().await.unwrap();
                dialog.press("Escape", None).await.unwrap();
                expect(menu.clone()).to_be_focused().await.unwrap();
                menu.press("Enter", None).await.unwrap();
                page.get_by_role(AriaRole::Link, named("Record suspected side effect"))
                    .click(None)
                    .await
                    .unwrap();
                expect(dialog).to_be_visible().await.unwrap();
                for theme in ["light", "dark"] {
                    harness::device_appearance(page, theme).await;
                    capture_both(page, &format!("health-side-effect-{theme}")).await;
                }
                page.get_by_label("Title", true)
                    .fill("Synthetic reaction", None)
                    .await
                    .unwrap();
                page.get_by_label("Start date", true)
                    .fill("2026-10-01", None)
                    .await
                    .unwrap();
                page.locator("input[name='medication_80001']")
                    .check(None)
                    .await
                    .unwrap();
                budget.begin();
                page.get_by_role(AriaRole::Button, named("Save"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Synthetic reaction")
                    .await
                    .unwrap();
                expect(page.locator("main dialog[open]")).to_have_count(0).await.unwrap();
                expect(page.locator("[data-record-success]")).to_have_text("Health event recorded.").await.unwrap();
                expect(page.locator("[data-tile=care]")).to_contain_text("Synthetic reaction").await.unwrap();
                expect(page.locator("[data-tile=referrals]")).to_be_visible().await.unwrap();
                budget.assert_save(journey, "record suspected side effect with care history and referrals", false, 177).await;
                page.get_by_role(AriaRole::Link, named("All health events")).click(None).await.unwrap();
                capture_both(page, "health-created").await;
                page.locator("main article")
                    .get_by_role(
                        AriaRole::Link,
                        named("Edit Synthetic reaction · 1 October 2026"),
                    )
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_label("Title", true)
                    .fill("Synthetic edited reaction", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Save"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Synthetic edited reaction")
                    .await
                    .unwrap();
                capture_both(page, "health-edited").await;
                for (title, date) in [
                    ("Earlier event", "2026-02-01"),
                    ("Spring illness", "2026-03-21"),
                    ("Summer illness", "2026-06-17"),
                ] {
                    page.locator("[data-event-menu] summary").press("Enter", None).await.unwrap();
                    page.get_by_role(AriaRole::Link, named("Record notable illness"))
                        .click(None)
                        .await
                        .unwrap();
                    page.get_by_label("Title", true)
                        .fill(title, None)
                        .await
                        .unwrap();
                    page.get_by_label("Start date", true)
                        .fill(date, None)
                        .await
                        .unwrap();
                    if title == "Summer illness" {
                        page.locator("input[name=ongoing]")
                            .uncheck(None)
                            .await
                            .unwrap();
                        page.get_by_label("End date", true)
                            .fill("2026-06-19", None)
                            .await
                            .unwrap();
                    }
                    page.get_by_role(AriaRole::Button, named("Save"))
                        .click(None)
                        .await
                        .unwrap();
                    expect(page.locator("main"))
                        .to_contain_text(title)
                        .await
                        .unwrap();
                }
                page.set_viewport_size(Viewport {
                    width: 1440,
                    height: 1000,
                })
                .await
                .unwrap();
                let breadcrumb = page.get_by_role(AriaRole::Navigation, named("Breadcrumb"));
                let ancestor = breadcrumb.get_by_role(AriaRole::Link, named("Health"));
                expect(ancestor.clone())
                    .to_have_attribute(
                        "href",
                        "/households/persistence-fixture/people/73001/health?locale=en",
                    )
                    .await
                    .unwrap();
                ancestor.click(None).await.unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Synthetic edited reaction")
                    .await
                    .unwrap();
                expect(page.locator("main [aria-labelledby=recent-events] li a"))
                    .to_have_count(3)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Earlier event")))
                    .to_have_count(0)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Ongoing since 1 October 2026")
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("17 June 2026 to 19 June 2026")
                    .await
                    .unwrap();
                assert!(
                    page.evaluate::<bool>(
                        r#"() => {
                    const links = [...document.querySelectorAll("main [aria-labelledby=recent-events] li a")];
                    return links.every(a =>
                        a.offsetWidth >= a.parentElement.clientWidth - 1 && a.offsetHeight >= 44);
                }"#,
                        None::<()>
                    )
                    .await
                    .unwrap()
                );
                for theme in ["light", "dark"] {
                    harness::device_appearance(page, theme).await;
                    for (size, width, height) in [("desktop", 1440, 1100), ("mobile", 390, 1440)] {
                        page.set_viewport_size(Viewport { width, height })
                            .await
                            .unwrap();
                        capture(page, &format!("health-overview-{theme}-{size}")).await;
                    }
                }
                page.set_viewport_size(Viewport { width: 390, height: 844 }).await.unwrap();
                page.get_by_role(AriaRole::Link, named("Conditions")).press("Tab", None).await.unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Referrals"))).to_be_focused().await.unwrap();
                assert!(page.evaluate::<bool>(
                    "() => document.activeElement.getBoundingClientRect().bottom <= document.querySelector('[data-mobile-shortcuts]').getBoundingClientRect().top",
                    None::<()>
                ).await.unwrap());
                page.get_by_role(AriaRole::Link, named("Synthetic edited reaction"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("main h1"))
                    .to_contain_text("Synthetic edited reaction")
                    .await
                    .unwrap();
                breadcrumb
                    .get_by_role(AriaRole::Link, named("Health"))
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("All health events"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Earlier event")
                    .await
                    .unwrap();
                assert_eq!(page.url(), format!("{person}/health_events?locale=en"));
                for (locale, date) in [
                    ("es", "1 de octubre de 2026"),
                    ("pt", "1 de outubro de 2026"),
                    ("cy", "1 Hydref 2026"),
                    ("ga", "1 Deireadh Fómhair 2026"),
                ] {
                    page.goto(&format!("{person}/health?locale={locale}"), None)
                        .await
                        .unwrap();
                    expect(page.locator("main"))
                        .to_contain_text(date)
                        .await
                        .unwrap();
                    page.get_by_role(AriaRole::Link, named("Synthetic edited reaction"))
                        .click(None)
                        .await
                        .unwrap();
                    expect(page.locator("main h1"))
                        .to_contain_text("Synthetic edited reaction")
                        .await
                        .unwrap();
                }
            })
        },
    )
    .await;
}

const MED2_SCREENSHOT_DIR: &str = "docs/screenshots/med2-episodes";
const TEST_SESSION_KEY: &str =
    "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBw==";

struct Med2Seed {
    legacy_event_id: i64,
    prior_event_id: i64,
    prn_medication_id: i64,
    first_prn_take_id: i64,
    second_prn_take_id: i64,
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn episode_dose_picker_prioritises_episode_dates_and_reaches_older_takes() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                let db = &journey.admin;
                let seed = seed_med2_fixtures(db).await;
                let source = medication_takes::Entity::find_by_id(seed.first_prn_take_id)
                    .one(db)
                    .await
                    .unwrap()
                    .unwrap();
                let mut ids = Vec::new();
                for index in 0..53 {
                    let (month, day, hour) = match index {
                        0 => (3, 3, 9),
                        1 => (4, 1, 23),
                        _ => (5, 3, 9),
                    };
                    let instant = NaiveDate::from_ymd_opt(2026, month, day)
                        .unwrap()
                        .and_hms_micro_opt(hour, 30, 0, 123_456)
                        .unwrap();
                    let take = medication_takes::ActiveModel {
                        id: Default::default(),
                        portable_id: Set(format!("episode-picker-{index}")),
                        taken_at: Set(Some(instant)),
                        ..source.clone().into_active_model()
                    }
                    .insert(db)
                    .await
                    .unwrap();
                    ids.push(take.id);
                }
                harness::sign_in(journey).await;
                let page = &journey.page;
                let url = format!(
                    "{}/households/persistence-fixture/people/73001/health_events/{}?locale=en",
                    journey.origin, seed.legacy_event_id
                );
                page.goto(&url, None).await.unwrap();
                let picker = page.locator("section[aria-labelledby='link-dose-heading']");
                let options = picker.locator("select[name=medication_take_id] option");
                assert_eq!(
                    options.first().get_attribute("value").await.unwrap(),
                    Some(ids[1].to_string()),
                    "the April episode must suggest the April dose ahead of 53 newer doses"
                );
                let selected = picker.locator("output[for='episode-dose']");
                expect(selected.clone()).to_be_visible().await.unwrap();
                expect(selected.clone()).to_contain_text("2026-04-02 00:30 UTC+01:00").await.unwrap();
                expect(selected.clone()).to_contain_text("Synthetic PRN relief").await.unwrap();
                expect(selected.clone()).to_contain_text("2 tablet").await.unwrap();
                assert!(page.evaluate::<bool>(
                    "() => { const summary = document.querySelector('output[for=episode-dose]'); return summary.scrollWidth <= summary.clientWidth && summary.scrollHeight <= summary.clientHeight && summary.getBoundingClientRect().right <= innerWidth; }",
                    None::<()>,
                ).await.unwrap(), "the full selected dose must fit the mobile card");
                assert!(page.evaluate::<bool>(
                    "() => { const style = getComputedStyle(document.querySelector('#episode-dose')); return style.appearance === 'auto' && style.backgroundImage === 'none' && parseFloat(style.paddingInlineEnd) >= 36 && style.textOverflow === 'ellipsis'; }",
                    None::<()>,
                ).await.unwrap(), "the picker must reserve space for its arrow when text overflows");
                picker
                    .get_by_role(AriaRole::Link, named("Other dates"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(options.clone()).to_have_count(50).await.unwrap();
                picker
                    .get_by_role(AriaRole::Link, named("Older doses"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(options.clone()).to_have_count(4).await.unwrap();
                expect(selected.clone()).to_contain_text("2026-05-03 10:30 UTC+01:00").await.unwrap();
                picker.locator("select[name=medication_take_id]").select_option(ids[0].to_string(), None).await.unwrap();
                expect(selected.clone()).to_contain_text("2026-03-03 09:30 UTC+00:00").await.unwrap();
                expect(selected).not().to_contain_text("2026-05-03").await.unwrap();
                for (position, id) in (0..).zip([ids[4], ids[3], ids[2], ids[0]]) {
                    assert_eq!(
                        options
                            .nth(position)
                            .get_attribute("value")
                            .await
                            .unwrap(),
                        Some(id.to_string())
                    );
                }
                let now = chrono::Utc::now().naive_utc();
                let episode = health_events::ActiveModel {
                    household_id: Set(72001),
                    person_id: Set(73001),
                    event_kind: Set(0),
                    title: Set("Ongoing episode".into()),
                    started_on: Set(NaiveDate::from_ymd_opt(2026, 4, 2).unwrap()),
                    medical_help_sought: Set(false),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                }.insert(db).await.unwrap();
                let path = format!("/households/persistence-fixture/people/73001/health_events/{}", episode.id);
                verify_dose_links_after_rejected_update(page, &journey.origin, &path).await;
                let linked = ids[2..].iter().copied().chain([seed.first_prn_take_id, seed.second_prn_take_id]);
                health_event_dose_links::Entity::insert_many(linked.map(|id| health_event_dose_links::ActiveModel {
                    household_id: Set(72001),
                    person_id: Set(73001),
                    health_event_id: Set(episode.id),
                    medication_take_id: Set(id),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                })).exec(db).await.unwrap();
                page.goto(&format!("{}/households/persistence-fixture/people/73001/health_events/{}?locale=en&before_dose={}", journey.origin, episode.id, ids[0]), None).await.unwrap();
                expect(options.clone()).to_have_count(1).await.unwrap();
                assert_eq!(options.first().get_attribute("value").await.unwrap(), Some(ids[1].to_string()));
            })
        },
    )
    .await;
}

async fn verify_dose_links_after_rejected_update(page: &Page, origin: &str, path: &str) {
    page.goto(&format!("{origin}{path}?locale=en"), None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Add update"))
        .click(None)
        .await
        .unwrap();
    let dialog = page.locator("#add-entry-dialog");
    dialog
        .get_by_label("Date", true)
        .fill("2099-12-31", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Summary or title", true)
        .fill("Future note", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Notes", true)
        .fill("Private draft", None)
        .await
        .unwrap();
    dialog
        .get_by_role(AriaRole::Button, named("Save"))
        .click(None)
        .await
        .unwrap();
    expect(dialog.locator("[role=alert]"))
        .to_be_visible()
        .await
        .unwrap();
    expect(dialog.get_by_label("Notes", true))
        .to_have_value("Private draft")
        .await
        .unwrap();
    dialog
        .get_by_role(AriaRole::Button, named("Cancel"))
        .click(None)
        .await
        .unwrap();
    let picker = page.locator("section[aria-labelledby='link-dose-heading']");
    let other = picker.get_by_role(AriaRole::Link, named("Other dates"));
    for link in [
        other.clone(),
        picker.get_by_role(AriaRole::Link, named("Older doses")),
    ] {
        let href = link.get_attribute("href").await.unwrap().unwrap();
        assert!(href.starts_with(&format!("{path}?locale=en")));
        assert!(href.ends_with("#link-dose-heading") && !href.contains("Private"));
    }
    other.press("Enter", None).await.unwrap();
    picker
        .get_by_role(AriaRole::Link, named("Episode dates"))
        .press("Enter", None)
        .await
        .unwrap();
    expect(picker.get_by_role(AriaRole::Link, named("Older doses")))
        .to_be_visible()
        .await
        .unwrap();
}

async fn capture_med2_matrix(page: &Page, name: &str) {
    expect(page.locator("body[data-navigation-ready]"))
        .to_be_visible()
        .await
        .unwrap();
    let directory = Path::new(MED2_SCREENSHOT_DIR);
    std::fs::create_dir_all(directory).unwrap();
    for theme in ["light", "dark"] {
        harness::device_appearance(page, theme).await;
        for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
            page.set_viewport_size(Viewport { width, height })
                .await
                .unwrap();
            let overflow = page
                .evaluate::<bool>(
                    "() => document.documentElement.scrollWidth > innerWidth",
                    None::<()>,
                )
                .await
                .unwrap();
            assert!(!overflow, "horizontal overflow on {name}-{size}-{theme}");
            let consultation = name == "condition-form" && size == "mobile";
            if consultation {
                let source = page.locator("#condition-diagnostic-source");
                source.focus().await.unwrap();
                let visible = page.evaluate::<bool>(
                    "() => { const source = document.activeElement; source.scrollIntoView({block:'center'}); const rect = source.getBoundingClientRect(); return source.id === 'condition-diagnostic-source' && document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2) === source; }",
                    None::<()>,
                ).await.unwrap();
                assert!(visible, "The focused diagnostic source must be unobscured");
            }
            let form_actions = matches!(name, "condition-actions" | "episode-update-form");
            if form_actions {
                let save = page.get_by_role(AriaRole::Button, named("Save"));
                let cancel = page.get_by_role(AriaRole::Link, named("Cancel"));
                page.get_by_label("Notes", true)
                    .press("Tab", None)
                    .await
                    .unwrap();
                expect(save.clone()).to_be_focused().await.unwrap();
                save.press("Tab", None).await.unwrap();
                expect(cancel).to_be_focused().await.unwrap();
                if size == "mobile" {
                    page.screenshot_to_file(
                        &directory.join(format!("{name}-keyboard-{size}-{theme}.png")),
                        ScreenshotOptions::builder()
                            .animations(Animations::Disabled)
                            .build(),
                    )
                    .await
                    .unwrap();
                }
                page.evaluate::<bool>(
                    "() => { document.activeElement.scrollIntoView({block: 'center'}); return true; }",
                    None::<()>,
                )
                .await
                .unwrap();
            }
            page.screenshot_to_file(
                &directory.join(format!("{name}-{size}-{theme}.png")),
                ScreenshotOptions::builder()
                    .animations(Animations::Disabled)
                    .full_page(!consultation && !form_actions && !name.ends_with("-dialog"))
                    .build(),
            )
            .await
            .unwrap();
        }
    }
    harness::device_appearance(page, "light").await;
    page.set_viewport_size(Viewport {
        width: 1440,
        height: 1000,
    })
    .await
    .unwrap();
}

async fn sign_in_household_member(page: &Page, origin: &str, email: &str) {
    page.context().unwrap().clear_cookies(None).await.unwrap();
    page.goto(&format!("{origin}/login"), None).await.unwrap();
    page.get_by_label("Email address", true)
        .fill(email, None)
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
    page.get_by_role(
        AriaRole::Button,
        named("Open household: Synthetic household"),
    )
    .click(None)
    .await
    .unwrap();
    expect(page.locator("header [data-app-profile]:visible"))
        .to_be_visible()
        .await
        .unwrap();
}

async fn seed_med2_fixtures(db: &DatabaseConnection) -> Med2Seed {
    let now = chrono::Utc::now().naive_utc();
    let recorder_person = people::ActiveModel {
        name: Set("Synthetic recorder".into()),
        date_of_birth: Set(NaiveDate::from_ymd_opt(1990, 2, 3)),
        person_type: Set(0),
        has_capacity: Set(true),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();

    let recorder_account = accounts::ActiveModel {
        person_id: Set(recorder_person.id),
        email: Set("recorder@example.test".into()),
        status: Set(2),
        created_at: Set(now.and_utc()),
        updated_at: Set(now.and_utc()),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();
    fixtures::seed_native_password(db, recorder_account.id).await;
    identity_onboarding::Entity::insert(identity_onboarding::ActiveModel {
        account_id: Set(recorder_account.id),
        completed_at: Set(Some(chrono::Utc::now().fixed_offset())),
    })
    .exec(db)
    .await
    .unwrap();

    household_memberships::ActiveModel {
        household_id: Set(72001),
        person_id: Set(recorder_person.id),
        role: Set("member".into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();

    let prn_med = medications::ActiveModel {
        household_id: Set(72001),
        location_id: Set(79001),
        name: Set(Some("Synthetic PRN relief".into())),
        current_supply: Set(Some(Decimal::new(10, 0))),
        dose_amount: Set(Some(2.0)),
        dose_unit: Set(Some("tablet".into())),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();

    let prn_pm = person_medications::ActiveModel {
        household_id: Set(72001),
        person_id: Set(73001),
        medication_id: Set(prn_med.id),
        administration_kind: Set(1),
        dose_amount: Set(Some(Decimal::new(2, 0))),
        dose_unit: Set(Some("tablet".into())),
        portable_id: Set("med2-prn-pm".into()),
        position: Set(1),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();

    let taken_at_one = NaiveDate::from_ymd_opt(2026, 7, 10)
        .unwrap()
        .and_hms_opt(19, 30, 0)
        .unwrap();
    let take_one = medication_takes::ActiveModel {
        household_id: Set(72001),
        person_medication_id: Set(Some(prn_pm.id)),
        taken_from_medication_id: Set(Some(prn_med.id)),
        dose_amount: Set(Some(Decimal::new(2, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(taken_at_one)),
        portable_id: Set("med2-prn-take-1".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();

    let taken_at_two = NaiveDate::from_ymd_opt(2026, 7, 11)
        .unwrap()
        .and_hms_opt(8, 15, 0)
        .unwrap();
    let take_two = medication_takes::ActiveModel {
        household_id: Set(72001),
        person_medication_id: Set(Some(prn_pm.id)),
        taken_from_medication_id: Set(Some(prn_med.id)),
        dose_amount: Set(Some(Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(taken_at_two)),
        portable_id: Set("med2-prn-take-2".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();

    let legacy_event = health_events::ActiveModel {
        household_id: Set(72001),
        person_id: Set(73001),
        portable_id: Set("med2-legacy-episode".into()),
        event_kind: Set(0),
        title: Set("Legacy spring flu".into()),
        started_on: Set(NaiveDate::from_ymd_opt(2026, 4, 2).unwrap()),
        ended_on: Set(Some(NaiveDate::from_ymd_opt(2026, 4, 5).unwrap())),
        started_time: Set(None),
        ended_time: Set(None),
        time_zone: Set(None),
        tags: Set(json!(["seasonal"])),
        notes: Set(Some("Date-only legacy episode".into())),
        medical_help_sought: Set(false),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();

    let prior_event = health_events::ActiveModel {
        household_id: Set(72001),
        person_id: Set(73001),
        portable_id: Set("med2-prior-episode".into()),
        event_kind: Set(0),
        title: Set("Prior respiratory episode".into()),
        started_on: Set(NaiveDate::from_ymd_opt(2026, 3, 1).unwrap()),
        ended_on: Set(Some(NaiveDate::from_ymd_opt(2026, 3, 6).unwrap())),
        started_time: Set(None),
        ended_time: Set(None),
        time_zone: Set(None),
        tags: Set(json!(["respiratory"])),
        medical_help_sought: Set(false),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();

    Med2Seed {
        legacy_event_id: legacy_event.id,
        prior_event_id: prior_event.id,
        prn_medication_id: prn_med.id,
        first_prn_take_id: take_one.id,
        second_prn_take_id: take_two.id,
    }
}

async fn cancel_condition_delete(page: &Page, action_name: &str) {
    let main = page.locator("main");
    let delete = main.get_by_role(AriaRole::Button, named(action_name));
    delete.press("Enter", None).await.unwrap();
    let dialog = main.get_by_role(AriaRole::Dialog, None);
    expect(dialog.clone())
        .to_contain_text("Mild persistent asthma")
        .await
        .unwrap();
    expect(dialog.get_by_role(AriaRole::Button, named("Cancel")))
        .to_be_focused()
        .await
        .unwrap();
    page.keyboard().press("Escape", None).await.unwrap();
    expect(dialog).to_be_hidden().await.unwrap();
    expect(delete).to_be_focused().await.unwrap();
}

async fn capture_episode_delete_dialog(
    page: &Page,
    opener_selector: &str,
    record_name: &str,
    screenshot_name: &str,
) {
    let main = page.locator("main");
    let opener = main.locator(opener_selector);
    let dialog = main.get_by_role(AriaRole::Dialog, None);
    opener.press("Enter", None).await.unwrap();
    expect(dialog.clone())
        .to_contain_text(record_name)
        .await
        .unwrap();
    let cancel = dialog.get_by_role(AriaRole::Button, named("Cancel"));
    expect(cancel.clone()).to_be_focused().await.unwrap();
    capture_med2_matrix(page, screenshot_name).await;
    page.keyboard().press("Escape", None).await.unwrap();
    expect(dialog.clone()).to_be_hidden().await.unwrap();
    expect(opener.clone()).to_be_focused().await.unwrap();

    opener.press("Enter", None).await.unwrap();
    cancel.press("Enter", None).await.unwrap();
    expect(dialog).to_be_hidden().await.unwrap();
    expect(opener).to_be_focused().await.unwrap();
}

async fn create_condition_and_episodes(page: &Page, origin: &str, seed: &Med2Seed) -> String {
    let history = format!("{origin}/households/persistence-fixture/people/73001/health_events");
    page.goto(&format!("{history}?locale=en"), None)
        .await
        .unwrap();

    // Legacy date-only episode must not render invented 00:00 times on index or show.
    let legacy_card = page.locator("main article:has-text('Legacy spring flu')");
    expect(legacy_card.clone()).to_be_visible().await.unwrap();
    expect(legacy_card)
        .not()
        .to_contain_text("00:00")
        .await
        .unwrap();

    page.goto(
        &format!("{history}/{}?locale=en", seed.legacy_event_id),
        None,
    )
    .await
    .unwrap();
    expect(page.locator("main"))
        .to_contain_text("Legacy spring flu")
        .await
        .unwrap();
    expect(page.locator("main"))
        .not()
        .to_contain_text("00:00")
        .await
        .unwrap();

    // Create a long-term Condition via UI navigation.
    page.get_by_role(AriaRole::Link, named("Conditions"))
        .click(None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Link, named("Record condition"))
        .press("Enter", None)
        .await
        .unwrap();
    expect(page.locator("#condition-provenance"))
        .to_have_value("")
        .await
        .unwrap();
    page.get_by_label("Condition name", true)
        .fill("Mild persistent asthma", None)
        .await
        .unwrap();
    page.get_by_label("Status", true)
        .select_option("active", None)
        .await
        .unwrap();
    page.get_by_label("Certainty", true)
        .select_option("confirmed", None)
        .await
        .unwrap();
    page.get_by_label("Diagnostic source", true)
        .select_option("consultation", None)
        .await
        .unwrap();
    page.get_by_label("Consultation date (optional)", true)
        .fill("2024-02-01", None)
        .await
        .unwrap();
    page.get_by_label("Service type (optional)", true)
        .fill("Respiratory clinic", None)
        .await
        .unwrap();
    page.get_by_label("Source", true)
        .select_option("clinician_documented", None)
        .await
        .unwrap();
    page.get_by_label("Start date (optional)", true)
        .fill("2024-01-15", None)
        .await
        .unwrap();
    page.get_by_label("Clinician (optional)", true)
        .fill("Dr Patel", None)
        .await
        .unwrap();
    page.get_by_label("Practice or clinic (optional)", true)
        .fill("Harbour Clinic", None)
        .await
        .unwrap();
    assert_no_violations(&[audit(page, "condition-provenance-form").await]);
    capture_med2_matrix(page, "condition-form").await;
    capture_med2_matrix(page, "condition-actions").await;
    page.get_by_label("Notes", true)
        .fill("Long-term baseline asthma.", None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Save"))
        .click(None)
        .await
        .unwrap();
    expect(page.locator("main"))
        .to_contain_text("Mild persistent asthma")
        .await
        .unwrap();
    expect(page.locator("main"))
        .to_contain_text("Respiratory clinic")
        .await
        .unwrap();
    expect(page.locator("main"))
        .to_contain_text("2024-02-01")
        .await
        .unwrap();
    assert_no_violations(&[audit(page, "med2-conditions-index").await]);
    capture_med2_matrix(page, "conditions-index").await;
    let main = page.locator("main");
    cancel_condition_delete(page, "Delete Mild persistent asthma").await;
    let condition = main.get_by_role(AriaRole::Link, named("Mild persistent asthma"));
    let detail_href = condition.get_attribute("href").await.unwrap().unwrap();
    expect(main.locator(format!("a[href='{detail_href}']")))
        .to_have_count(1)
        .await
        .unwrap();
    condition.press("Enter", None).await.unwrap();
    expect(main.get_by_role(AriaRole::Heading, named("Mild persistent asthma")))
        .to_be_visible()
        .await
        .unwrap();
    capture_med2_matrix(page, "condition-detail").await;
    cancel_condition_delete(page, "Delete").await;
    page.get_by_role(AriaRole::Navigation, named("Breadcrumb"))
        .get_by_role(AriaRole::Link, named("Conditions"))
        .press("Enter", None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Link, named("Record condition"))
        .click(None)
        .await
        .unwrap();
    page.get_by_label("Condition name", true)
        .fill("Seasonal allergies", None)
        .await
        .unwrap();
    page.get_by_label("Certainty", true)
        .select_option("confirmed", None)
        .await
        .unwrap();
    page.get_by_label("Source", true)
        .select_option("carer_reported", None)
        .await
        .unwrap();
    page.get_by_label("Diagnostic source", true)
        .select_option("unknown", None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Save"))
        .click(None)
        .await
        .unwrap();
    expect(page.locator("main"))
        .to_contain_text("Diagnostic source · Unknown")
        .await
        .unwrap();

    // Quick-start suspected side effect linked to medication 80001 for medicine search.
    page.goto(
        &format!("{history}/new?event_kind=suspected_side_effect&locale=en"),
        None,
    )
    .await
    .unwrap();
    page.get_by_label("Title", true)
        .fill("Evening tablet nausea", None)
        .await
        .unwrap();
    page.get_by_label("Start date", true)
        .fill("2026-07-08", None)
        .await
        .unwrap();
    page.locator("input[name='medication_80001']")
        .check(None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Save"))
        .click(None)
        .await
        .unwrap();

    // Quick-start episode with optional metadata.
    page.goto(&format!("{history}/new?event_kind=illness&locale=en"), None)
        .await
        .unwrap();
    page.get_by_label("Title", true)
        .fill("July chest infection", None)
        .await
        .unwrap();
    page.get_by_label("Start date", true)
        .fill("2026-07-10", None)
        .await
        .unwrap();
    page.get_by_label("Start time (optional)", true)
        .fill("08:30", None)
        .await
        .unwrap();
    page.get_by_label("Severity", true)
        .select_option("moderate", None)
        .await
        .unwrap();
    page.get_by_label("Recorded by", true)
        .select_option("patient", None)
        .await
        .unwrap();
    page.get_by_label("Clinician (optional)", true)
        .fill("Dr Khan", None)
        .await
        .unwrap();
    page.get_by_label("Practice or clinic (optional)", true)
        .fill("Bay Medical Centre", None)
        .await
        .unwrap();
    page.get_by_label("Tags (comma-separated)", true)
        .fill("cough, fever", None)
        .await
        .unwrap();
    page.get_by_label("Notes", true)
        .fill("Persistent chesty cough", None)
        .await
        .unwrap();
    page.get_by_label("Action taken", true)
        .fill("Rest and fluids", None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Save"))
        .click(None)
        .await
        .unwrap();

    let episode_card = page.locator("main article:has-text('July chest infection')");
    episode_card
        .get_by_role(
            AriaRole::Link,
            named("July chest infection Ongoing since 10 July 2026"),
        )
        .click(None)
        .await
        .unwrap();
    page.url()
}

async fn populate_and_verify_timeline(page: &Page, seed: &Med2Seed) {
    // AI summary must be hidden when consent / feature disabled.
    expect(page.locator("[data-ai-summary-banner]"))
        .to_have_count(0)
        .await
        .unwrap();

    // Open "+ Add update" with keyboard Enter, close with Escape, then reopen to submit.
    let add_btn = page.get_by_role(AriaRole::Button, named("Add update"));
    add_btn.focus().await.unwrap();
    page.keyboard().press("Enter", None).await.unwrap();
    let dialog = page.locator("#add-entry-dialog");
    expect(dialog.clone()).to_be_visible().await.unwrap();
    page.keyboard().press("Escape", None).await.unwrap();
    expect(dialog.clone()).to_be_hidden().await.unwrap();

    // 1. Observation at 09:15 on 2026-07-10.
    add_btn.click(None).await.unwrap();
    dialog
        .get_by_label("Update type", true)
        .select_option("observation", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Date", true)
        .fill("2026-07-10", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Time (optional)", true)
        .fill("09:15", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Summary or title", true)
        .fill("Morning fever check", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Measurement (e.g. Temperature)", true)
        .fill("Temperature", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Value", true)
        .fill("38.4", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Unit", true)
        .fill("°C", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Measurement source", true)
        .select_option("manual", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Notes", true)
        .fill("Felt hot and shivery.", None)
        .await
        .unwrap();
    dialog
        .get_by_role(AriaRole::Button, named("Save"))
        .click(None)
        .await
        .unwrap();

    // 2. Date-only patient note on 2026-07-10 (no invented 00:00).
    page.get_by_role(AriaRole::Button, named("Add update"))
        .click(None)
        .await
        .unwrap();
    dialog
        .get_by_label("Update type", true)
        .select_option("note", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Date", true)
        .fill("2026-07-10", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Time (optional)", true)
        .fill("", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Summary or title", true)
        .fill("Midday patient note", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Notes", true)
        .fill("Drinking plenty of water.", None)
        .await
        .unwrap();
    dialog
        .get_by_role(AriaRole::Button, named("Save"))
        .click(None)
        .await
        .unwrap();

    // 3. Care contact at 14:30 on 2026-07-10.
    page.get_by_role(AriaRole::Button, named("Add update"))
        .click(None)
        .await
        .unwrap();
    dialog
        .get_by_label("Update type", true)
        .select_option("care_contact", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Date", true)
        .fill("2026-07-10", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Time (optional)", true)
        .fill("14:30", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Contact type", true)
        .select_option("gp_visit", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Care action", true)
        .select_option("gp_contact", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Clinician", true)
        .fill("Dr Khan", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Practice or clinic", true)
        .fill("Bay Medical Centre", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Outcome or action taken", true)
        .fill("Advised rest and inhalers", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Notes", true)
        .fill("Chest sounded clear.", None)
        .await
        .unwrap();
    dialog
        .get_by_role(AriaRole::Button, named("Save"))
        .click(None)
        .await
        .unwrap();

    // Link eligible as-needed MedicationTake (first PRN take).
    let dose_section = page.locator("section[aria-labelledby='link-dose-heading']");
    dose_section
        .locator("select[name=medication_take_id]")
        .select_option(seed.first_prn_take_id.to_string(), None)
        .await
        .unwrap();
    dose_section
        .get_by_label("Reason (optional)", true)
        .fill("For chest discomfort", None)
        .await
        .unwrap();
    dose_section
        .get_by_role(AriaRole::Button, named("Link as-needed dose"))
        .click(None)
        .await
        .unwrap();

    // Link prior episode & long-term condition.
    let rel_section = page.locator("section[aria-labelledby='related-episodes-heading']");
    rel_section
        .locator("select[name=related_health_event_id]")
        .select_option(seed.prior_event_id.to_string(), None)
        .await
        .unwrap();
    rel_section
        .locator("select[name=relation_kind]")
        .select_option("previous_episode", None)
        .await
        .unwrap();
    rel_section
        .get_by_role(AriaRole::Button, named("Link related episode"))
        .click(None)
        .await
        .unwrap();
    expect(rel_section)
        .to_contain_text("Prior respiratory episode")
        .await
        .unwrap();

    let cond_section = page.locator("section[aria-labelledby='linked-conditions-heading']");
    cond_section
        .get_by_role(AriaRole::Button, named("Link condition"))
        .click(None)
        .await
        .unwrap();
    expect(cond_section.get_by_role(AriaRole::Link, named("Mild persistent asthma")))
        .to_be_visible()
        .await
        .unwrap();
    cond_section
        .get_by_role(AriaRole::Button, named("Link condition"))
        .click(None)
        .await
        .unwrap();
    for title in ["Mild persistent asthma", "Seasonal allergies"] {
        expect(cond_section.get_by_role(AriaRole::Link, named(title)))
            .to_be_visible()
            .await
            .unwrap();
    }

    // Verify deterministic timeline order (occurred_on DESC, occurred_time DESC NULLS FIRST)
    // & distinguishable entries without invented 00:00.
    let timeline_items = page.locator("#episode-timeline > div > ol > li");
    expect(timeline_items).to_have_count(5).await.unwrap();
    let item_texts = page
        .evaluate::<Vec<String>>(
            "() => [...document.querySelectorAll('#episode-timeline > div > ol > li')].map(e => e.innerText)",
            None::<()>,
        )
        .await
        .unwrap();
    assert!(
        item_texts[0].contains("Note")
            && item_texts[0].contains("Midday patient note")
            && !item_texts[0].contains("00:00"),
        "expected untimed same-day note first without 00:00: {:?}",
        item_texts
    );
    assert!(
        item_texts[1].contains("Linked as-needed dose")
            && item_texts[1].contains("20:30 Europe/London"),
        "expected linked dose at 20:30 in the household zone second: {:?}",
        item_texts
    );
    assert!(
        item_texts[2].contains("Care visit or contact")
            && item_texts[2].contains("GP contact")
            && item_texts[2].contains("Advised rest and inhalers")
            && item_texts[2].contains("14:30")
            && item_texts[2].contains("Dr Khan · Bay Medical Centre"),
        "expected care contact at 14:30 third: {:?}",
        item_texts
    );
    assert!(
        item_texts[3].contains("Symptom or measurement")
            && item_texts[3].contains("09:15")
            && item_texts[3].contains("38.4 °C"),
        "expected observation at 09:15 fourth: {:?}",
        item_texts
    );
    assert!(
        item_texts[4].contains("Episode started") && item_texts[4].contains("08:30"),
        "expected episode onset fifth: {:?}",
        item_texts
    );

    assert_no_violations(&[audit(page, "med2-episode-show").await]);
    capture_med2_matrix(page, "episode-timeline").await;
    capture_episode_delete_dialog(
        page,
        r#"button[aria-label^="Delete update Morning fever check"]"#,
        "Morning fever check",
        "episode-entry-delete-dialog",
    )
    .await;
    let detail = page.url();
    let path = detail.split('?').next().unwrap();
    page.goto(&format!("{path}?locale=es"), None).await.unwrap();
    expect(
        page.locator("#episode-timeline")
            .get_by_text("GP contact", true),
    )
    .to_be_visible()
    .await
    .unwrap();
    page.goto(&detail, None).await.unwrap();
}

async fn verify_search_filters_and_closure(
    page: &Page,
    admin: &DatabaseConnection,
    origin: &str,
    episode_url: &str,
    seed: &Med2Seed,
) {
    let history =
        format!("{origin}/households/persistence-fixture/people/73001/health_events?locale=en");
    let legacy = format!(
        "{origin}/households/persistence-fixture/people/73001/health_events/{}?locale=en",
        seed.legacy_event_id
    );
    page.goto(&legacy, None).await.unwrap();
    capture_episode_delete_dialog(
        page,
        r#"button[aria-label="Delete Legacy spring flu"]"#,
        "Legacy spring flu",
        "episode-detail-delete-dialog",
    )
    .await;

    page.goto(&history, None).await.unwrap();
    assert_no_violations(&[audit(page, "med2-episode-index").await]);
    capture_med2_matrix(page, "episodes-index").await;
    capture_episode_delete_dialog(
        page,
        r#"button[aria-label^="Delete Legacy spring flu ·"]"#,
        "Legacy spring flu",
        "episode-index-delete-dialog",
    )
    .await;

    let search = page.locator("input[type=search][data-health-search]");
    let status = page.locator("[data-health-status]");
    let visible = page.locator("main article:visible");
    expect(visible.clone()).to_have_count(4).await.unwrap();

    for (query, expected_title) in [
        ("July chest", "July chest infection"),
        ("shivery", "July chest infection"),
        ("fluids", "July chest infection"),
        ("Synthetic tablets", "Evening tablet nausea"),
        ("fever", "July chest infection"),
        ("Dr Khan", "July chest infection"),
        ("Bay Medical", "July chest infection"),
    ] {
        search.fill(query, None).await.unwrap();
        expect(visible.clone()).to_have_count(1).await.unwrap();
        expect(visible.clone())
            .to_contain_text(expected_title)
            .await
            .unwrap();
    }

    page.locator("[data-health-clear]")
        .press("Enter", None)
        .await
        .unwrap();
    expect(visible.clone()).to_have_count(4).await.unwrap();
    status.select_option("ongoing", None).await.unwrap();
    expect(visible.clone()).to_have_count(2).await.unwrap();
    status.select_option("ended", None).await.unwrap();
    expect(visible.clone()).to_have_count(2).await.unwrap();

    // Manually close July chest infection via "End episode".
    page.goto(episode_url, None).await.unwrap();
    let end = page.get_by_role(AriaRole::Button, named("End episode"));
    let close_dialog = page.locator("#close-episode-dialog");
    end.press("Enter", None).await.unwrap();
    expect(close_dialog.clone()).to_be_visible().await.unwrap();
    close_dialog
        .get_by_role(AriaRole::Button, named("Cancel"))
        .press("Escape", None)
        .await
        .unwrap();
    expect(close_dialog.clone())
        .not()
        .to_be_visible()
        .await
        .unwrap();
    expect(end.clone()).to_be_focused().await.unwrap();
    end.press("Enter", None).await.unwrap();
    close_dialog
        .get_by_role(AriaRole::Button, named("Cancel"))
        .press("Enter", None)
        .await
        .unwrap();
    expect(close_dialog.clone())
        .not()
        .to_be_visible()
        .await
        .unwrap();
    expect(end.clone()).to_be_focused().await.unwrap();
    end.press("Enter", None).await.unwrap();
    capture_med2_matrix(page, "episode-close-dialog").await;
    close_dialog
        .get_by_label("End date", true)
        .fill("2026-07-12", None)
        .await
        .unwrap();
    close_dialog
        .get_by_label("End time (optional)", true)
        .fill("18:00", None)
        .await
        .unwrap();
    close_dialog
        .get_by_role(AriaRole::Button, named("Save"))
        .click(None)
        .await
        .unwrap();
    expect(page.locator("header.shell-page-heading"))
        .to_contain_text("Ended")
        .await
        .unwrap();
    expect(page.get_by_role(AriaRole::Button, named("End episode")))
        .to_have_count(0)
        .await
        .unwrap();

    // Linked condition stays active/visible and MedicationTake + stock are untouched.
    expect(page.locator("section[aria-labelledby='linked-conditions-heading']"))
        .to_contain_text("Mild persistent asthma")
        .await
        .unwrap();
    page.goto(
        &format!("{origin}/households/persistence-fixture/people/73001/conditions?locale=en"),
        None,
    )
    .await
    .unwrap();
    expect(page.locator("main"))
        .to_contain_text("Active")
        .await
        .unwrap();

    let take = medication_takes::Entity::find_by_id(seed.first_prn_take_id)
        .one(admin)
        .await
        .unwrap()
        .unwrap();
    assert!(take.taken_at.is_some());
    let med = medications::Entity::find_by_id(seed.prn_medication_id)
        .one(admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(med.current_supply, Some(Decimal::new(10, 0)));
}

async fn verify_record_vs_manage_permissions(
    page: &Page,
    admin: &DatabaseConnection,
    origin: &str,
    episode_url: &str,
    seed: &Med2Seed,
) {
    // Sign in as Record-only member.
    sign_in_household_member(page, origin, "recorder@example.test").await;
    page.goto(episode_url, None).await.unwrap();

    // Manage-only controls must not be visible.
    for hidden_label in [
        "Edit",
        "Delete",
        "End episode",
        "Unlink dose",
        "Unlink condition",
        "Unlink related episode",
        "Link condition",
        "Link related episode",
    ] {
        expect(page.get_by_role(AriaRole::Button, named(hidden_label)))
            .to_have_count(0)
            .await
            .unwrap();
        expect(page.get_by_role(AriaRole::Link, named(hidden_label)))
            .to_have_count(0)
            .await
            .unwrap();
    }
    expect(page.locator("a[href*='/entries/'][href$='/edit']"))
        .to_have_count(0)
        .await
        .unwrap();
    expect(page.locator("button[data-dialog-open^='entry-delete-']"))
        .to_have_count(0)
        .await
        .unwrap();

    // Record user CAN add a timeline update and link an eligible PRN take.
    page.get_by_role(AriaRole::Button, named("Add update"))
        .click(None)
        .await
        .unwrap();
    let dialog = page.locator("#add-entry-dialog");
    dialog
        .get_by_label("Date", true)
        .fill("2026-07-11", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Summary or title", true)
        .fill("Recorder follow-up note", None)
        .await
        .unwrap();
    dialog
        .get_by_label("Notes", true)
        .fill("Recorded by carer.", None)
        .await
        .unwrap();
    dialog
        .get_by_role(AriaRole::Button, named("Save"))
        .click(None)
        .await
        .unwrap();
    expect(page.locator("#episode-timeline"))
        .to_contain_text("Recorder follow-up note")
        .await
        .unwrap();

    let dose_section = page.locator("section[aria-labelledby='link-dose-heading']");
    dose_section
        .locator("select[name=medication_take_id]")
        .select_option(seed.second_prn_take_id.to_string(), None)
        .await
        .unwrap();
    dose_section
        .get_by_role(AriaRole::Button, named("Link as-needed dose"))
        .click(None)
        .await
        .unwrap();
    expect(page.locator("#episode-timeline"))
        .to_contain_text("1 tablet")
        .await
        .unwrap();

    // Record user cannot see Record condition button and receives 403 on Manage-only POSTs.
    let base_ep = episode_url.split('?').next().unwrap();
    let token = page
        .evaluate::<String>(
            "() => document.querySelector('input[name=authenticity_token]')?.value || ''",
            None::<()>,
        )
        .await
        .unwrap();
    let etag = page
        .evaluate::<String>(
            "() => document.querySelector(\"form[action$='/dose_links'] input[name=etag]\")?.value || ''",
            None::<()>,
        )
        .await
        .unwrap();
    let close_status = page
        .evaluate::<u16>(
            &format!(
                "async () => (await fetch('{base_ep}/close', {{method:'POST', headers:{{'Content-Type':'application/x-www-form-urlencoded'}}, body:new URLSearchParams({{authenticity_token:'{token}', etag:'{etag}', ended_on:'2026-07-12'}})}})).status"
            ),
            None::<()>,
        )
        .await
        .unwrap();
    assert_eq!(close_status, 403);

    page.goto(
        &format!("{origin}/households/persistence-fixture/people/73001/conditions?locale=en"),
        None,
    )
    .await
    .unwrap();
    expect(page.get_by_role(AriaRole::Link, named("Record condition")))
        .to_have_count(0)
        .await
        .unwrap();

    // Sign back in as Manage user, edit + delete Recorder's entry, unlink dose, verify audit versions.
    sign_in_household_member(page, origin, "persistence@example.test").await;
    page.goto(episode_url, None).await.unwrap();
    page.locator("a[aria-label^=\"Edit update Recorder follow-up note\"]")
        .click(None)
        .await
        .unwrap();
    capture_med2_matrix(page, "episode-update-form").await;
    page.get_by_label("Summary or title", true)
        .fill("Edited follow-up note", None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Save"))
        .click(None)
        .await
        .unwrap();
    expect(page.locator("#episode-timeline"))
        .to_contain_text("Edited follow-up note")
        .await
        .unwrap();

    page.locator("button[aria-label^=\"Delete update Edited follow-up note\"]")
        .click(None)
        .await
        .unwrap();
    page.locator(".modal[open] button[type=submit]")
        .click(None)
        .await
        .unwrap();
    expect(page.locator("#episode-timeline"))
        .not()
        .to_contain_text("Edited follow-up note")
        .await
        .unwrap();

    // Unlink second dose link via Manage user.
    page.locator("form[action*='/dose_links/'][action$='/delete'] button[type=submit]")
        .first()
        .click(None)
        .await
        .unwrap();

    let audit_rows = versions::Entity::find()
        .filter(versions::Column::HouseholdId.eq(72001))
        .filter(versions::Column::ItemType.is_in(["HealthEventEntry", "HealthEventDoseLink"]))
        .order_by_asc(versions::Column::Id)
        .all(admin)
        .await
        .unwrap();
    assert!(
        audit_rows
            .iter()
            .any(|v| v.item_type == "HealthEventEntry" && v.event == "update")
            && audit_rows
                .iter()
                .any(|v| v.item_type == "HealthEventEntry" && v.event == "destroy")
            && audit_rows
                .iter()
                .any(|v| v.item_type == "HealthEventDoseLink" && v.event == "destroy"),
        "expected audit versions for MED-2 manage operations"
    );
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn run_med2_ai_summary_enabled_journey() {
    let uri = template::owned_database_url();
    template::prepare(&uri, "browser_template", |admin| async move {
        fixtures::seed_core(&admin).await;
        fixtures::seed_oauth_clients(&admin).await;
        fixtures::seed_browser_rows(&admin).await;
    })
    .await;
    let db = OwnedDatabase::clone(&uri, "browser_template", "browser_", "browser_runtime_").await;

    let cited_ids: Arc<Mutex<(i64, i64)>> = Arc::new(Mutex::new((0, 0)));
    let cited_for_server = Arc::clone(&cited_ids);
    let mock_router = Router::new().route(
        "/v1/chat/completions",
        post(move || {
            let (entry_id, link_id) = *cited_for_server.lock().unwrap();
            let content = json!({
                "summary_text": "Factual summary: fever check recorded and as-needed tablet linked.",
                "source_entry_ids": [entry_id],
                "source_dose_link_ids": [link_id],
            })
            .to_string();
            async move {
                Json(json!({
                    "choices": [{"message": {"content": content}}]
                }))
            }
        }),
    );
    let mock_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mock_addr = mock_listener.local_addr().unwrap();
    let mock_task = tokio::spawn(async move {
        let _ = axum::serve(mock_listener, mock_router).await;
    });

    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let origin = format!("http://localhost:{port}");
    let mut command = Command::new(env!("CARGO_BIN_EXE_med-tracker"));
    command
        .args(["start", "--environment", "test"])
        .env("TZ", "UTC")
        .env("BINDING", "127.0.0.1")
        .env("PORT", port.to_string())
        .env("MEDTRACKER_PUBLIC_HOST", "http://localhost")
        .env("DATABASE_URL", &db.runtime_uri)
        .env("MEDTRACKER_SESSION_KEY", TEST_SESSION_KEY)
        .env("MEDTRACKER_COOKIE_SECURE", "false")
        .env("MEDTRACKER_AI_HEALTH_SUMMARIES_ENABLED", "true")
        .env("MEDTRACKER_AI_MEDICATION_HELP_ENABLED", "true")
        .env("MEDTRACKER_AI_MEDICATION_HELP_PROVIDER", "openai")
        .env("MEDTRACKER_AI_MEDICATION_HELP_MODEL", "gpt-4o-mini")
        .env("MEDTRACKER_AI_MEDICATION_HELP_API_KEY", "synthetic-key")
        .env(
            "MEDTRACKER_AI_MEDICATION_HELP_API_BASE_URL",
            format!("http://{mock_addr}/v1/"),
        )
        .env(
            "RAILS_SECRET_KEY_BASE",
            "synthetic-rails-secret-key-base-for-compatibility",
        )
        .env(
            "RAILS_OLD_SECRET_KEY_BASE",
            "synthetic-old-rails-secret-key-base",
        )
        .env(
            "AUTH_SESSION_SECRET",
            "synthetic-browser-occurrence-signing-key-32",
        )
        .env_remove("RUST_LOG")
        .env_remove("INVITE_ONLY")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let server = ChildGuard(command.spawn().expect("spawn ai summary server"));

    let run = async {
        // Enable ADR 0021 household consent & family_plus plan.
        let hh = households::Entity::find_by_id(72001)
            .one(&db.admin)
            .await
            .unwrap()
            .unwrap();
        let mut hh_active = hh.into_active_model();
        hh_active.subscription_plan = Set("family_plus".into());
        hh_active.ai_suggestions_enabled = Set(true);
        hh_active.update(&db.admin).await.unwrap();

        let now = chrono::Utc::now().naive_utc();
        let event = health_events::ActiveModel {
            household_id: Set(72001),
            person_id: Set(73001),
            portable_id: Set("med2-ai-ep".into()),
            event_kind: Set(0),
            title: Set("AI summary episode".into()),
            started_on: Set(NaiveDate::from_ymd_opt(2026, 7, 15).unwrap()),
            tags: Set(json!([])),
            medical_help_sought: Set(false),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(&db.admin)
        .await
        .unwrap();

        let entry = health_event_entries::ActiveModel {
            household_id: Set(72001),
            health_event_id: Set(event.id),
            person_id: Set(73001),
            portable_id: Set("med2-ai-entry".into()),
            entry_kind: Set(1),
            occurred_on: Set(NaiveDate::from_ymd_opt(2026, 7, 15).unwrap()),
            title: Set(Some("AI fever reading".into())),
            body: Set("Measured temperature 38.2 C".into()),
            tags: Set(json!([])),
            created_at: Set(now.and_utc().fixed_offset()),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(&db.admin)
        .await
        .unwrap();

        let prn_med = medications::ActiveModel {
            household_id: Set(72001),
            location_id: Set(79001),
            name: Set(Some("Synthetic AI PRN relief".into())),
            current_supply: Set(Some(Decimal::new(10, 0))),
            dose_amount: Set(Some(1.0)),
            dose_unit: Set(Some("tablet".into())),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(&db.admin)
        .await
        .unwrap();
        let prn_pm = person_medications::ActiveModel {
            household_id: Set(72001),
            person_id: Set(73001),
            medication_id: Set(prn_med.id),
            administration_kind: Set(1),
            dose_amount: Set(Some(Decimal::new(1, 0))),
            dose_unit: Set(Some("tablet".into())),
            portable_id: Set("med2-ai-prn".into()),
            position: Set(2),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(&db.admin)
        .await
        .unwrap();
        let take = medication_takes::ActiveModel {
            household_id: Set(72001),
            person_medication_id: Set(Some(prn_pm.id)),
            taken_from_medication_id: Set(Some(prn_med.id)),
            dose_amount: Set(Some(Decimal::new(1, 0))),
            dose_unit: Set(Some("tablet".into())),
            taken_at: Set(Some(now)),
            portable_id: Set("med2-ai-take".into()),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(&db.admin)
        .await
        .unwrap();
        let dose_link = health_event_dose_links::ActiveModel {
            household_id: Set(72001),
            health_event_id: Set(event.id),
            person_id: Set(73001),
            medication_take_id: Set(take.id),
            reason: Set(Some("Fever relief".into())),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(&db.admin)
        .await
        .unwrap();
        *cited_ids.lock().unwrap() = (entry.id, dose_link.id);

        let playwright = Playwright::launch().await.unwrap();
        let browser = playwright.chromium().launch().await.unwrap();
        let context = browser.new_context().await.unwrap();
        let page = context.new_page().await.unwrap();
        let request = context.request().await.unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Ok(resp) = request.get(&format!("{origin}/up"), None).await
                && resp.ok()
            {
                break;
            }
            assert!(Instant::now() < deadline, "AI summary server timed out");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }

        sign_in_household_member(&page, &origin, "persistence@example.test").await;
        page.goto(
            &format!(
                "{origin}/households/persistence-fixture/people/73001/health_events/{}?locale=en",
                event.id
            ),
            None,
        )
        .await
        .unwrap();
        let banner = page.locator("[data-ai-summary-banner]");
        expect(banner.clone()).to_be_visible().await.unwrap();
        expect(banner.clone())
            .to_contain_text("AI summary")
            .await
            .unwrap();
        banner
            .get_by_role(AriaRole::Button, named("Generate AI summary"))
            .click(None)
            .await
            .unwrap();
        expect(banner.clone())
            .to_contain_text("Factual summary: fever check recorded and as-needed tablet linked.")
            .await
            .unwrap();
        expect(banner.locator(format!("a[href='#entry-{}']", entry.id)))
            .to_be_visible()
            .await
            .unwrap();
        expect(banner.locator(format!("a[href='#dose-link-{}']", dose_link.id)))
            .to_be_visible()
            .await
            .unwrap();
        capture_med2_matrix(&page, "episode-ai-summary").await;
        let _ = context.close().await;
    };

    let result = tokio::time::timeout(
        Duration::from_secs(60),
        futures_util::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(run)),
    )
    .await;
    drop(server);
    mock_task.abort();
    db.close().await;
    match result {
        Ok(Ok(())) => {}
        Ok(Err(payload)) => std::panic::resume_unwind(payload),
        Err(_) => panic!("AI summary browser journey timed out"),
    }
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn med2_episode_timeline_conditions_and_search_journeys() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let seed = seed_med2_fixtures(&journey.admin).await;
                harness::sign_in(journey).await;
                let page = &journey.page;
                let episode_url = create_condition_and_episodes(page, &journey.origin, &seed).await;
                populate_and_verify_timeline(page, &seed).await;
                verify_search_filters_and_closure(
                    page,
                    &journey.admin,
                    &journey.origin,
                    &episode_url,
                    &seed,
                )
                .await;
                let audit_rows = versions::Entity::find()
                    .filter(versions::Column::HouseholdId.eq(72001))
                    .filter(versions::Column::ItemType.eq("Condition"))
                    .all(&journey.admin)
                    .await
                    .unwrap();
                assert!(
                    audit_rows.iter().any(|v| v.event == "create"),
                    "expected Condition create audit version"
                );
            })
        },
    )
    .await;

    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let seed = seed_med2_fixtures(&journey.admin).await;
                harness::sign_in(journey).await;
                let history = format!(
                    "{}/households/persistence-fixture/people/73001/health_events",
                    journey.origin
                );
                record_illness(
                    &journey.page,
                    &history,
                    "Open episode for recording",
                    "2026-07-10",
                )
                .await;
                let path = journey
                    .page
                    .get_by_role(
                        AriaRole::Link,
                        named("Open episode for recording Ongoing since 10 July 2026"),
                    )
                    .get_attribute("href")
                    .await
                    .unwrap()
                    .unwrap();
                let episode_url = format!("{}{path}", journey.origin);
                verify_record_vs_manage_permissions(
                    &journey.page,
                    &journey.admin,
                    &journey.origin,
                    &episode_url,
                    &seed,
                )
                .await;
            })
        },
    )
    .await;

    run_med2_ai_summary_enabled_journey().await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn standalone_vital_measurements_browser_journey() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let health = format!(
                    "{}/households/persistence-fixture/people/73001/health?locale=en",
                    journey.origin,
                );
                page.goto(&health, None).await.unwrap();
                open_measurements_overview(page).await;
                expect(page.locator("main"))
                    .to_contain_text("Synthetic adult")
                    .await
                    .unwrap();

                record_temperature_in_browser(page).await;
                page.goto(&health, None).await.unwrap();
                open_measurements_overview(page).await;
                page.get_by_role(AriaRole::Link, named("Temperature"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                assert_vital_history_context(page).await;
                expect(page.locator("main"))
                    .to_contain_text("37.8 °C")
                    .await
                    .unwrap();
                capture_vital_measurements(page, "med3-standalone-temperature-history").await;
                page.go_back(None).await.unwrap();

                record_blood_pressure_in_browser(journey).await;
                page.goto(&health, None).await.unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Measurements")))
                    .to_be_visible()
                    .await
                    .unwrap();
                let measurements = page.get_by_role(AriaRole::Link, named("Measurements"));
                expect(measurements.clone())
                    .to_contain_text("127/83 mmHg")
                    .await
                    .unwrap();
                expect(measurements).to_contain_text("37.8").await.unwrap();
                capture_vital_measurements(page, "med3-standalone-health").await;
                open_measurements_overview(page).await;
                assert_vitals_not_disclosed(page).await;
                capture_vital_measurements(page, "med3-standalone-overview").await;
                record_second_blood_pressure(page).await;
                page.goto(&health, None).await.unwrap();
                check_health_tile_layout(page).await;
                open_measurements_overview(page).await;
                page.get_by_role(AriaRole::Link, named("Blood pressure"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                correct_and_delete_blood_pressure(journey).await;
            })
        },
    )
    .await;
}

async fn check_health_tile_layout(page: &Page) {
    let edit = page.get_by_role(AriaRole::Button, named("Edit dashboard"));
    let dialog = page.get_by_role(AriaRole::Dialog, named("Edit dashboard"));
    let save = dialog.get_by_role(AriaRole::Button, named("Save layout"));
    let pressure = page.get_by_role(AriaRole::Link, named("Blood pressure"));
    let width = dialog.get_by_role(AriaRole::Combobox, named("Blood pressure"));
    edit.press("Enter", None).await.unwrap();
    for label in ["Temperature", "Blood pressure"] {
        dialog
            .get_by_role(AriaRole::Checkbox, named(label))
            .press("Space", None)
            .await
            .unwrap();
    }
    width.select_option("2", None).await.unwrap();
    save.click(None).await.unwrap();
    expect(page.get_by_role(AriaRole::Link, named("Show latest figures")))
        .to_have_count(0)
        .await
        .unwrap();
    expect(page.locator("[data-tile=measurements] [data-summary-kind]:visible"))
        .to_have_count(0)
        .await
        .unwrap();
    expect(pressure.locator("[data-detail]"))
        .to_be_visible()
        .await
        .unwrap();
    expect(pressure.locator("[data-compact]"))
        .to_be_hidden()
        .await
        .unwrap();
    expect(pressure.clone())
        .to_contain_text("Systolic")
        .await
        .unwrap();
    expect(pressure.clone())
        .to_contain_text("Diastolic")
        .await
        .unwrap();
    assert!(
        !page
            .content()
            .await
            .unwrap()
            .contains("Synthetic blood pressure note")
    );
    for theme in ["light", "dark"] {
        harness::device_appearance(page, theme).await;
        capture_sizes(page, &format!("health-tiles-{theme}"), 1480).await;
    }
    edit.press("Enter", None).await.unwrap();
    width.select_option("1", None).await.unwrap();
    save.press("Enter", None).await.unwrap();
    page.reload(None).await.unwrap();
    let summary = pressure.inner_text().await.unwrap();
    assert!(summary.contains("111/72"));
    assert!(!summary.contains("127/83") && !summary.contains("UTC") && !summary.contains("GMT"));
    expect(page.get_by_role(AriaRole::Link, named("Hide latest figures")))
        .to_have_count(0)
        .await
        .unwrap();
}

async fn open_measurements_overview(page: &Page) {
    page.get_by_role(AriaRole::Link, named("Measurements"))
        .press("Enter", None)
        .await
        .unwrap();
    expect(page.get_by_role(AriaRole::Link, named("Record a reading")))
        .to_be_visible()
        .await
        .unwrap();
}

async fn open_vital_entry(page: &Page, kind: &str) {
    page.get_by_role(AriaRole::Link, named("Record a reading"))
        .press("Enter", None)
        .await
        .unwrap();
    assert_vital_person_context(page).await;
    page.get_by_label("Measurement type", true)
        .select_option(kind, None)
        .await
        .unwrap();
}

async fn record_temperature_in_browser(page: &Page) {
    open_vital_entry(page, "temperature").await;
    expect(page.get_by_label("Time zone", true))
        .to_have_value("Europe/London")
        .await
        .unwrap();
    expect(page.get_by_label("Systolic", true))
        .to_be_hidden()
        .await
        .unwrap();
    fill_vital_reading_fields(
        page,
        &[
            ("Temperature", "37.8"),
            ("Date and time", "2025-12-08T07:15"),
            ("Notes (optional)", "Synthetic temperature note"),
        ],
    )
    .await;
    page.get_by_role(AriaRole::Button, named("Save reading"))
        .press("Enter", None)
        .await
        .unwrap();
    assert_vital_history_context(page).await;
    let main = page.locator("main");
    expect(main.clone())
        .to_contain_text("37.8 °C")
        .await
        .unwrap();
    expect(main)
        .to_contain_text("Synthetic temperature note")
        .await
        .unwrap();
}

fn monitor_photo(decimal: bool) -> playwright_rs::protocol::FilePayload {
    let mut pixels = image::GrayImage::from_pixel(270, 420, image::Luma([196]));
    let segments = [
        (4, 0, 12, 3),
        (16, 4, 4, 10),
        (16, 18, 4, 10),
        (4, 29, 12, 3),
        (0, 18, 4, 10),
        (0, 4, 4, 10),
        (4, 14, 12, 4),
    ];
    let rows: [&[&str]; 3] = if decimal {
        [
            &["bc", "afgecd", "abcdef"],
            &["bc", "abcdef", "abcdef"],
            &["afgecd", "abc"],
        ]
    } else {
        [
            &["bc", "abged", "abc"],
            &["abcdefg", "abgcd"],
            &["afgecd", "abc"],
        ]
    };
    for (row, digits) in (0..).zip(rows) {
        for (column, strokes) in (0..).zip(digits) {
            for stroke in strokes.bytes() {
                let (x, y, w, h) = segments[usize::from(stroke - b'a')];
                let left = (6 + 27 * column + x) * 3;
                let top = (8 + 46 * row + y) * 3;
                for i in left..left + w * 3 {
                    for j in top..top + h * 3 {
                        pixels.put_pixel(i, j, image::Luma([30]));
                    }
                }
            }
        }
        if decimal && row < 2 {
            let top = (38 + 46 * row) * 3;
            for x in 165..169 {
                for y in top..top + 4 {
                    pixels.put_pixel(x, y, image::Luma([30]));
                }
            }
        }
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    pixels
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    playwright_rs::protocol::FilePayload::new("monitor.png", "image/png", bytes.into_inner())
}

async fn capture_reading_photo(page: &Page, state: &str) {
    for theme in ["light", "dark"] {
        harness::device_appearance(page, theme).await;
        for (size, width, height) in [("desktop", 1440, 1650), ("mobile", 390, 2050)] {
            page.set_viewport_size(Viewport { width, height })
                .await
                .unwrap();
            capture(page, &format!("reading-photo-{state}-{theme}-{size}")).await;
        }
    }
    page.set_viewport_size(Viewport {
        width: 390,
        height: 844,
    })
    .await
    .unwrap();
}

async fn record_blood_pressure_in_browser(journey: &harness::Journey) {
    let page = &journey.page;
    page.locator("[data-global-search-trigger][aria-keyshortcuts]:visible")
        .click(None)
        .await
        .unwrap();
    page.locator("#global_search_query")
        .fill("blood pressure", None)
        .await
        .unwrap();
    let shortcut =
        page.locator("[data-global-search-result][href*='record=true&kind=blood_pressure']");
    expect(shortcut.clone())
        .to_contain_text("Record blood pressure")
        .await
        .unwrap();
    shortcut.press("Enter", None).await.unwrap();
    assert_vital_person_context(page).await;
    expect(page.get_by_label("Measurement type", true))
        .to_have_value("blood_pressure")
        .await
        .unwrap();
    expect(page.get_by_label("Temperature", true))
        .to_be_hidden()
        .await
        .unwrap();
    let picker = page.locator("#reading-photo-file");
    let reviewed_photo = page.locator("[data-photo-reviewed-image]");
    let monitor_unit = page.get_by_label("Pressure unit on the monitor", true);
    picker
        .set_input_files_payload(monitor_photo(true), None)
        .await
        .unwrap();
    expect(reviewed_photo.clone())
        .to_be_visible()
        .await
        .unwrap();
    expect(monitor_unit.clone())
        .to_have_value("unknown")
        .await
        .unwrap();
    for unit in ["unknown", "kPa"] {
        monitor_unit.select_option(unit, None).await.unwrap();
        for label in ["Systolic", "Diastolic"] {
            expect(page.get_by_label(label, true))
                .to_have_value("")
                .await
                .unwrap();
        }
        expect(page.get_by_label("Pulse (optional)", true))
            .to_have_value("67")
            .await
            .unwrap();
        expect(reviewed_photo.clone())
            .to_be_visible()
            .await
            .unwrap();
    }
    picker
        .set_input_files_payload(monitor_photo(false), None)
        .await
        .unwrap();
    expect(reviewed_photo).to_be_visible().await.unwrap();
    expect(monitor_unit.clone())
        .to_have_value("unknown")
        .await
        .unwrap();
    capture_reading_photo(page, "unit").await;
    monitor_unit.select_option("mmHg", None).await.unwrap();
    expect(page.get_by_label("Systolic", true))
        .to_have_value("127")
        .await
        .unwrap();
    expect(page.locator("[data-photo-crop]"))
        .to_be_hidden()
        .await
        .unwrap();
    page.locator("[data-photo-review] button")
        .press("Enter", None)
        .await
        .unwrap();
    expect(page.locator("[data-photo-crop] button"))
        .to_be_visible()
        .await
        .unwrap();
    let left = page.locator("[data-photo-crop] input").first();
    left.press("ArrowRight", None).await.unwrap();
    left.press("ArrowLeft", None).await.unwrap();
    capture_reading_photo(page, "crop").await;
    page.locator("[data-photo-crop] button")
        .press("Enter", None)
        .await
        .unwrap();
    for (label, value) in [
        ("Systolic", "127"),
        ("Diastolic", "83"),
        ("Pulse (optional)", "67"),
    ] {
        expect(page.get_by_label(label, true))
            .to_have_value(value)
            .await
            .unwrap();
    }
    let confirmation = page.locator("[data-photo-confirmation] input");
    confirmation.check(None).await.unwrap();
    let diastolic = page.get_by_label("Diastolic", true);
    diastolic.fill("84", None).await.unwrap();
    assert!(!confirmation.is_checked().await.unwrap());
    confirmation.check(None).await.unwrap();
    monitor_unit.select_option("unknown", None).await.unwrap();
    assert!(!confirmation.is_checked().await.unwrap());
    expect(page.get_by_label("Systolic", true))
        .to_have_value("")
        .await
        .unwrap();
    expect(diastolic.clone()).to_have_value("84").await.unwrap();
    monitor_unit.select_option("mmHg", None).await.unwrap();
    diastolic.fill("83", None).await.unwrap();
    confirmation.check(None).await.unwrap();
    fill_vital_reading_fields(
        page,
        &[
            ("Date and time", "2025-12-09T08:42"),
            ("Time zone", "America/New_York"),
            ("Notes (optional)", "Synthetic blood pressure note"),
        ],
    )
    .await;
    capture_reading_photo(page, "review").await;
    assert_no_violations(&[audit(page, "med3-standalone-vital-entry").await]);
    let mut budget = crate::interaction::Interaction::observe(journey).await;
    budget.begin();
    page.get_by_role(AriaRole::Button, named("Save reading"))
        .press("Enter", None)
        .await
        .unwrap();
    let main = page.locator("main");
    expect(main.clone())
        .to_contain_text("127/83 mmHg")
        .await
        .unwrap();
    expect(main.clone())
        .to_contain_text("67 bpm")
        .await
        .unwrap();
    expect(main)
        .to_contain_text("America/New_York")
        .await
        .unwrap();
    budget
        .assert_requests(
            journey,
            "record blood pressure with a photo",
            &[("POST", true), ("GET", true)],
            166,
        )
        .await;
}

async fn fill_vital_reading_fields(page: &Page, fields: &[(&str, &str)]) {
    for &(label, value) in fields {
        page.get_by_label(label, true)
            .fill(value, None)
            .await
            .unwrap();
    }
}

async fn assert_vital_person_context(page: &Page) {
    expect(page.locator("main"))
        .to_contain_text("Synthetic adult")
        .await
        .unwrap();
}

async fn assert_vital_history_context(page: &Page) {
    assert_vital_person_context(page).await;
    expect(page.locator("main"))
        .to_contain_text("Recorded by Synthetic adult")
        .await
        .unwrap();
}

async fn assert_vitals_not_disclosed(page: &Page) {
    assert_vital_person_context(page).await;
    let html = page.content().await.unwrap();
    let decoded = html.replace("&quot;", "\"").replace("&#34;", "\"");
    let visible = page.locator("main").inner_text().await.unwrap();
    let visible = visible.split_whitespace().collect::<Vec<_>>().join(" ");
    for fragment in [
        "Synthetic temperature note",
        "Synthetic blood pressure note",
        "127/83",
    ] {
        assert!(
            !decoded.contains(fragment),
            "Reading fragment in summary HTML: {fragment}"
        );
        assert!(
            !visible.contains(fragment),
            "Reading fragment in visible summary: {fragment}"
        );
    }

    let objects = regex::Regex::new(r"\{[^{}]*\}").unwrap();
    for (field, value) in [
        ("temperature", "37.8"),
        ("systolic", "127"),
        ("diastolic", "83"),
        ("pulse", "67"),
    ] {
        let value = regex::escape(value);
        let numeric = regex::Regex::new(&format!(r"(^|[^0-9]){value}([^0-9]|$)")).unwrap();
        assert!(
            !numeric.is_match(&visible),
            "Numeric {field} in visible summary"
        );
        let key_value = regex::Regex::new(&format!(
            r#"(?i)\b{field}["']?\s*[:=]\s*["']?{value}([^0-9]|$)"#
        ))
        .unwrap();
        assert!(
            !key_value.is_match(&decoded),
            "Numeric {field} in summary attribute or JSON property"
        );
        let component_code = format!(r#""{field}""#);
        assert!(
            !objects.find_iter(&decoded).any(|object| {
                let object = object.as_str();
                object.contains(&component_code) && numeric.is_match(object)
            }),
            "Numeric {field} in summary component JSON"
        );
    }
}

async fn record_second_blood_pressure(page: &Page) {
    open_vital_entry(page, "blood_pressure").await;
    fill_vital_reading_fields(
        page,
        &[
            ("Systolic", "111"),
            ("Diastolic", "72"),
            ("Pulse (optional)", "70"),
            ("Date and time", "2025-12-10T08:42"),
        ],
    )
    .await;
    page.get_by_role(AriaRole::Button, named("Save reading"))
        .press("Enter", None)
        .await
        .unwrap();
    expect(page.locator("main"))
        .to_contain_text("111/72 mmHg")
        .await
        .unwrap();
}

async fn capture_vital_measurements(page: &Page, state: &str) {
    for theme in ["light", "dark"] {
        harness::device_appearance(page, theme).await;
        capture_both(page, &format!("{state}-{theme}")).await;
    }
}

async fn correct_and_delete_blood_pressure(journey: &harness::Journey) {
    let page = &journey.page;
    let main = page.locator("main");
    expect(main.clone())
        .to_contain_text("127/83 mmHg")
        .await
        .unwrap();
    expect(main.clone())
        .to_contain_text("Synthetic blood pressure note")
        .await
        .unwrap();
    assert_vital_history_context(page).await;
    let summary = page.locator("[data-reading-photo-view] summary");
    let summary_text = summary.text_content().await.unwrap().unwrap();
    let reading = summary_text.strip_prefix("View monitor photo ").unwrap();
    let name = format!("Enlarge monitor photo {reading}");
    let mut budget = crate::interaction::Interaction::observe_with_images(journey).await;
    budget.begin();
    summary.press("Enter", None).await.unwrap();
    expect(page.locator("[data-reading-photo-view] img"))
        .to_be_visible()
        .await
        .unwrap();
    expect(page.get_by_role(AriaRole::Link, named(&name)))
        .to_be_visible()
        .await
        .unwrap();
    budget
        .assert_requests(journey, "view monitor photo", &[("GET", false)], 25)
        .await;
    capture_reading_photo(page, "history").await;
    let correct = main.get_by_role(
        AriaRole::Button,
        Some(
            GetByRoleOptions::default()
                .name("Correct reading 127/83 mmHg")
                .exact(false),
        ),
    );
    expect(
        main.get_by_role(
            AriaRole::Button,
            Some(
                GetByRoleOptions::default()
                    .name("Correct reading 111/72 mmHg")
                    .exact(false),
            ),
        ),
    )
    .to_be_visible()
    .await
    .unwrap();
    expect(
        main.get_by_role(
            AriaRole::Button,
            Some(
                GetByRoleOptions::default()
                    .name("Delete 111/72 mmHg")
                    .exact(false),
            ),
        ),
    )
    .to_be_visible()
    .await
    .unwrap();
    correct.press("Enter", None).await.unwrap();
    assert_vital_person_context(page).await;
    for (label, value) in [
        ("Systolic", "127"),
        ("Diastolic", "83"),
        ("Date and time", "2025-12-09T08:42"),
        ("Time zone", "America/New_York"),
    ] {
        expect(page.get_by_label(label, true))
            .to_have_value(value)
            .await
            .unwrap();
    }
    fill_vital_reading_fields(page, &[("Diastolic", "86"), ("Pulse (optional)", "")]).await;
    page.get_by_role(AriaRole::Button, named("Save correction"))
        .press("Enter", None)
        .await
        .unwrap();
    expect(main.clone())
        .to_contain_text("127/86 mmHg")
        .await
        .unwrap();
    expect(main.clone())
        .not()
        .to_contain_text("127/83 mmHg")
        .await
        .unwrap();
    expect(main.clone())
        .not()
        .to_contain_text("67 bpm")
        .await
        .unwrap();

    let delete = main.get_by_role(
        AriaRole::Button,
        Some(
            GetByRoleOptions::default()
                .name("Delete 127/86 mmHg")
                .exact(false),
        ),
    );
    delete.press("Enter", None).await.unwrap();
    let dialog = main.get_by_role(AriaRole::Dialog, None);
    expect(dialog.clone())
        .to_contain_text("127/86 mmHg")
        .await
        .unwrap();
    expect(dialog.get_by_role(AriaRole::Button, named("Cancel")))
        .to_be_focused()
        .await
        .unwrap();
    page.keyboard().press("Tab", None).await.unwrap();
    expect(dialog.get_by_role(AriaRole::Button, named("Delete")))
        .to_be_focused()
        .await
        .unwrap();
    page.keyboard().press("Escape", None).await.unwrap();
    expect(dialog.clone()).to_be_hidden().await.unwrap();
    expect(delete.clone()).to_be_focused().await.unwrap();
    expect(main.clone())
        .to_contain_text("127/86 mmHg")
        .await
        .unwrap();

    delete.press("Enter", None).await.unwrap();
    dialog
        .get_by_role(AriaRole::Button, named("Delete"))
        .press("Enter", None)
        .await
        .unwrap();
    expect(main.clone())
        .not()
        .to_contain_text("127/86 mmHg")
        .await
        .unwrap();
    expect(main.clone())
        .to_contain_text("111/72 mmHg")
        .await
        .unwrap();
    expect(main)
        .not()
        .to_contain_text("Synthetic blood pressure note")
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn standalone_measurement_catalogue_records_height_and_reuses_observation_time() {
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
                        "{}/households/persistence-fixture/people/73001/measurements?overview=true&locale=en",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Height")))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Record a reading"))
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_label("Measurement type", true)
                    .select_option("height", None)
                    .await
                    .unwrap();
                page.get_by_label("Height", true)
                    .fill("172", None)
                    .await
                    .unwrap();
                page.get_by_label("Date and time", true)
                    .fill("2025-10-05T11:20", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Save and record another"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_label("Date and time", true))
                    .to_have_value("2025-10-05T11:20")
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}
#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn standalone_measurement_catalogue_keeps_context_and_entered_units() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let overview = format!(
                    "{}/households/persistence-fixture/people/73001/measurements?overview=true&locale=en",
                    journey.origin
                );
                page.goto(&overview, None).await.unwrap();
                open_vital_entry(page, "height").await;
                page.get_by_role(AriaRole::Combobox, named("Unit"))
                    .select_option("[ft_i]", None)
                    .await
                    .unwrap();
                fill_vital_reading_fields(page, &[("Height", "5"), ("Inches", "9")]).await;
                save_catalogue_reading(page, "Height history", "5 ft 9 in").await;

                page.goto(&overview, None).await.unwrap();
                open_vital_entry(page, "pulse").await;
                page.get_by_role(AriaRole::Combobox, named("Activity (optional)"))
                    .select_option("resting", None)
                    .await
                    .unwrap();
                fill_vital_reading_fields(page, &[("Pulse", "68")]).await;
                save_catalogue_reading(page, "Pulse history", "68 bpm").await;
                expect(page.locator("#readings + ol"))
                    .to_contain_text("Resting")
                    .await
                    .unwrap();

                page.goto(&overview, None).await.unwrap();
                open_vital_entry(page, "oxygen_saturation").await;
                fill_vital_reading_fields(page, &[("Oxygen saturation", "101")]).await;
                page.get_by_role(AriaRole::Button, named("Save reading"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("main [role=alert]"))
                    .to_contain_text("Check the reading")
                    .await
                    .unwrap();
                fill_vital_reading_fields(page, &[("Oxygen saturation", "98")]).await;
                save_catalogue_reading(page, "Oxygen saturation history", "98 %").await;

                page.goto(&overview, None).await.unwrap();
                open_vital_entry(page, "blood_glucose").await;
                page.get_by_role(AriaRole::Combobox, named("Unit"))
                    .select_option("mg/dL", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Combobox, named("Meal timing (optional)"))
                    .select_option("after_meal", None)
                    .await
                    .unwrap();
                fill_vital_reading_fields(page, &[("Blood glucose", "105")]).await;
                save_catalogue_reading(page, "Blood glucose history", "105 mg/dL").await;
                expect(page.locator("#readings + ol"))
                    .to_contain_text("After a meal")
                    .await
                    .unwrap();
                harness::device_appearance(page, "dark").await;
                let plot_is_readable: bool = page
                    .evaluate(
                        r#"() => {
                            const figure = document.querySelector('section[aria-labelledby="measurement-charts"] figure');
                            const plot = figure.querySelector('svg').getBoundingClientRect();
                            return plot.width >= 200 && plot.height >= 96 &&
                                plot.top > figure.querySelector('figcaption').getBoundingClientRect().bottom;
                        }"#,
                        None::<&()>,
                    )
                    .await
                    .unwrap();
                assert!(plot_is_readable, "chart plot needs room beneath its caption at mobile width");
                let filter_is_distinct: bool = page
                    .evaluate(
                        r#"() => {
                            const active = document.querySelector('nav [aria-current="page"][href*="catalogue=true"]');
                            const selected = getComputedStyle(active);
                            const unselected = getComputedStyle(active.nextElementSibling);
                            return selected.backgroundColor !== unselected.backgroundColor &&
                                selected.boxShadow.includes("inset");
                        }"#,
                        None::<&()>,
                    )
                    .await
                    .unwrap();
                assert!(filter_is_distinct, "selected date filter needs a distinct background and inset edge");
                let ticks_are_readable: bool = page
                    .evaluate(
                        r#"() => {
                            const ticks = [...document.querySelectorAll('.measurement-chart-ticks span')];
                            if (ticks.length !== 2) return false;
                            const [high, low] = ticks.map(tick => Number(tick.textContent));
                            return high > low && ticks.every(tick => {
                                const bounds = tick.getBoundingClientRect();
                                return bounds.left >= 0 && bounds.right <= window.innerWidth &&
                                    bounds.height > 0 && /^-?[0-9]+(?:\.[0-9])?$/.test(tick.textContent.trim());
                            });
                        }"#,
                        None::<&()>,
                    )
                    .await
                    .unwrap();
                assert!(ticks_are_readable, "singleton chart needs two distinct rounded ticks inside the viewport");
                capture_vital_measurements(page, "med3-catalogue-glucose-history").await;
                expect(page.get_by_role(AriaRole::Heading, named("Charts")))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("7 days"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Link, named("7 days")))
                    .to_have_attribute("aria-current", "page")
                    .await
                    .unwrap();
                let other = overview.replace("/73001/", "/73002/");
                page.goto(&format!("{other}&latest=true"), None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .not()
                    .to_contain_text("105 mg/dL")
                    .await
                    .unwrap();

                page.goto(&overview, None).await.unwrap();
                open_vital_entry(page, "pain").await;
                fill_vital_reading_fields(
                    page,
                    &[("Pain", "4"), ("Body location (optional)", "Wrist")],
                )
                .await;
                save_catalogue_reading(page, "Pain history", "4 / 10").await;

                page.goto(&overview, None).await.unwrap();
                open_vital_entry(page, "body_measurement").await;
                page.get_by_role(AriaRole::Combobox, named("Side (optional)"))
                    .select_option("right", None)
                    .await
                    .unwrap();
                fill_vital_reading_fields(
                    page,
                    &[("Body measurements", "34"), ("Body location", "Upper arm")],
                )
                .await;
                save_catalogue_reading(page, "Body measurement history", "34 cm").await;
                expect(page.locator("#readings + ol"))
                    .to_contain_text("Upper arm · Right")
                    .await
                    .unwrap();
                page.locator("main button[value=edit]").click(None).await.unwrap();
                fill_vital_reading_fields(page, &[("Body measurements", "35")]).await;
                page.get_by_role(AriaRole::Button, named("Save correction"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("#readings + ol"))
                    .to_contain_text("35 cm")
                    .await
                    .unwrap();
                let delete = page.get_by_role(
                    AriaRole::Button,
                    Some(GetByRoleOptions::default().name("Delete 35 cm").exact(false)),
                );
                page.wait_for_load_state(None).await.unwrap();
                delete.press("Enter", None).await.unwrap();
                page.get_by_role(AriaRole::Dialog, None)
                    .get_by_role(AriaRole::Button, named("Delete"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("main")).not().to_contain_text("35 cm").await.unwrap();

                page.goto(&overview, None).await.unwrap();
                expect(page.locator("main")).not().to_contain_text("105 mg/dL").await.unwrap();
                page.get_by_role(AriaRole::Link, named("Show latest figures"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("main")).to_contain_text("105 mg/dL").await.unwrap();
                capture_vital_measurements(page, "med3-catalogue-overview").await;
                page.get_by_role(AriaRole::Searchbox, None)
                    .fill("glucose", None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Blood glucose")))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Height")))
                    .to_have_count(0)
                    .await
                    .unwrap();

                page.goto(
                    &format!("{}/profile/care-history/73001", journey.origin),
                    None,
                )
                .await
                .unwrap();
                page.get_by_role(AriaRole::Link, named("Measurements"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .not()
                    .to_contain_text("105 mg/dL")
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Blood glucose"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Blood glucose history")))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("105 mg/dL")
                    .await
                    .unwrap();
                capture_vital_measurements(page, "med3-personal-glucose-history").await;
            })
        },
    )
    .await;
}

async fn save_catalogue_reading(page: &Page, title: &str, value: &str) {
    page.get_by_role(AriaRole::Button, named("Save reading"))
        .click(None)
        .await
        .unwrap();
    expect(page.get_by_role(AriaRole::Heading, named(title)))
        .to_be_visible()
        .await
        .unwrap();
    expect(page.locator("#readings + ol"))
        .to_contain_text(value)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn standalone_measurement_catalogue_prompts_for_ten_percent_weight_change() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let overview = format!(
                    "{}/households/persistence-fixture/people/73001/measurements?overview=true&locale=en",
                    journey.origin
                );
                page.goto(&overview, None).await.unwrap();
                open_vital_entry(page, "body_weight").await;
                fill_vital_reading_fields(
                    page,
                    &[("Weight", "70"), ("Date and time", "2024-10-01T10:00")],
                )
                .await;
                page.get_by_role(AriaRole::Button, named("Save and record another"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Status, None))
                    .to_contain_text("Reading saved")
                    .await
                    .unwrap();
                fill_vital_reading_fields(
                    page,
                    &[("Weight", "63"), ("Date and time", "2024-11-01T10:00")],
                )
                .await;
                page.get_by_role(AriaRole::Button, named("Save reading"))
                    .click(None)
                    .await
                    .unwrap();
                let warning = page.get_by_role(AriaRole::Alert, None);
                expect(warning.clone()).to_contain_text("63 kg").await.unwrap();
                expect(warning).to_contain_text("at least 10%").await.unwrap();
                assert!(!page.content().await.unwrap().contains("70 kg"));
                page.get_by_role(AriaRole::Button, named("Save anyway"))
                    .click(None)
                    .await
                    .unwrap();
                page.goto(&overview, None).await.unwrap();
                page.get_by_role(AriaRole::Link, named("Weight"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                show_weight_history(page).await;
                expect(page.locator("section[aria-labelledby=readings] ol"))
                    .to_contain_text("63 kg")
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn standalone_measurement_catalogue_chart_covers_readings_beyond_first_page() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                use crate::fixtures::browser::{GUARDIAN_SESSION_TOKEN, seed_dependent_sharing};

                seed_dependent_sharing(&journey.admin).await;
                let person = people::Entity::find_by_id(73001)
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                let client = reqwest::Client::builder().no_proxy().build().unwrap();
                let endpoint = format!("{}/api/v1/households/72001/measurements", journey.origin);
                for day in 1..=21 {
                    let value = if day == 1 { "35.7" } else { "36.4" };
                    let saved = client
                        .post(&endpoint)
                        .bearer_auth(GUARDIAN_SESSION_TOKEN)
                        .json(&json!({"measurement": {
                            "portable_id": uuid::Uuid::new_v4(),
                            "person_id": person.portable_id,
                            "kind": "temperature",
                            "observed_at": format!("2025-11-{day:02}T09:00:00+00:00"),
                            "time_zone": "Europe/London",
                            "components": [{"code":"temperature", "value":value, "unit":"Cel"}]
                        }}))
                        .send()
                        .await
                        .unwrap();
                    assert_eq!(saved.status(), reqwest::StatusCode::CREATED);
                }

                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/people/73001/measurements?catalogue=true&kind=temperature&range=custom&from=2025-11-01&through=2025-11-21&locale=en",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("#readings + ol"))
                    .not()
                    .to_contain_text("35.7")
                    .await
                    .unwrap();
                page.get_by_text("Chart values", true).press("Enter", None).await.unwrap();
                expect(
                    page.get_by_role(AriaRole::List, named("°C"))
                        .get_by_text("1 November 2025 · 35.7 °C", true),
                )
                    .to_be_visible()
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

async fn referral_capture(page: &Page, state: &str) {
    assert_no_violations(&[audit(page, &format!("referrals-{state}")).await]);
    for theme in ["light", "dark"] {
        harness::device_appearance(page, theme).await;
        page.evaluate::<Value>("() => window.scrollTo(0, 0)", None::<()>)
            .await
            .unwrap();
        capture_sizes(
            page,
            &format!("referrals-{state}-{theme}"),
            if matches!(state, "empty" | "waiting") {
                844
            } else {
                1650
            },
        )
        .await;
        assert!(
            page.evaluate::<bool>(
                "() => document.documentElement.scrollWidth <= innerWidth",
                None::<()>
            )
            .await
            .unwrap()
        );
    }
}

async fn referral_link(page: &Page, label: &str) {
    let link = page.get_by_role(AriaRole::Link, named(label));
    link.focus().await.unwrap();
    expect(link.clone()).to_be_focused().await.unwrap();
    link.press("Enter", None).await.unwrap();
}

async fn referral_update(page: &Page, kind: &str, status: &str, date: &str, source: &str) {
    referral_link(page, "Record update").await;
    page.get_by_label("Update type", true)
        .select_option(kind, None)
        .await
        .unwrap();
    page.get_by_label("Status", true)
        .select_option(status, None)
        .await
        .unwrap();
    page.get_by_label("Event date", true)
        .fill(date, None)
        .await
        .unwrap();
    page.get_by_label("Source", true)
        .fill(source, None)
        .await
        .unwrap();
}

async fn save_referral(page: &Page) {
    page.get_by_role(AriaRole::Button, named("Save"))
        .press("Enter", None)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn private_referrals_preserve_evidence_and_quiet_waiting() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let people = format!("{}/households/persistence-fixture/people", journey.origin);
                page.goto(&format!("{people}/73002/health"), None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Synthetic minor")
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Referrals")))
                    .to_have_count(0)
                    .await
                    .unwrap();
                page.goto(&format!("{people}/73001/health"), None)
                    .await
                    .unwrap();
                referral_link(page, "Referrals").await;
                let main = page.locator("main");
                for text in [
                    "Things I’m waiting for",
                    "Synthetic adult",
                    "No current referrals",
                ] {
                    expect(main.clone()).to_contain_text(text).await.unwrap();
                }
                referral_capture(page, "empty").await;
                referral_link(page, "Add referral").await;
                page.get_by_label("What is the referral for?", true)
                    .fill("Fictional MRI", None)
                    .await
                    .unwrap();
                page.get_by_label("Status", true)
                    .select_option("planned", None)
                    .await
                    .unwrap();
                page.get_by_label("Source", true)
                    .fill("Personal recollection", None)
                    .await
                    .unwrap();
                page.get_by_label("Factual update", true)
                    .fill("GP agreed to arrange a scan.", None)
                    .await
                    .unwrap();
                page.get_by_label("Private notes", true)
                    .fill("My fictional note", None)
                    .await
                    .unwrap();
                page.get_by_label("Expected window", true)
                    .fill("Around twelve weeks", None)
                    .await
                    .unwrap();
                page.get_by_label("Event date", true)
                    .fill("2025", None)
                    .await
                    .unwrap();
                save_referral(page).await;
                expect(page.get_by_role(AriaRole::Alert, None))
                    .to_be_focused()
                    .await
                    .unwrap();
                expect(
                    page.get_by_role(AriaRole::Navigation, named("Breadcrumb"))
                        .get_by_role(AriaRole::Link, named("Health")),
                )
                .to_have_attribute(
                    "href",
                    "/households/persistence-fixture/people/73001/health?locale=en",
                )
                .await
                .unwrap();
                page.get_by_label("Event date", true)
                    .fill("", None)
                    .await
                    .unwrap();
                save_referral(page).await;
                for text in [
                    "Date unknown",
                    "Personal recollection",
                    "GP agreed to arrange a scan.",
                    "My fictional note",
                    "Around twelve weeks",
                    "Recorded by",
                ] {
                    expect(main.clone()).to_contain_text(text).await.unwrap();
                }
                referral_update(page, "current", "booked", "2025-06", "Clinic letter").await;
                save_referral(page).await;
                referral_update(page, "historical", "sent", "2025-04-15", "GP message").await;
                save_referral(page).await;
                expect(page.locator("[data-current-status]"))
                    .to_have_text("Booked")
                    .await
                    .unwrap();
                let entries = page.locator("[data-evidence] > li");
                expect(entries.nth(0))
                    .to_contain_text("2025-04-15")
                    .await
                    .unwrap();
                expect(entries.nth(1))
                    .to_contain_text("2025-06")
                    .await
                    .unwrap();
                expect(entries.nth(2))
                    .to_contain_text("Date unknown")
                    .await
                    .unwrap();
                referral_update(
                    page,
                    "correction",
                    "acknowledged",
                    "2025-06",
                    "Corrected letter",
                )
                .await;
                save_referral(page).await;
                expect(page.locator("[data-current-status]"))
                    .to_have_text("Acknowledged")
                    .await
                    .unwrap();
                expect(main.clone())
                    .to_contain_text("Clinic letter")
                    .await
                    .unwrap();
                referral_capture(page, "history").await;
                referral_link(page, "Referrals").await;
                expect(main.clone())
                    .to_contain_text("Acknowledged")
                    .await
                    .unwrap();
                referral_capture(page, "waiting").await;
                let waiting = main.inner_text().await.unwrap().to_lowercase();
                for absent in [
                    "overdue",
                    "weeks",
                    "reminder",
                    "days",
                    "fictional note",
                    "clinic letter",
                ] {
                    assert!(!waiting.contains(absent));
                }
                referral_link(page, "Fictional MRI Acknowledged").await;
                referral_update(page, "current", "closed", "", "GP call").await;
                page.get_by_label("Closure reason", true)
                    .select_option("no_longer_required", None)
                    .await
                    .unwrap();
                page.get_by_label("Original wording", true)
                    .fill("Scan no longer needed.", None)
                    .await
                    .unwrap();
                referral_capture(page, "update").await;
                save_referral(page).await;
                expect(main.clone())
                    .to_contain_text("Scan no longer needed.")
                    .await
                    .unwrap();
                referral_link(page, "Referrals").await;
                expect(main.clone())
                    .to_contain_text("No current referrals")
                    .await
                    .unwrap();
                referral_link(page, "Past referrals").await;
                expect(main.clone())
                    .to_contain_text("Closed")
                    .await
                    .unwrap();
                referral_link(page, "Fictional MRI Closed").await;
                expect(main.clone())
                    .to_contain_text("No longer required")
                    .await
                    .unwrap();
                let detail = page.url();
                let wrong = detail.replace("/73001/", "/73002/");
                let response = page.goto(&wrong, None).await.unwrap().unwrap();
                assert_eq!(response.status(), 404);
                assert!(!page.content().await.unwrap().contains("Fictional MRI"));
                crate::health_timeline::check_delayed_referral_after_logout(
                    page,
                    &journey.origin,
                    &detail,
                )
                .await;
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn stale_episode_edit_focuses_error_and_retains_draft() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                let seed = seed_med2_fixtures(&journey.admin).await;
                harness::sign_in(journey).await;
                let page = &journey.page;
                let episode_path = format!(
                    "/households/persistence-fixture/people/73001/health_events/{}",
                    seed.legacy_event_id
                );
                let edit_path = format!("{episode_path}/edit?locale=en");
                let edit_url = format!("{}{}", journey.origin, edit_path);
                page.goto(&edit_url, None).await.unwrap();
                page.locator("#health-title")
                    .fill("My unsaved episode title", None)
                    .await
                    .unwrap();

                let second = page.context().unwrap().new_page().await.unwrap();
                second.goto(&edit_url, None).await.unwrap();
                second
                    .locator("#health-title")
                    .fill("Newer saved episode title", None)
                    .await
                    .unwrap();
                second
                    .locator("main form:has(#health-title) button[type=submit]")
                    .click(None)
                    .await
                    .unwrap();
                let history_url = format!(
                    "{}/households/persistence-fixture/people/73001/health_events?locale=en",
                    journey.origin
                );
                playwright_rs::expect_page(&second)
                    .to_have_url(&history_url)
                    .await
                    .unwrap();
                let saved = health_events::Entity::find_by_id(seed.legacy_event_id)
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(saved.title, "Newer saved episode title");
                second.close().await.unwrap();

                page.locator("main form:has(#health-title) button[type=submit]")
                    .click(None)
                    .await
                    .unwrap();
                let error = page.locator("#health-event-error");
                expect(error.clone()).to_be_visible().await.unwrap();
                expect(error.clone())
                    .to_contain_text("This health event changed.")
                    .await
                    .unwrap();
                expect(page.locator("#health-title"))
                    .to_have_value("My unsaved episode title")
                    .await
                    .unwrap();
                let latest = error.get_by_role(AriaRole::Link, named("Review latest version"));
                expect(latest.clone())
                    .to_have_attribute("href", &edit_path)
                    .await
                    .unwrap();
                expect(error).to_be_focused().await.unwrap();
                page.keyboard().press("Tab", None).await.unwrap();
                expect(latest.clone()).to_be_focused().await.unwrap();
                latest.press("Enter", None).await.unwrap();
                expect(page.locator("#health-title"))
                    .to_have_value("Newer saved episode title")
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}
