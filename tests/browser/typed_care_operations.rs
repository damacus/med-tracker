use crate::harness::{self, named};
use med_tracker::models::_entities::{accounts, people, person_medications};
use playwright_rs::{
    expect,
    protocol::{Animations, AriaRole, FulfillOptions, Page, ScreenshotOptions, Viewport},
};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, EntityTrait};
use serde_json::{Value, json};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::sync::Notify;

async fn capture(page: &Page, name: &str) {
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
    expect(page.get_by_role(AriaRole::Heading, named("Record weight")))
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
                let edit = visible.get_by_role(AriaRole::Link, named("Edit"));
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
                expect(visible).to_have_count(2).await.unwrap();
                assert_eq!(page.url(), url);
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
                    preferences: Set(json!({"time_zone":"Europe/London"})),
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
                    preferences: Set(json!({"time_zone":"Europe/London"})),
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
                search.fill("ΔΥΣ", None).await.unwrap();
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
                page.get_by_role(AriaRole::Link, named("Weight trends"))
                    .press("Enter", None)
                    .await
                    .unwrap();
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
                page.go_back(None).await.unwrap();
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
                    page.get_by_role(AriaRole::Button, named("Save reading"))
                        .press("Enter", None)
                        .await
                        .unwrap();
                    expect(page.get_by_role(AriaRole::Link, named("Reading history")))
                        .to_be_visible()
                        .await
                        .unwrap();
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
                capture_trend(page, "readings").await;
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
                    .to_contain_text("74.56")
                    .await
                    .unwrap();
                expect(raw.clone()).to_have_count(0).await.unwrap();
                page.get_by_role(AriaRole::Button, named("Calendar weeks"))
                    .press("Enter", None)
                    .await
                    .unwrap();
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
                expect(page.locator("main ol"))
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
async fn measurements_show_figures_only_in_detail_views() {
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
                page.get_by_role(AriaRole::Link, named("Weight trends"))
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
                    let ratios = page.locator("main li").first().evaluate::<Vec<f64>>(r#"row => {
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
                assert!(!html.contains("72.35") && !html.contains("73.68"));
                assert!(!html.contains("breakfast"));
                assert!(!html.contains("Show figures") && !html.contains("Hide figures"));
                expect(page.get_by_role(AriaRole::Link, named("Weight history")))
                    .to_have_count(0)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Weight trends"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                show_weight_history(page).await;
                for reading in ["72.35 kg", "73.68 kg"] {
                    expect(page.locator("main ol"))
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
                page.get_by_role(AriaRole::Link, named("Record suspected side effect"))
                    .click(None)
                    .await
                    .unwrap();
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
                page.get_by_role(AriaRole::Button, named("Save"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Synthetic reaction")
                    .await
                    .unwrap();
                capture_both(page, "health-created").await;
                page.locator("main article")
                    .get_by_role(AriaRole::Link, named("Edit"))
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
                page.get_by_role(AriaRole::Link, named("Health overview"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Synthetic edited reaction")
                    .await
                    .unwrap();
                expect(page.locator("main a[href*='#event-']"))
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
                    const links = [...document.querySelectorAll("main a[href*='#event-']")];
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
                    for (size, width, height) in [("desktop", 1440, 1100), ("mobile", 390, 1280)] {
                        page.set_viewport_size(Viewport { width, height })
                            .await
                            .unwrap();
                        capture(page, &format!("health-overview-{theme}-{size}")).await;
                    }
                }
                page.get_by_role(AriaRole::Link, named("Synthetic edited reaction"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("main :target"))
                    .to_contain_text("Ongoing since 1 October 2026")
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Health overview"))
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
                    expect(page.locator("main :target"))
                        .to_contain_text(date)
                        .await
                        .unwrap();
                }
            })
        },
    )
    .await;
}
