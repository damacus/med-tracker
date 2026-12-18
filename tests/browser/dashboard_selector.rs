use crate::{
    dashboard_timeline::{seed_medication, seed_schedule},
    harness::{self, Journey},
};
use med_tracker::models::_entities::{household_memberships, medication_takes, people};
use playwright_rs::{
    expect, expect_page,
    protocol::{
        AriaRole, BrowserContextOptions, ClickOptions, FilterOptions, KeyboardModifier, Locator,
        Page, Viewport,
    },
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

const ALPHA: &str = "73001";
const BETA: &str = "73002";
const ALPHA_MEDICINE: &str = "Synthetic alpha medicine";
const BETA_MEDICINE: &str = "Synthetic beta medicine";
const MOBILE: Viewport = Viewport {
    width: 390,
    height: 844,
};

fn url(journey: &Journey, person: &str) -> String {
    format!(
        "{}/households/persistence-fixture/dashboard?dashboard_person_id={person}&dashboard_grouping=time",
        journey.origin
    )
}

fn chooser(page: &Page) -> Locator {
    page.locator("[data-dashboard-selector]")
}

async fn choose(page: &Page, person: &str) {
    chooser(page)
        .locator("summary")
        .press("ArrowDown", None)
        .await
        .unwrap();
    chooser(page)
        .locator(format!("a[data-person-id='{person}']"))
        .press("Enter", None)
        .await
        .unwrap();
}

async fn selected(page: &Page, person: &str) {
    let menu = chooser(page);
    expect(menu.locator(format!("a[data-person-id='{person}'][aria-current='true']")))
        .to_have_count(1)
        .await
        .unwrap();
    let name = match person {
        ALPHA => "Synthetic adult",
        BETA => "Synthetic minor",
        _ => "Everyone",
    };
    expect(menu.locator("summary"))
        .to_contain_text(name)
        .await
        .unwrap();
    for (id, medicine) in [(ALPHA, ALPHA_MEDICINE), (BETA, BETA_MEDICINE)] {
        let rows = page
            .locator("#dashboard article")
            .filter(FilterOptions::default().has_text(medicine));
        if person == id || person == "all" {
            expect(rows.first()).to_be_visible().await.unwrap();
        } else {
            expect(rows.first()).to_be_hidden().await.unwrap();
        }
    }
}

async fn install_fetch_gates(page: &Page) {
    page.evaluate::<()>(r#"() => {
        window.originalHeader = document.querySelector('.shell-header');
        window.originalTrigger = document.querySelector('[data-dashboard-selector] summary');
        window.heldReads = [];
        window.heldWrites = [];
        window.heldBodies = [];
        const fetchOriginal = window.fetch;
        window.fetch = (input, options) => {
            const target = new URL(input, location.href);
            const write = options?.method === 'POST' && target.pathname.includes('/dashboard/doses/');
            const read = options?.cache === 'no-store' && target.pathname.endsWith('/dashboard');
            if (!write && !read) return fetchOriginal(input, options);
            return new Promise((resolve, reject) => {
                (write ? window.heldWrites : window.heldReads).push({
                    person: target.searchParams.get('dashboard_person_id'),
                    body: options.body,
                    release: async outcome => {
                        try {
                            if (outcome === 'lost') throw new TypeError('connection lost');
                            if (outcome === 'denied') return resolve(new Response('', { status: 403 }));
                            if (outcome === 'server') return resolve(new Response('', { status: 500 }));
                            if (outcome === 'malformed') return resolve(new Response('<html>Unavailable</html>', {
                                headers: { 'Content-Type': 'text/html' }
                            }));
                            // Let a superseded request finish even if the application aborted it.
                            const response = await fetchOriginal(input, { ...options, signal: undefined });
                            if (outcome === 'recorded-lost') throw new TypeError('receipt lost');
                            if (outcome === 'different-viewer') {
                                const html = await response.text();
                                return resolve(new Response(html.replace(/data-dashboard-viewer="[^"]+"/, 'data-dashboard-viewer="changed"'), {
                                    headers: { 'Content-Type': 'text/html' }
                                }));
                            }
                            if (write && outcome === 'hold-body') {
                                const readBody = response.text.bind(response);
                                response.text = () => new Promise(done => window.heldBodies.push({release: () => done(readBody())}));
                            }
                            resolve(response);
                        } catch (error) {
                            reject(error);
                        }
                    }
                });
            });
        };
    }"#, None::<()>).await.unwrap();
}

