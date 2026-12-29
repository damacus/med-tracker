use crate::{
    accessibility_level_a::{assert_no_violations, audit},
    harness::{self, named},
};
use med_tracker::models::entities::membership as household_membership;
use playwright_rs::{
    expect, expect_page,
    protocol::{Animations, AriaRole, Page, ScreenshotOptions, Viewport},
};
use sea_orm::{ActiveModelTrait, EntityTrait, Set};

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn inventory_card_actions_keep_keyboard_order_and_filtered_destination() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 900,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let inventory = "/households/persistence-fixture/medications";
                let medication = format!("{inventory}/80001");
                page.goto(
                    &format!("{}{inventory}?location_id=79001", journey.origin),
                    None,
                )
                .await
                .unwrap();

                let card = page.get_by_role(AriaRole::Article, named("Synthetic tablets"));
                let view = card.get_by_role(AriaRole::Link, named("View Synthetic tablets"));
                let move_stock = card.get_by_role(AriaRole::Link, named("Move Synthetic tablets"));
                let edit = card.get_by_role(AriaRole::Link, named("Edit Synthetic tablets"));
                let refill = card.get_by_role(AriaRole::Link, named("Refill Synthetic tablets"));

                expect(view.clone()).to_be_visible().await.unwrap();
                expect(move_stock.clone())
                    .to_have_attribute(
                        "href",
                        &format!("{medication}/move?filter_location_id=79001"),
                    )
                    .await
                    .unwrap();
                expect(edit.clone())
                    .to_have_attribute("href", &format!("{medication}/edit"))
                    .await
                    .unwrap();
                expect(refill.clone())
                    .to_have_attribute("href", &format!("{medication}?refill=true"))
                    .await
                    .unwrap();

                for (size, width) in [("desktop", 1440), ("mobile", 390)] {
                    page.set_viewport_size(Viewport { width, height: 900 })
                        .await
                        .unwrap();
                    for theme in ["light", "dark"] {
                        harness::device_appearance(page, theme).await;
                        view.press("Tab", None).await.unwrap();
                        expect(move_stock.clone()).to_be_focused().await.unwrap();
                        capture(page, "inventory-card-actions", &format!("{size}-{theme}")).await;
                        move_stock.press("Tab", None).await.unwrap();
                        expect(edit.clone()).to_be_focused().await.unwrap();
                        edit.press("Tab", None).await.unwrap();
                        expect(refill.clone()).to_be_focused().await.unwrap();
                    }
                }

                view.press("Enter", None).await.unwrap();
                expect_page(page)
                    .to_have_url(&format!(
                        "{}{medication}?filter_location_id=79001",
                        journey.origin
                    ))
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Synthetic tablets")))
                    .to_be_visible()
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn repeated_hour_dose_records_both_named_zone_offsets() {
    use med_tracker::models::_entities::{accounts, medication_takes};
    use sea_orm::{ColumnTrait, QueryFilter};

    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                accounts::ActiveModel {
                    id: Set(71001),
                    preferences: Set(serde_json::json!({"time_zone":"Europe/London"})),
                    ..Default::default()
                }
                .update(&journey.admin)
                .await
                .unwrap();
                harness::sign_in(journey).await;
                let page = &journey.page;
                let clock: chrono::DateTime<chrono::Utc> = "2025-10-26T03:00:00Z".parse().unwrap();
                page.clock()
                    .unwrap()
                    .set_fixed_time(clock.timestamp_millis().try_into().unwrap())
                    .await
                    .unwrap();
                for (size, width, offset, utc) in [
                    ("desktop", 1440, "+01:00", "2025-10-26T00:30:00"),
                    ("mobile", 390, "+00:00", "2025-10-26T01:30:00"),
                ] {
                    page.set_viewport_size(Viewport { width, height: 844 })
                        .await
                        .unwrap();
                    page.goto(
                        &format!(
                            "{}/households/persistence-fixture/medications/80001",
                            journey.origin
                        ),
                        None,
                    )
                    .await
                    .unwrap();
                    page.locator("[data-dialog-open='record-dose-dialog']")
                        .click(None)
                        .await
                        .unwrap();
                    let form = page.locator("form[data-dose-form]").first();
                    let time = form.locator("[name=taken_at]");
                    time.fill("2025-10-26T01:30", None).await.unwrap();
                    time.press("Tab", None).await.unwrap();
                    let choice = form.locator("select[name=taken_at_offset]");
                    expect(choice.clone()).to_be_visible().await.unwrap();
                    expect(form.locator("[type=submit]"))
                        .to_be_disabled()
                        .await
                        .unwrap();
                    expect(choice.locator("option").nth(1))
                        .to_have_text("First occurrence (UTC+01:00)")
                        .await
                        .unwrap();
                    expect(choice.locator("option").nth(2))
                        .to_have_text("Second occurrence (UTC+00:00)")
                        .await
                        .unwrap();
                    if size == "desktop" {
                        let fallback: serde_json::Value = page.evaluate(r#"async () => {
                            const form = document.querySelector('form[data-dose-form]');
                            const body = new URLSearchParams(new FormData(form));
                            body.delete('taken_at_offset');
                            const response = await fetch(form.action, {method: 'POST', body});
                            const doc = new DOMParser().parseFromString(await response.text(), 'text/html');
                            const choice = doc.querySelector('select[name=taken_at_offset][data-dialog-error-focus]');
                            return [response.status, ...Array.from(choice.options, option => option.text)];
                        }"#, None::<&()>).await.unwrap();
                        assert_eq!(fallback, serde_json::json!([422, "Choose the UTC offset",
                            "First occurrence (UTC+01:00)", "Second occurrence (UTC+00:00)"]));
                    }
                    choice.select_option(offset, None).await.unwrap();
                    expect(form.locator("[type=submit]"))
                        .to_be_enabled()
                        .await
                        .unwrap();
                    form.locator("[name=record_mode]")
                        .check(None)
                        .await
                        .unwrap();
                    capture(page, "repeated-hour", size).await;
                    form.locator("[type=submit]").click(None).await.unwrap();
                    expect(page.locator("#record-dose-dialog"))
                        .to_be_hidden()
                        .await
                        .unwrap();
                    let saved = medication_takes::Entity::find()
                        .filter(
                            medication_takes::Column::TakenAt
                                .eq(utc.parse::<chrono::NaiveDateTime>().unwrap()),
                        )
                        .filter(medication_takes::Column::HouseholdId.eq(72001))
                        .one(&journey.admin)
                        .await
                        .unwrap();
                    assert!(saved.is_some(), "{offset} dose must be stored at {utc} UTC");
                }
            })
        },
    )
    .await;
}