async fn wait_for_request(page: &Page, collection: &str, count: usize) {
    page.wait_for_function(
        &format!("() => window.{collection}?.length >= {count}"),
        None,
    )
    .await
    .unwrap();
}

async fn release(page: &Page, collection: &str, index: usize, outcome: &str) {
    wait_for_request(page, collection, index + 1).await;
    page.evaluate::<()>(
        &format!("async () => {{ await window.{collection}[{index}].release('{outcome}'); await new Promise(resolve => setTimeout(resolve)); }}"),
        None::<()>,
    ).await.unwrap();
}

async fn assert_same_document(page: &Page) {
    assert!(
        page.evaluate::<bool>(
            r#"() =>
        window.originalHeader === document.querySelector('.shell-header') &&
        window.originalTrigger === document.querySelector('[data-dashboard-selector] summary')
    "#,
            None::<()>
        )
        .await
        .unwrap()
    );
}

async fn assert_actions_paused(page: &Page) {
    assert!(page.evaluate::<bool>(r#"() => {
        const actions = [...document.querySelectorAll('#dashboard [data-dashboard-action]')];
        return actions.length > 0 && actions.every(action => action.closest('[inert]') || action.disabled);
    }"#, None::<()>).await.unwrap());
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_person_selector_keeps_modified_and_no_script_navigation() {
    harness::journey(MOBILE, |journey| {
        Box::pin(async move {
            harness::sign_in(journey).await;
            let page = &journey.page;
            let alpha = url(journey, ALPHA);
            let beta = url(journey, BETA);
            page.goto(&alpha, None).await.unwrap();
            chooser(page)
                .locator("summary")
                .press("Enter", None)
                .await
                .unwrap();
            let context = page.context().unwrap();
            let popup = context.expect_page(Some(5000.0)).await.unwrap();
            chooser(page)
                .locator(format!("a[data-person-id='{BETA}']"))
                .click(Some(
                    ClickOptions::builder()
                        .modifiers(vec![KeyboardModifier::ControlOrMeta])
                        .build(),
                ))
                .await
                .unwrap();
            let popup = popup.wait().await.unwrap();
            expect_page(&popup).to_have_url(&beta).await.unwrap();
            assert_eq!(page.url(), alpha);
            popup.close().await.unwrap();

            let options = BrowserContextOptions::builder()
                .storage_state(context.storage_state(None).await.unwrap())
                .javascript_enabled(false)
                .build();
            let native_context = context
                .browser()
                .unwrap()
                .new_context_with_options(options)
                .await
                .unwrap();
            let native = native_context.new_page().await.unwrap();
            native.goto(&alpha, None).await.unwrap();
            chooser(&native)
                .locator("summary")
                .press("Enter", None)
                .await
                .unwrap();
            chooser(&native)
                .locator(format!("a[data-person-id='{BETA}']"))
                .press("Enter", None)
                .await
                .unwrap();
            expect_page(&native).to_have_url(&beta).await.unwrap();
            expect(chooser(&native).locator("summary"))
                .to_contain_text("Synthetic minor")
                .await
                .unwrap();
            chooser(&native)
                .locator("summary")
                .press("Enter", None)
                .await
                .unwrap();
            chooser(&native)
                .locator("a[data-person-id='all']")
                .press("Enter", None)
                .await
                .unwrap();
            expect_page(&native)
                .to_have_url(&url(journey, "all"))
                .await
                .unwrap();
            native_context.close().await.unwrap();
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_person_selector_history_cannot_replay_a_rejected_post() {
    harness::journey(MOBILE, |journey| {
        Box::pin(async move {
            seed_medication(journey, 80055, ALPHA_MEDICINE).await;
            let schedule = seed_schedule(journey, 80055, 73001, &["00:00".into()]).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            let alpha = url(journey, ALPHA);
            let beta = url(journey, BETA);
            page.goto(&alpha, None).await.unwrap();
            page.locator(format!(
                "button[data-dashboard-action][data-dose-form-url*='record_source_id={}&']:visible",
                schedule.id
            ))
            .first()
            .press("Enter", None)
            .await
            .unwrap();
            let dialog = page.locator("#record-dose-dialog");
            expect(dialog.clone()).to_be_visible().await.unwrap();
            dialog
                .locator("[name=record_occurrence_key]")
                .evaluate::<()>("input => { input.value = 'invalid'; }", None::<()>)
                .await
                .unwrap();

            let posts = Arc::new(AtomicUsize::new(0));
            let captured = posts.clone();
            page.route("**/dashboard/doses/**", move |route| {
                let captured = captured.clone();
                async move {
                    if route.request().method() == "POST" {
                        captured.fetch_add(1, Ordering::Relaxed);
                    }
                    route.continue_(None).await
                }
            })
            .await
            .unwrap();
            dialog
                .locator("button[type=submit]")
                .press("Enter", None)
                .await
                .unwrap();
            expect(dialog.locator("[data-dialog-error-focus]").first())
                .to_be_visible()
                .await
                .unwrap();
            page.keyboard().press("Escape", None).await.unwrap();
            expect(dialog).to_have_count(0).await.unwrap();
            choose(page, BETA).await;
            expect_page(page).to_have_url(&beta).await.unwrap();
            page.evaluate::<()>("() => history.back()", None::<()>)
                .await
                .unwrap();
            expect_page(page).to_have_url(&alpha).await.unwrap();
            expect(chooser(page).locator("summary"))
                .to_contain_text("Synthetic adult")
                .await
                .unwrap();
            page.reload(None).await.unwrap();
            expect_page(page).to_have_url(&alpha).await.unwrap();
            assert_eq!(posts.load(Ordering::Relaxed), 1);
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_person_selector_latest_response_wins_through_history_and_retry() {
    harness::journey(MOBILE, |journey| {
        Box::pin(async move {
            for id in [73001, 73002] {
                people::ActiveModel {
                    id: Set(id),
                    avatar_key: Set(2),
                    ..Default::default()
                }.update(&journey.admin).await.unwrap();
            }
            seed_medication(journey, 80051, ALPHA_MEDICINE).await;
            seed_medication(journey, 80052, BETA_MEDICINE).await;
            let scrollable_timeline = ["00:00", "08:00", "12:00", "18:00"].map(str::to_owned);
            seed_schedule(journey, 80051, 73001, &scrollable_timeline).await;
            let beta_schedule = seed_schedule(journey, 80052, 73002, &["00:00".into()]).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            let everyone = url(journey, "all");
            let alpha = url(journey, ALPHA);
            let beta = url(journey, BETA);
            page.goto(&everyone, None).await.unwrap();
            let selector = chooser(page);
            let trigger = selector.locator("summary");
            let artwork = |symbol: &str| format!("[data-avatar-key='{symbol}']");
            expect(trigger.locator(artwork("everyone")))
                .to_be_visible()
                .await
                .unwrap();
            for (person, name, medicine) in [
                (ALPHA, "Synthetic adult", ALPHA_MEDICINE),
                (BETA, "Synthetic minor", BETA_MEDICINE),
            ] {
                expect(selector.locator(format!("a[data-person-id='{person}']"))
                    .locator(artwork("flower")))
                    .to_have_count(1).await.unwrap();
                let rows = page.locator("#dashboard article")
                    .filter(FilterOptions::default().has_text(medicine));
                expect(rows.first().get_by_text(name, true)).to_be_visible().await.unwrap();
            }
            install_fetch_gates(page).await;

            let as_needed = page.locator("details[data-dashboard-disclosure=as-needed]");
            as_needed
                .locator("summary")
                .press("Enter", None)
                .await
                .unwrap();
            choose(page, ALPHA).await;
            wait_for_request(page, "heldReads", 1).await;
            selected(page, "all").await;
            assert_eq!(page.url(), everyone);
            assert_actions_paused(page).await;
            expect(page.get_by_role(AriaRole::Heading, harness::named(ALPHA_MEDICINE)).first())
                .to_be_visible().await.unwrap();
            expect(
                page.get_by_role(AriaRole::Status, None)
                    .filter(FilterOptions::default().has_text("Switching")),
            )
            .to_be_visible()
            .await
            .unwrap();

            choose(page, "all").await;
            release(page, "heldReads", 0, "ok").await;
            selected(page, "all").await;
            assert_eq!(page.url(), everyone);
            assert_same_document(page).await;

            choose(page, ALPHA).await;
            wait_for_request(page, "heldReads", 2).await;
            choose(page, BETA).await;
            release(page, "heldReads", 2, "ok").await;
            selected(page, BETA).await;
            expect(trigger.locator(artwork("flower"))).to_be_visible().await.unwrap();
            expect(trigger.clone()).to_be_focused().await.unwrap();
            assert_eq!(page.url(), beta);
            release(page, "heldReads", 1, "denied").await;
            selected(page, BETA).await;
            let tray = page.locator("[data-dashboard-next-action]");
            let target = tray.locator("[data-dashboard-action]").get_attribute("data-dose-form-url")
                .await.unwrap().unwrap();
            assert!(target.contains(&format!("record_person_id={BETA}&")));
            assert!(target.contains(&format!("record_source_id={}&", beta_schedule.id)));
            assert_same_document(page).await;

            choose(page, ALPHA).await;
            release(page, "heldReads", 3, "ok").await;
            selected(page, ALPHA).await;
            expect(trigger.locator(artwork("flower"))).to_be_visible().await.unwrap();
            assert_eq!(page.url(), alpha);
            assert!(as_needed.get_attribute("open").await.unwrap().is_none());

            page.evaluate::<()>("() => history.back()", None::<()>)
                .await
                .unwrap();
            wait_for_request(page, "heldReads", 5).await;
            selected(page, ALPHA).await;
            assert_actions_paused(page).await;
            release(page, "heldReads", 4, "server").await;
            let retry = page.get_by_role(AriaRole::Button, harness::named("Retry"));
            expect(retry.clone()).to_be_visible().await.unwrap();
            expect_page(page).to_have_url(&alpha).await.unwrap();
            selected(page, ALPHA).await;

            retry.press("Enter", None).await.unwrap();
            release(page, "heldReads", 5, "ok").await;
            selected(page, BETA).await;
            assert_eq!(page.url(), beta);
            page.evaluate::<()>("() => history.forward()", None::<()>)
                .await
                .unwrap();
            release(page, "heldReads", 6, "ok").await;
            selected(page, ALPHA).await;
            assert_eq!(page.url(), alpha);

            choose(page, BETA).await;
            wait_for_request(page, "heldReads", 8).await;
            choose(page, "all").await;
            page.evaluate::<()>("() => { window.scrollTo({top: 60, behavior: 'instant'}); window.switchScroll = scrollY; }", None::<()>).await.unwrap();
            release(page, "heldReads", 8, "ok").await;
            release(page, "heldReads", 7, "ok").await;
            selected(page, "all").await;
            assert!(page.evaluate::<bool>("() => window.switchScroll > 0 && Math.abs(window.switchScroll - scrollY) < 1", None::<()>).await.unwrap());
            assert_same_document(page).await;
            assert_eq!(page.url(), everyone);

            choose(page, ALPHA).await;
            release(page, "heldReads", 9, "malformed").await;
            expect(retry.clone()).to_be_visible().await.unwrap();
            retry.press("Enter", None).await.unwrap();
            release(page, "heldReads", 10, "lost").await;
            expect(retry.clone()).to_be_visible().await.unwrap();
            selected(page, "all").await;
            assert_eq!(page.url(), everyone);
            page.reload(None).await.unwrap();
            selected(page, "all").await;
            assert_eq!(page.url(), everyone);
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_person_selector_restores_history_after_skip_link_without_navigation_api() {
    harness::journey(MOBILE, |journey| {
        Box::pin(async move {
            harness::sign_in(journey).await;
            let page = &journey.page;
            page.add_init_script(
                "Object.defineProperty(window, 'navigation', { value: undefined });",
            )
            .await
            .unwrap();
            let alpha = url(journey, ALPHA);
            let beta = url(journey, BETA);
            page.goto(&alpha, None).await.unwrap();
            install_fetch_gates(page).await;
            page.locator("a.skip-link")
                .press("Enter", None)
                .await
                .unwrap();
            let skipped = format!("{alpha}#main");
            expect_page(page).to_have_url(&skipped).await.unwrap();
            choose(page, BETA).await;
            release(page, "heldReads", 0, "ok").await;
            expect_page(page).to_have_url(&beta).await.unwrap();
            page.evaluate::<()>("() => history.back()", None::<()>)
                .await
                .unwrap();
            release(page, "heldReads", 1, "server").await;
            let retry = page.get_by_role(AriaRole::Button, harness::named("Retry"));
            expect(retry.clone()).to_be_visible().await.unwrap();
            expect_page(page).to_have_url(&beta).await.unwrap();
            expect(chooser(page).locator("summary"))
                .to_contain_text("Synthetic minor")
                .await
                .unwrap();
            expect(page.locator("[data-dashboard-dose-content]"))
                .to_be_visible()
                .await
                .unwrap();
            retry.press("Enter", None).await.unwrap();
            release(page, "heldReads", 2, "ok").await;
            expect_page(page).to_have_url(&skipped).await.unwrap();
            expect(chooser(page).locator("summary"))
                .to_contain_text("Synthetic adult")
                .await
                .unwrap();
            page.evaluate::<()>("() => history.back()", None::<()>)
                .await
                .unwrap();
            expect_page(page).to_have_url(&alpha).await.unwrap();
            page.evaluate::<()>("() => history.forward()", None::<()>)
                .await
                .unwrap();
            expect_page(page).to_have_url(&skipped).await.unwrap();
            let reads: usize = page
                .evaluate("() => window.heldReads.length", None::<()>)
                .await
                .unwrap();
            assert_eq!(reads, 3);
            assert_same_document(page).await;
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_person_selector_preserves_history_after_abandoning_retry() {
    interrupted_back_navigation(false).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_person_selector_preserves_history_after_reselection_during_back() {
    interrupted_back_navigation(true).await;
}

async fn interrupted_back_navigation(reselect: bool) {
    harness::journey(MOBILE, |journey| {
        Box::pin(async move {
            seed_medication(journey, 80051, ALPHA_MEDICINE).await;
            seed_medication(journey, 80052, BETA_MEDICINE).await;
            seed_schedule(journey, 80051, 73001, &["00:00".into()]).await;
            seed_schedule(journey, 80052, 73002, &["00:00".into()]).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            let everyone = url(journey, "all");
            let alpha = url(journey, ALPHA);
            let beta = url(journey, BETA);
            page.goto(&everyone, None).await.unwrap();
            install_fetch_gates(page).await;
            choose(page, ALPHA).await;
            release(page, "heldReads", 0, "ok").await;
            selected(page, ALPHA).await;
            choose(page, BETA).await;
            release(page, "heldReads", 1, "ok").await;
            selected(page, BETA).await;

            page.evaluate::<()>("() => history.back()", None::<()>)
                .await
                .unwrap();
            wait_for_request(page, "heldReads", 3).await;
            expect_page(page).to_have_url(&alpha).await.unwrap();
            if reselect {
                choose(page, BETA).await;
                release(page, "heldReads", 2, "ok").await;
            } else {
                release(page, "heldReads", 2, "server").await;
                expect(page.get_by_role(AriaRole::Button, harness::named("Retry")))
                    .to_be_visible()
                    .await
                    .unwrap();
            }
            expect_page(page).to_have_url(&beta).await.unwrap();
            selected(page, BETA).await;

            for (index, (direction, person, target)) in [
                ("back", ALPHA, &alpha),
                ("back", "all", &everyone),
                ("forward", ALPHA, &alpha),
                ("forward", BETA, &beta),
            ]
            .into_iter()
            .enumerate()
            {
                page.evaluate::<()>(&format!("() => history.{direction}()"), None::<()>)
                    .await
                    .unwrap();
                expect_page(page).to_have_url(target).await.unwrap();
                release(page, "heldReads", index + 3, "ok").await;
                selected(page, person).await;
                assert_same_document(page).await;
            }
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_person_selector_history_reads_the_server_default_and_grouping() {
    harness::journey(MOBILE, |journey| {
        Box::pin(async move {
            harness::sign_in(journey).await;
            let page = &journey.page;
            let implicit = format!(
                "{}/households/persistence-fixture/dashboard?dashboard_grouping=time",
                journey.origin
            );
            let beta = url(journey, BETA);
            page.goto(&implicit, None).await.unwrap();
            install_fetch_gates(page).await;
            choose(page, BETA).await;
            release(page, "heldReads", 0, "ok").await;
            expect_page(page).to_have_url(&beta).await.unwrap();

            page.evaluate::<()>("() => history.back()", None::<()>)
                .await
                .unwrap();
            release(page, "heldReads", 1, "ok").await;
            expect_page(page).to_have_url(&implicit).await.unwrap();
            expect(
                chooser(page).locator(format!("a[data-person-id='{ALPHA}'][aria-current='true']")),
            )
            .to_have_count(1)
            .await
            .unwrap();

            page.evaluate::<()>(
                r#"() => {
            const time = location.href;
            const byPerson = new URL(time);
            byPerson.searchParams.set('dashboard_grouping', 'person');
            history.replaceState(history.state, '', byPerson);
            history.pushState(history.state, '', time);
            history.back();
        }"#,
                None::<()>,
            )
            .await
            .unwrap();
            release(page, "heldReads", 2, "ok").await;
            expect(
                chooser(page).locator(format!("a[data-person-id='{ALPHA}'][aria-current='true']")),
            )
            .to_have_attribute(
                "href",
                &format!("/households/persistence-fixture/dashboard?dashboard_person_id={ALPHA}&dashboard_grouping=person"),
            )
            .await
            .unwrap();
            assert_same_document(page).await;
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_person_selector_uses_native_access_handoff() {
    harness::journey(MOBILE, |journey| {
        Box::pin(async move {
            harness::sign_in(journey).await;
            let page = &journey.page;
            let alpha = url(journey, ALPHA);
            let beta = url(journey, BETA);
            page.goto(&alpha, None).await.unwrap();
            install_fetch_gates(page).await;
            choose(page, BETA).await;
            release(page, "heldReads", 0, "different-viewer").await;
            expect_page(page).to_have_url(&beta).await.unwrap();
            page.wait_for_function("() => document.readyState === 'complete'", None)
                .await
                .unwrap();
            assert!(
                page.evaluate::<bool>("() => !window.originalHeader", None::<()>)
                    .await
                    .unwrap()
            );

            install_fetch_gates(page).await;
            choose(page, ALPHA).await;
            wait_for_request(page, "heldReads", 1).await;
            page.context().unwrap().clear_cookies(None).await.unwrap();
            release(page, "heldReads", 0, "ok").await;
            expect_page(page)
                .to_have_url(&format!("{}/login", journey.origin))
                .await
                .unwrap();
            expect(page.locator("#dashboard"))
                .to_be_hidden()
                .await
                .unwrap();

            harness::sign_in(journey).await;
            page.goto(&alpha, None).await.unwrap();
            install_fetch_gates(page).await;
            choose(page, BETA).await;
            wait_for_request(page, "heldReads", 1).await;
            let mut membership = household_memberships::Entity::find()
                .filter(household_memberships::Column::HouseholdId.eq(72001))
                .filter(household_memberships::Column::PersonId.eq(73002))
                .one(&journey.admin)
                .await
                .unwrap()
                .unwrap()
                .into_active_model();
            membership.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
            membership.status = Set("revoked".into());
            membership.update(&journey.admin).await.unwrap();
            release(page, "heldReads", 0, "ok").await;
            expect_page(page).to_have_url(&beta).await.unwrap();
            expect(page.locator("#dashboard"))
                .to_have_count(0)
                .await
                .unwrap();

            page.goto(&format!("{alpha}#main"), None).await.unwrap();
            install_fetch_gates(page).await;
            page.evaluate::<()>(
                "() => { dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true })); }",
                None::<()>,
            )
            .await
            .unwrap();
            expect(page.locator("#dashboard"))
                .to_be_hidden()
                .await
                .unwrap();
            page.evaluate::<()>(
                "() => { dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true })); }",
                None::<()>,
            )
            .await
            .unwrap();
            expect(page.locator("#dashboard"))
                .to_be_visible()
                .await
                .unwrap();
            assert!(
                page.evaluate::<bool>("() => !window.originalHeader", None::<()>)
                    .await
                    .unwrap()
            );
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_person_selector_keeps_history_and_in_flight_dose_targets_together() {
    dose_overlapping_history(false, "ok").await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_person_selector_keeps_a_late_dose_refresh_out_of_new_history() {
    dose_overlapping_history(true, "ok").await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_person_selector_retains_recovery_after_an_uncertain_write() {
    dose_overlapping_history(true, "recorded-lost").await;
    dose_overlapping_history(false, "recorded-lost").await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_person_selector_shows_rejected_dose_after_history_switch() {
    dose_overlapping_history(false, "rejected").await;
}

async fn dose_overlapping_history(after_post: bool, outcome: &'static str) {
    let uncertain = outcome == "recorded-lost";
    let rejected = outcome == "rejected";
    harness::journey(MOBILE, |journey| Box::pin(async move {
        seed_medication(journey, 80053, ALPHA_MEDICINE).await;
        seed_medication(journey, 80054, BETA_MEDICINE).await;
        let alpha_schedule = seed_schedule(journey, 80053, 73001, &["00:00".into()]).await;
        let beta_schedule = seed_schedule(journey, 80054, 73002, &["00:00".into()]).await;
        harness::sign_in(journey).await;
        let page = &journey.page;
        let alpha = url(journey, ALPHA);
        let beta = url(journey, BETA);
        page.goto(&alpha, None).await.unwrap();

        let action = |source: i64| page.locator(format!("button[data-dashboard-action][data-dose-form-url*='record_source_id={source}&']:visible")).first();
        action(alpha_schedule.id).press("Enter", None).await.unwrap();
        let dialog = page.locator("#record-dose-dialog");
        let form = dialog.locator("form[data-dose-form]");
        expect(form.clone()).to_be_visible().await.unwrap();
        install_fetch_gates(page).await;
        page.evaluate::<()>("other => { const recording = location.href; history.replaceState(history.state, '', other); history.pushState(history.state, '', recording); }", Some(&beta)).await.unwrap();

        if rejected {
            form.locator("[name=record_occurrence_key]")
                .evaluate::<()>("input => { input.value = 'invalid'; }", None::<()>)
                .await.unwrap();
        }
        form.locator("button[type=submit]").press("Enter", None).await.unwrap();
        wait_for_request(page, "heldWrites", 1).await;
        if after_post {
            release(page, "heldWrites", 0, if uncertain {outcome} else {"hold-body"}).await;
            if uncertain {
                expect(dialog.locator("[data-dashboard-dose-notice]")).to_be_visible().await.unwrap();
            } else {
                wait_for_request(page, "heldBodies", 1).await;
                expect(dialog.clone()).to_be_hidden().await.unwrap();
                expect(page.locator("[data-dashboard-dose-fallback] [data-dashboard-dose-notice]"))
                    .to_have_text("Dose recorded.")
                    .await.unwrap();
            }
        }
        page.evaluate::<()>("() => history.back()", None::<()>).await.unwrap();
        expect_page(page).to_have_url(&beta).await.unwrap();
        expect(page.locator("[data-dashboard-dose-content]")).to_have_attribute("aria-busy", "true").await.unwrap();
        selected(page, ALPHA).await;
        assert_actions_paused(page).await;
        if after_post && !uncertain {
            wait_for_request(page, "heldReads", 1).await;
            release(page, "heldBodies", 0, "ok").await;
        } else if !after_post {
            release(page, "heldWrites", 0, outcome).await;
        }
        let writes: usize = page.evaluate("() => window.heldWrites.length", None::<()>).await.unwrap();
        assert_eq!(writes, 1);
        release(page, "heldReads", 0, "ok").await;
        selected(page, BETA).await;
        expect(dialog).to_be_hidden().await.unwrap();
        assert_eq!(page.url(), beta);
        assert_same_document(page).await;
        if rejected {
            let notice = page.get_by_role(AriaRole::Alert, None).filter(FilterOptions::default().has_text("previous view"));
            expect(notice.clone()).to_be_visible().await.unwrap();
            expect(notice).to_have_text("The dose from the previous view could not be recorded.").await.unwrap();
            let takes = medication_takes::Entity::find()
                .filter(medication_takes::Column::ScheduleId.is_in([alpha_schedule.id, beta_schedule.id]))
                .all(&journey.admin).await.unwrap();
            assert!(takes.is_empty());
            return;
        }
        if uncertain {
            let notice = page.get_by_role(AriaRole::Alert, None).filter(FilterOptions::default().has_text("dose from the previous view"));
            expect(notice.clone()).to_be_visible().await.unwrap();
            let recovery = notice.get_by_role(AriaRole::Link, harness::named("Refresh previous dashboard"));
            expect(recovery.clone()).to_have_attribute("href", &alpha).await.unwrap();
            assert_actions_paused(page).await;
            recovery.press("Enter", None).await.unwrap();
            expect_page(page).to_have_url(&alpha).await.unwrap();
            let takes = medication_takes::Entity::find()
                .filter(medication_takes::Column::ScheduleId.eq(alpha_schedule.id))
                .all(&journey.admin).await.unwrap();
            assert_eq!(takes.len(), 1);
            return;
        }
        expect(page.locator("[data-dashboard-dose-fallback] [data-dashboard-dose-notice]")).to_have_count(0).await.unwrap();

        action(beta_schedule.id).press("Enter", None).await.unwrap();
        expect(form.clone()).to_be_visible().await.unwrap();
        expect(form.locator("[name='dashboard_person_id']")).to_have_value(BETA).await.unwrap();
        form.locator("button[type=submit]").press("Enter", None).await.unwrap();
        release(page, "heldWrites", 1, "ok").await;
        assert_eq!(page.evaluate::<usize>("() => window.heldReads.length", None::<()>).await.unwrap(),1);
        expect(page.locator("#dashboard").get_by_text("Dose recorded.", true)).to_be_visible().await.unwrap();
        for (schedule, medication) in [(alpha_schedule.id, 80053), (beta_schedule.id, 80054)] {
            let takes = medication_takes::Entity::find()
                .filter(medication_takes::Column::ScheduleId.eq(schedule))
                .all(&journey.admin).await.unwrap();
            assert_eq!(takes.len(), 1);
            assert_eq!(takes[0].taken_from_medication_id, Some(medication));
        }
    })).await;
}