async fn capture(page: &Page, name: &str, size: &str) {
    let directory = std::path::Path::new("docs/screenshots/medication-management");
    std::fs::create_dir_all(directory).unwrap();
    let full_page = page
        .evaluate::<bool>("() => !document.querySelector('dialog[open]')", None::<()>)
        .await
        .unwrap();
    if full_page {
        page.evaluate::<bool>("() => { window.scrollTo(0, 0); return true; }", None::<()>)
            .await
            .unwrap();
    }
    page.screenshot_to_file(
        &directory.join(format!("{name}-{size}.png")),
        ScreenshotOptions::builder()
            .animations(Animations::Disabled)
            .full_page(full_page)
            .build(),
    )
    .await
    .unwrap();
    assert!(
        !page
            .evaluate::<bool>(
                "() => document.documentElement.scrollWidth > innerWidth",
                None::<()>
            )
            .await
            .unwrap()
    );
    assert_no_violations(&[audit(page, &format!("{name}-{size}")).await]);
}

async fn management(viewport: Viewport, size: &'static str) {
    harness::journey(viewport, |journey| {
        Box::pin(async move {
            harness::sign_in(journey).await;
            let page = &journey.page;
            let path = format!(
                "{}/households/persistence-fixture/medications/80001",
                journey.origin
            );
            page.goto(&format!("{path}/edit?medication_panel=1"), None).await.unwrap();
            expect(page.locator("main #medication-form")).to_be_visible().await.unwrap();
            page.goto(&path, None).await.unwrap();
            capture(page, "medicine", size).await;
            let mut budget = crate::interaction::Interaction::observe(journey).await;
            page.get_by_role(AriaRole::Button, named("Update stock"))
                .click(None)
                .await
                .unwrap();
            let stock = page.get_by_role(AriaRole::Dialog, named("Update stock"));
            expect(stock.clone()).to_be_visible().await.unwrap();
            capture(page, "stock-received", size).await;
            page.keyboard().press("Escape", None).await.unwrap();
            expect(page.get_by_role(AriaRole::Button, named("Update stock")))
                .to_be_focused()
                .await
                .unwrap();
            page.get_by_role(AriaRole::Button, named("Update stock"))
                .click(None)
                .await
                .unwrap();
            stock
                .get_by_label("Quantity to add", true)
                .fill("3", None)
                .await
                .unwrap();
            stock
                .get_by_role(AriaRole::Button, named("Add stock"))
                .click(None)
                .await
                .unwrap();
            expect(page.locator("[data-testid='current-supply']"))
                .to_contain_text("13")
                .await
                .unwrap();
            page.get_by_role(AriaRole::Button, named("Update stock"))
                .click(None)
                .await
                .unwrap();
            stock
                .get_by_label("What changed?", true)
                .select_option("counted", None)
                .await
                .unwrap();
            capture(page, "stock-counted", size).await;
            stock
                .get_by_label("New stock quantity", true)
                .fill("7", None)
                .await
                .unwrap();
            stock
                .get_by_label("Reason", true)
                .fill("Synthetic count", None)
                .await
                .unwrap();
            stock
                .get_by_role(AriaRole::Button, named("Adjust stock"))
                .click(None)
                .await
                .unwrap();
            expect(page.locator("[data-testid='current-supply']"))
                .to_contain_text("7")
                .await
                .unwrap();
            let (panels, mut responses) = tokio::sync::mpsc::unbounded_channel();
            page.on_response(move |response| {
                let url = url::Url::parse(response.url()).unwrap();
                let path = url.path();
                if response.status() == 200 && (path.ends_with("/edit") || path.ends_with("/move") || path.ends_with("/dosage_options") || path.ends_with("/dosage_options/new") || path.ends_with("/locations/new")) {
                    let _ = panels.send(response);
                }
                async { Ok(()) }
            }).await.unwrap();
            page.get_by_role(AriaRole::Link, named("Edit Medication"))
                .click(None)
                .await
                .unwrap();
            expect(page.locator("[data-medication-inline] #medication-form"))
                .to_be_visible()
                .await
                .unwrap();
            assert_eq!(page.url(), path);
            capture(page, "edit", size).await;
            panel_response(&mut responses, "edit", 4500).await;
            page.locator("[data-medication-inline] #friendly_name")
                .fill("Updated tablets", None)
                .await
                .unwrap();
            budget.begin();
            page.get_by_role(AriaRole::Button, named("Save Medication"))
                .click(None)
                .await
                .unwrap();
            expect(page.locator("main h1"))
                .to_contain_text("Updated tablets")
                .await
                .unwrap();
            budget.assert_save(journey, "edit medicine", true, 81).await;
            page.get_by_role(AriaRole::Link, named("Edit Medication"))
                .click(None)
                .await
                .unwrap();
            page.get_by_role(AriaRole::Button, named("Delete Medication"))
                .click(None)
                .await
                .unwrap();
            capture(page, "delete-confirmation", size).await;
            panel_response(&mut responses, "edit again", 4500).await;
            page.get_by_role(AriaRole::Dialog, named("Delete Medication"))
                .get_by_role(AriaRole::Button, named("Cancel"))
                .click(None)
                .await
                .unwrap();
            page.locator("[data-medication-inline] [data-medication-cancel]")
                .click(None)
                .await
                .unwrap();
            page.get_by_role(AriaRole::Link, named("Move Medication"))
                .click(None)
                .await
                .unwrap();
            expect(page.locator("[data-medication-move-dialog] #medication-move-form"))
                .to_be_visible()
                .await
                .unwrap();
            assert_eq!(page.url(), path);
            capture(page, "move", size).await;
            page.locator("[data-medication-move-dialog] [data-medication-close]")
                .click(None)
                .await
                .unwrap();
            page.get_by_role(AriaRole::Link, named("Manage Dose Options"))
                .click(None)
                .await
                .unwrap();
            expect(page.locator("[data-dose-options-card]"))
                .to_be_visible()
                .await
                .unwrap();
            expect(page.locator("[data-medication-options] [data-dose-options-list]"))
                .to_be_visible()
                .await
                .unwrap();
            assert!(page.evaluate::<bool>("() => { const card = document.querySelector('[data-dose-options-card]'); return card.querySelectorAll('h2').length === 1 && card.querySelector('[data-dose-options-summary]').hidden && card.querySelector('[data-medication-panel=options]').hidden && !card.querySelector('details'); }", None::<()>).await.unwrap());
            assert!(page.evaluate::<bool>("() => document.querySelector('[data-medication-options] a').tabIndex === 0", None::<()>).await.unwrap());
            capture(page, "dose-options", size).await;
            panel_response(&mut responses, "move", 2600).await;
            panel_response(&mut responses, "options", 900).await;
            page.locator("[data-medication-options]")
                .get_by_role(AriaRole::Link, named("Add dose option"))
                .click(None)
                .await
                .unwrap();
            expect(page.locator("[data-medication-options] form"))
                .to_be_visible()
                .await
                .unwrap();
            for theme in ["light", "dark"] {
                harness::device_appearance(page, theme).await;
                capture(page, "dose-option-add", &format!("{size}-{theme}")).await;
            }
            harness::device_appearance(page, "light").await;
            panel_response(&mut responses, "new option", 5500).await;
            let (later, mut more) = tokio::sync::mpsc::unbounded_channel();
            page.on_response(move |response| {
                let url = url::Url::parse(response.url()).unwrap();
                if response.status() == 200 && (url.path().ends_with("/move") || url.path().ends_with("/locations/new") || (url.path().contains("/dosage_options/") && url.path().ends_with("/edit"))) {
                    let _ = later.send(response);
                }
                async { Ok(()) }
            }).await.unwrap();
            assert_eq!(page.url(), path);
            let panel = page.locator("[data-medication-options]");
            panel
                .get_by_label("Amount", true)
                .fill("1", None)
                .await
                .unwrap();
            panel
                .get_by_label("Unit", true)
                .select_option("tablet", None)
                .await
                .unwrap();
            panel
                .get_by_label("Description", true)
                .fill("Synthetic option", None)
                .await
                .unwrap();
            panel
                .get_by_label("Current Supply", true)
                .fill("12", None)
                .await
                .unwrap();
            page.evaluate::<()>(r#"() => {
                history.replaceState(null, '', '?filter_category=tablets');
                document.addEventListener('submit', () => {
                    document.querySelector('[data-dialog-open="refill-inventory-dialog"]').click();
                    window.openedDuringSave = document.querySelector('[data-stock-dialog]').open;
                }, { once: true });
            }"#, None::<()>).await.unwrap();
            budget.begin();
            panel
                .get_by_role(AriaRole::Button, named("Save Dose Option"))
                .click(None)
                .await
                .unwrap();
            expect(panel.clone())
                .to_contain_text("Synthetic option")
                .await
                .unwrap();
            budget.assert_save(journey, "create option", false, 77).await;
            assert!(!page.evaluate::<bool>("() => window.openedDuringSave", None::<()>).await.unwrap());
            assert!(page.evaluate::<bool>(r#"() => new URL(document.querySelector('[data-medication-panel="move"]').href).searchParams.get('filter_category') === 'tablets'"#, None::<()>).await.unwrap());
            page.evaluate::<()>("() => history.replaceState(null, '', location.pathname)", None::<()>).await.unwrap();
            page.get_by_role(AriaRole::Button, named("Update stock"))
                .click(None)
                .await
                .unwrap();
            stock
                .get_by_label("What changed?", true)
                .select_option("counted", None)
                .await
                .unwrap();
            capture(page, "stock-option-count", size).await;
            stock
                .locator("[data-medication-panel='options']")
                .click(None)
                .await
                .unwrap();
            panel_response(&mut more, "edit option", 5500).await;
            expect(panel.get_by_label("Description", true))
                .to_have_value("Synthetic option")
                .await
                .unwrap();
            panel
                .get_by_label("Current Supply", true)
                .fill("11", None)
                .await
                .unwrap();
            panel
                .get_by_label("Description", true)
                .fill("Updated option", None)
                .await
                .unwrap();
            budget.begin();
            panel
                .get_by_role(AriaRole::Button, named("Save Dose Option"))
                .click(None)
                .await
                .unwrap();
            expect(panel.clone())
                .to_contain_text("Updated option")
                .await
                .unwrap();
            expect(page.locator("[data-testid='current-supply']"))
                .to_contain_text("11")
                .await
                .unwrap();
            budget.assert_save(journey, "update option", false, 87).await;
            for theme in ["light", "dark"] {
                harness::device_appearance(page, theme).await;
                capture(page, "dose-option-list", &format!("{size}-{theme}")).await;
            }
            let edit_option = panel.get_by_role(
                AriaRole::Link,
                named("Edit dose option 1 for 1.0 tablet, daily (Updated option)"),
            );
            let delete_option = panel.get_by_role(
                AriaRole::Button,
                named("Delete dose option 1 for 1.0 tablet, daily (Updated option)"),
            );
            edit_option.press("Tab", None).await.unwrap();
            expect(delete_option.clone()).to_be_focused().await.unwrap();
            delete_option.press("Enter", None).await.unwrap();
            let confirmation = panel.get_by_role(AriaRole::Dialog, named("Delete Dose Option"));
            expect(confirmation.clone()).to_be_visible().await.unwrap();
            for theme in ["light", "dark"] {
                harness::device_appearance(page, theme).await;
                capture(page, "dose-option-delete", &format!("{size}-{theme}")).await;
            }
            harness::device_appearance(page, "light").await;
            expect(confirmation.clone())
                .to_contain_text("1.0 tablet, daily (Updated option)")
                .await
                .unwrap();
            let cancel = confirmation.get_by_role(AriaRole::Button, named("Cancel"));
            expect(cancel).to_be_focused().await.unwrap();
            page.keyboard().press("Escape", None).await.unwrap();
            expect(confirmation.clone()).to_be_hidden().await.unwrap();
            expect(delete_option.clone()).to_be_focused().await.unwrap();
            expect(panel.clone())
                .to_contain_text("Updated option")
                .await
                .unwrap();
            delete_option.press("Enter", None).await.unwrap();
            budget.begin();
            confirmation
                .get_by_role(AriaRole::Button, named("Delete"))
                .click(None)
                .await
                .unwrap();
            expect(panel.clone())
                .to_contain_text("No dose options yet.")
                .await
                .unwrap();
            budget.assert_save(journey, "delete option", false, 88).await;
            panel
                .locator("[data-medication-cancel]")
                .click(None)
                .await
                .unwrap();
            expect(page.locator("[data-dose-options-summary]"))
                .to_be_visible()
                .await
                .unwrap();
            expect(page.get_by_role(AriaRole::Link, named("Manage Dose Options")))
                .to_be_focused()
                .await
                .unwrap();
            page.get_by_role(AriaRole::Link, named("Move Medication"))
                .click(None)
                .await
                .unwrap();
            let moving = page.locator("[data-medication-move-dialog]");
            moving
                .get_by_role(AriaRole::Link, named("Add Location"))
                .click(None)
                .await
                .unwrap();
            expect(moving.locator("#location-form"))
                .to_be_visible()
                .await
                .unwrap();
            capture(page, "new-location", size).await;
            panel_response(&mut more, "move again", 2600).await;
            panel_response(&mut more, "new location", 1600).await;

            moving
                .get_by_label("Name", true)
                .fill("Synthetic destination", None)
                .await
                .unwrap();
            moving
                .get_by_role(AriaRole::Button, named("Save Location"))
                .click(None)
                .await
                .unwrap();
            panel_response(&mut more, "return to move", 2600).await;
            expect(moving.locator("#medication-move-form"))
                .to_be_visible()
                .await
                .unwrap();
            budget.begin();
            moving
                .get_by_role(AriaRole::Button, named("Move Medication"))
                .click(None)
                .await
                .unwrap();
            expect(page.locator("main"))
                .to_contain_text("Moved Updated tablets")
                .await
                .unwrap();
            expect(page.locator("[data-testid='current-supply']"))
                .to_contain_text("Untracked")
                .await
                .unwrap();
            budget.assert_save(journey, "move medicine", true, 82).await;
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn medication_management_desktop() {
    management(
        Viewport {
            width: 1440,
            height: 1000,
        },
        "desktop",
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn medication_management_mobile() {
    management(
        Viewport {
            width: 390,
            height: 844,
        },
        "mobile",
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn medication_management_distinguishes_matching_dose_options() {
    use med_tracker::models::entities::dosage;
    use sea_orm::prelude::Decimal;

    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let now = chrono::Utc::now().naive_utc();
                for id in [89001, 89002] {
                    dosage::ActiveModel {
                        id: Set(id),
                        portable_id: Set(format!("matching-dose-option-{id}")),
                        medication_id: Set(80001),
                        household_id: Set(72001),
                        amount: Set(Decimal::ONE),
                        unit: Set("tablet".into()),
                        frequency: Set("daily".into()),
                        description: Set(Some("Matching option".into())),
                        default_dose_cycle: Set(0),
                        default_max_daily_doses: Set(1),
                        default_min_hours_between_doses: Set(Decimal::ZERO),
                        created_at: Set(now),
                        updated_at: Set(now),
                        ..Default::default()
                    }
                    .insert(&journey.admin)
                    .await
                    .unwrap();
                }
                harness::sign_in(journey).await;
                let page = &journey.page;
                let medication = "/households/persistence-fixture/medications/80001";
                page.goto(&format!("{}{medication}", journey.origin), None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Manage Dose Options"))
                    .click(None)
                    .await
                    .unwrap();
                let first = "dose option 1 for 1.0 tablet, daily (Matching option)";
                let second = "dose option 2 for 1.0 tablet, daily (Matching option)";
                for heading in ["Dose option 1 · 1.0 tablet", "Dose option 2 · 1.0 tablet"] {
                    expect(page.get_by_role(AriaRole::Heading, named(heading)))
                        .to_be_visible()
                        .await
                        .unwrap();
                }
                let edit = page.get_by_role(AriaRole::Link, named(&format!("Edit {second}")));
                expect(edit)
                    .to_have_attribute("href", &format!("{medication}/dosage_options/89002/edit"))
                    .await
                    .unwrap();
                let delete_first =
                    page.get_by_role(AriaRole::Button, named(&format!("Delete {first}")));
                expect(delete_first.clone()).to_be_visible().await.unwrap();
                let delete_second =
                    page.get_by_role(AriaRole::Button, named(&format!("Delete {second}")));
                delete_second.press("Enter", None).await.unwrap();
                let confirmation = page.get_by_role(AriaRole::Dialog, named("Delete Dose Option"));
                expect(confirmation.clone())
                    .to_contain_text(&format!("Delete {second}?"))
                    .await
                    .unwrap();
                confirmation
                    .get_by_role(AriaRole::Button, named("Delete"))
                    .click(None)
                    .await
                    .unwrap();
                expect(delete_second).to_be_hidden().await.unwrap();
                expect(delete_first).to_be_visible().await.unwrap();
                assert!(
                    dosage::Entity::find_by_id(89001)
                        .one(&journey.admin)
                        .await
                        .unwrap()
                        .is_some()
                );
                assert!(
                    dosage::Entity::find_by_id(89002)
                        .one(&journey.admin)
                        .await
                        .unwrap()
                        .is_none()
                );
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn medication_management_stale_viewer_recovers_without_reposting() {
    harness::journey(Viewport { width: 390, height: 844 }, |journey| Box::pin(async move {
        harness::sign_in(journey).await;
        let page = &journey.page;
        let path = format!("{}/households/persistence-fixture/medications/80001", journey.origin);
        page.goto(&format!("{path}?manage_options=true"), None).await.unwrap();
        let panel = page.locator("[data-medication-options]");
        panel.get_by_role(AriaRole::Link, named("Add dose option")).click(None).await.unwrap();
        panel.get_by_label("Amount", true).fill("1", None).await.unwrap();
        panel.get_by_label("Unit", true).select_option("tablet", None).await.unwrap();
        panel.get_by_label("Description", true).fill("Viewer recovery", None).await.unwrap();
        panel.get_by_label("Current Supply", true).fill("12", None).await.unwrap();
        page.evaluate::<()>("() => { document.querySelector('[data-medication-management]').dataset.medicationViewer = 'stale'; }", None::<()>).await.unwrap();
        let (send, mut events) = tokio::sync::mpsc::unbounded_channel();
        page.on_request(move |request| {
            if request.url().starts_with(&path) {
                let _ = send.send((request.method().to_owned(), request.is_navigation_request()));
            }
            async { Ok(()) }
        }).await.unwrap();
        panel.get_by_role(AriaRole::Button, named("Save Dose Option")).click(None).await.unwrap();
        expect(panel).to_contain_text("Viewer recovery").await.unwrap();
        let mut actions = Vec::new();
        while let Ok(event) = events.try_recv() {
            actions.push(event);
        }
        assert_eq!(actions, [("POST".to_owned(), false), ("GET".to_owned(), false), ("GET".to_owned(), true)]);
    })).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn medication_management_member_sections() {
    harness::journey(Viewport { width: 390, height: 844 }, |journey| Box::pin(async move {
        harness::sign_in(journey).await;
        let mut membership: household_membership::ActiveModel = household_membership::Entity::find_by_id(74001).one(&journey.admin).await.unwrap().unwrap().into();
        membership.role = Set("member".into());
        membership.update(&journey.admin).await.unwrap();
        let page = &journey.page;
        page.goto(&format!("{}/households/persistence-fixture/medications/80001?manage_options=true", journey.origin), None).await.unwrap();
        assert!(page.evaluate::<bool>("() => !document.querySelector('[data-medication-inline], [data-medication-options], [data-stock-dialog], #delete-medication-dialog, [data-medication-move-dialog]')", None::<()>).await.unwrap());
        expect(page.locator("[data-testid='current-supply']")).to_be_visible().await.unwrap();
        capture(page, "member", "mobile").await;
    })).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn medication_wizard_recovers_keyboard_focus_after_rejected_save() {
    use med_tracker::models::_entities::accounts;

    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let url = format!(
                    "{}/households/persistence-fixture/medications/new",
                    journey.origin
                );
                for (variant, width, height, invalid_field) in [
                    ("fullpage", 1440, 1000, "name"),
                    ("modal", 390, 844, "current_supply"),
                    ("slideover", 390, 844, "end_date"),
                ] {
                    let mut preferences = accounts::Entity::find_by_id(71001)
                        .one(&journey.admin)
                        .await
                        .unwrap()
                        .unwrap()
                        .preferences;
                    preferences["wizard_variant"] = serde_json::json!(variant);
                    accounts::ActiveModel {
                        id: Set(71001),
                        preferences: Set(preferences),
                        ..Default::default()
                    }
                    .update(&journey.admin)
                    .await
                    .unwrap();

                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    page.goto(&url, None).await.unwrap();
                    expect(page.locator("[data-medication-wizard]"))
                        .to_have_attribute("data-wizard-variant", variant)
                        .await
                        .unwrap();
                    enter_medication_wizard_draft(
                        page,
                        if invalid_field == "name" {
                            "   "
                        } else {
                            "Synthetic rejected draft"
                        },
                        invalid_field,
                    )
                    .await;
                    page.locator("[data-save]")
                        .press("Enter", None)
                        .await
                        .unwrap();

                    let wizard = page.locator("[data-medication-wizard]");
                    let summary = wizard.locator("[aria-labelledby='form-errors-title']");
                    expect(summary.clone()).to_be_focused().await.unwrap();
                    if variant != "fullpage" {
                        expect(page.locator("#medication-wizard-dialog:modal"))
                            .to_be_visible()
                            .await
                            .unwrap();
                    }
                    let field = wizard.locator(format!("#{invalid_field}"));
                    expect(field.clone())
                        .to_have_attribute("aria-invalid", "true")
                        .await
                        .unwrap();
                    if invalid_field == "name" {
                        field.fill("Corrected synthetic draft", None).await.unwrap();
                        page.locator("[data-continue]")
                            .press("Enter", None)
                            .await
                            .unwrap();
                    } else {
                        page.locator("[data-back]")
                            .press("Enter", None)
                            .await
                            .unwrap();
                    }
                    expect(wizard.locator("[data-stage]:visible h2"))
                        .to_be_focused()
                        .await
                        .unwrap();
                    expect(field.clone()).to_be_hidden().await.unwrap();

                    summary.focus().await.unwrap();
                    page.keyboard().press("Tab", None).await.unwrap();
                    expect(summary.locator(format!("a[href='#{invalid_field}']")))
                        .to_be_focused()
                        .await
                        .unwrap();
                    page.keyboard().press("Enter", None).await.unwrap();
                    expect(field.clone()).to_be_focused().await.unwrap();
                    expect(field.clone()).to_be_visible().await.unwrap();
                    expect(field)
                        .to_have_value(match invalid_field {
                            "name" => "Corrected synthetic draft",
                            "current_supply" => "100000000",
                            _ => "2026-07-05",
                        })
                        .await
                        .unwrap();
                    expect(wizard.locator("#warnings"))
                        .to_have_value("Keep this synthetic warning")
                        .await
                        .unwrap();
                    capture(page, "wizard-error-keyboard", variant).await;
                    if variant == "slideover" {
                        harness::device_appearance(page, "dark").await;
                        for width in [1440, 320] {
                            page.set_viewport_size(Viewport { width, height }).await.unwrap();
                            wizard.locator("#end_date").evaluate::<bool>("el => { el.scrollIntoView({block:'center',behavior:'instant'}); return true; }", None::<()>).await.unwrap();
                            capture(page, "wizard-error-keyboard", &format!("{variant}-{width}-dark")).await;
                            if width == 320 {
                                for (selector, name) in [("ol.steps", "progress"), ("[data-person-slots]:visible", "slots")] {
                                    wizard.locator(selector).evaluate::<bool>("el => { el.scrollIntoView({block:'start',behavior:'instant'}); return true; }", None::<()>).await.unwrap();
                                    capture(page, "wizard-error-keyboard", &format!("{name}-{width}-dark")).await;
                                }
                            }
                        }
                        page.set_viewport_size(Viewport { width, height }).await.unwrap();
                        harness::device_appearance(page, "light").await;
                    }
                }

                for (query, name, message) in [
                    (
                        "",
                        "Synthetic tablets",
                        "A matching medication is already in this household",
                    ),
                    (
                        "?barcode=invalid",
                        "Synthetic draft with an invalid barcode",
                        "The medication could not be saved. Check the details and try again.",
                    ),
                ] {
                    page.goto(&format!("{url}{query}"), None).await.unwrap();
                    enter_medication_wizard_draft(page, name, "").await;
                    page.locator("[data-save]")
                        .press("Enter", None)
                        .await
                        .unwrap();
                    let summary = page.locator("[data-medication-wizard] > [role='alert']");
                    expect(summary.clone()).to_be_focused().await.unwrap();
                    expect(summary).to_contain_text(message).await.unwrap();
                    expect(page.locator("#warnings"))
                        .to_have_value("Keep this synthetic warning")
                        .await
                        .unwrap();
                }
            })
        },
    )
    .await;
}

async fn enter_medication_wizard_draft(page: &Page, name: &str, invalid_field: &str) {
    page.locator("#name").fill(name, None).await.unwrap();
    let next = page.locator("[data-continue]");
    next.press("Enter", None).await.unwrap();
    if invalid_field == "end_date" {
        page.locator("#person_id")
            .select_option("73001", None)
            .await
            .unwrap();
        page.locator("#dose_amount").fill("1", None).await.unwrap();
        page.locator("#start_date")
            .fill("2026-07-06", None)
            .await
            .unwrap();
        page.locator("#end_date")
            .fill("2026-07-05", None)
            .await
            .unwrap();
    }
    page.locator("[data-review-plan]")
        .press("Enter", None)
        .await
        .unwrap();
    next.press("Enter", None).await.unwrap();
    if invalid_field == "current_supply" {
        page.locator("#current_supply")
            .fill("100000000", None)
            .await
            .unwrap();
    }
    next.press("Enter", None).await.unwrap();
    page.locator("#warnings")
        .fill("Keep this synthetic warning", None)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn medication_wizard_person_context_is_opt_in_and_follows_the_selected_person() {
    use med_tracker::models::_entities::{
        accounts, household_memberships, medications, person_medications,
    };

    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let now = chrono::Utc::now().naive_utc();
                household_memberships::Entity::insert(household_memberships::ActiveModel {
                    household_id: Set(72002),
                    person_id: Set(73005),
                    role: Set("owner".into()),
                    joined_at: Set(now),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                })
                .exec(&journey.admin)
                .await
                .unwrap();
                person_medications::Entity::insert(person_medications::ActiveModel {
                    household_id: Set(72002),
                    person_id: Set(73005),
                    medication_id: Set(80002),
                    position: Set(0),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                })
                .exec(&journey.admin)
                .await
                .unwrap();
                let page = &journey.page;
                let url = format!(
                    "{}/households/persistence-fixture/medications/new",
                    journey.origin
                );
                let panel = page.locator("[data-wizard-person-context]");
                page.goto(&url, None).await.unwrap();
                expect(panel.clone()).to_have_count(0).await.unwrap();

                let mut preferences = accounts::Entity::find_by_id(71001)
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap()
                    .preferences;
                preferences["wizard_person_context"] = serde_json::json!(true);
                accounts::ActiveModel {
                    id: Set(71001),
                    preferences: Set(preferences),
                    ..Default::default()
                }
                .update(&journey.admin)
                .await
                .unwrap();

                for (width, height, size) in [(1440, 1000, "desktop"), (390, 844, "mobile")] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    page.goto(&url, None).await.unwrap();
                    page.locator("#name")
                        .fill("Synthetic new medicine", None)
                        .await
                        .unwrap();
                    page.locator("[data-continue]")
                        .press("Enter", None)
                        .await
                        .unwrap();
                    expect(panel.clone()).to_be_visible().await.unwrap();
                    expect(panel.locator("[data-wizard-draft-medicine]"))
                        .to_have_text("Synthetic new medicine")
                        .await
                        .unwrap();
                    expect(panel.locator("[data-wizard-assignment]:visible"))
                        .to_have_count(0)
                        .await
                        .unwrap();

                    let person = page.locator("#person_id");
                    person.select_option("73001", None).await.unwrap();
                    expect(panel.locator("[data-wizard-assignment]:visible"))
                        .to_have_text("Synthetic tablets")
                        .await
                        .unwrap();
                    let directory = std::path::Path::new("docs/screenshots/browser-journeys");
                    std::fs::create_dir_all(directory).unwrap();
                    for appearance in ["light", "dark"] {
                        harness::device_appearance(page, appearance).await;
                        page.screenshot_to_file(
                            &directory.join(format!("wizard-person-context-{size}-{appearance}.png")),
                            ScreenshotOptions::builder().animations(Animations::Disabled).full_page(true).build(),
                        ).await.unwrap();
                    }
                    person.select_option("73002", None).await.unwrap();
                    expect(panel.locator("[data-wizard-assignment]:visible"))
                        .to_have_count(0)
                        .await
                        .unwrap();
                    assert!(
                        !page
                            .evaluate::<bool>(
                                "() => document.querySelector('[data-medication-wizard]').textContent.includes('Synthetic foreign medicine')",
                                None::<()>,
                            )
                            .await
                            .unwrap()
                    );
                }

                medications::Entity::insert(medications::ActiveModel {
                    id: Set(80019),
                    household_id: Set(72001),
                    location_id: Set(79001),
                    name: Set(Some("Synthetic withdrawn assignment".into())),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                })
                .exec(&journey.admin).await.unwrap();
                person_medications::Entity::insert(person_medications::ActiveModel {
                    household_id: Set(72001),
                    person_id: Set(73003),
                    medication_id: Set(80019),
                    position: Set(0),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                })
                .exec(&journey.admin).await.unwrap();
                let withdrawn_assignment_in_dom = "() => document.querySelector('[data-medication-wizard]').textContent.includes('Synthetic withdrawn assignment')";
                page.goto(&url, None).await.unwrap();
                assert!(page.evaluate::<bool>(withdrawn_assignment_in_dom, None::<()>).await.unwrap());
                for id in [74980, 74981] {
                    household_memberships::ActiveModel {
                        id: Set(id),
                        status: Set("revoked".into()),
                        revoked_at: Set(Some(now)),
                        ..Default::default()
                    }
                    .update(&journey.admin)
                    .await
                    .unwrap();
                }
                page.goto(&url, None).await.unwrap();
                assert!(!page.evaluate::<bool>(withdrawn_assignment_in_dom, None::<()>).await.unwrap());
                page.locator("#name").fill("Synthetic single-person medicine", None).await.unwrap();
                page.locator("[data-continue]").press("Enter", None).await.unwrap();
                expect(page.locator("#person_id option")).to_have_count(2).await.unwrap();
                page.locator("#person_id").select_option("73001", None).await.unwrap();
                expect(panel.locator("[data-wizard-assignment]:visible"))
                    .to_have_text("Synthetic tablets").await.unwrap();
            })
        },
    )
    .await;
}

async fn panel_response(
    responses: &mut tokio::sync::mpsc::UnboundedReceiver<playwright_rs::protocol::ResponseObject>,
    panel: &str,
    max_bytes: usize,
) {
    let response = tokio::time::timeout(std::time::Duration::from_secs(10), responses.recv())
        .await
        .expect("panel response timeout")
        .expect("panel response");
    let body = String::from_utf8(response.body().await.unwrap()).unwrap();
    assert!(
        body.len() <= max_bytes,
        "{panel}: {} bytes exceed {max_bytes}",
        body.len()
    );
    assert!(body.contains("data-medication-fragment"));
    assert!(
        !body.contains("<html") && !body.contains("<script") && !body.contains("<main"),
        "{panel}"
    );
}
