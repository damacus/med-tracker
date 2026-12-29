use crate::harness::{self, named};
use med_tracker::models::_entities::{
    household_memberships, medication_takes, medications, nhs_dmd_barcodes, people,
};
use playwright_rs::{
    expect,
    protocol::{AriaRole, BrowserContext, BrowserContextOptions, Locator, Page, Viewport},
};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set, prelude::Decimal};

use super::dashboard_timeline::{seed_medication, seed_schedule};

const MEDICATION_ID: i64 = 80011;
const MEDICATION: &str = "Synthetic scheduled tablets";
const DESKTOP: Viewport = Viewport {
    width: 1440,
    height: 1000,
};
const MOBILE: Viewport = Viewport {
    width: 390,
    height: 844,
};

async fn seed_occurrence(journey: &harness::Journey) -> (i64, String) {
    seed_medication(journey, MEDICATION_ID, MEDICATION).await;
    let schedule = seed_schedule(journey, MEDICATION_ID, 73001, &["00:00".into()]).await;
    let date = chrono::Utc::now().date_naive();
    let path = format!(
        "{}/households/persistence-fixture/people/73001/treatments/schedules/{}/doses?start_date={date}&end_date={date}",
        journey.origin, schedule.id
    );
    (schedule.id, path)
}

async fn member_session(journey: &harness::Journey) -> (BrowserContext, Page, i64) {
    let now = chrono::Utc::now().naive_utc();
    people::ActiveModel {
        id: Set(73005),
        date_of_birth: Set(chrono::NaiveDate::from_ymd_opt(1982, 1, 1)),
        ..Default::default()
    }
    .update(&journey.admin)
    .await
    .unwrap();
    let membership = household_memberships::ActiveModel {
        household_id: Set(72001),
        person_id: Set(73005),
        role: Set("member".into()),
        status: Set("active".into()),
        permissions_version: Set(1),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&journey.admin)
    .await
    .unwrap();
    let context = journey
        .page
        .context()
        .unwrap()
        .browser()
        .unwrap()
        .new_context_with_options(BrowserContextOptions::builder().viewport(MOBILE).build())
        .await
        .unwrap();
    let page = context.new_page().await.unwrap();
    page.goto(&format!("{}/login", journey.origin), None)
        .await
        .unwrap();
    page.get_by_label("Email address", true)
        .fill("foreign@example.test", None)
        .await
        .unwrap();
    page.get_by_label("Password", true)
        .fill("password", None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Sign in"))
        .press("Enter", None)
        .await
        .unwrap();
    page.get_by_role(
        AriaRole::Button,
        named("Open household: Synthetic household"),
    )
    .press("Enter", None)
    .await
    .unwrap();
    expect(page.locator("header [data-app-profile]:visible"))
        .to_be_visible()
        .await
        .unwrap();
    (context, page, membership.id)
}

fn occurrence(page: &Page) -> Locator {
    page.locator("article[aria-label^='Dose 1 on ']")
}

async fn open_dose(row: &Locator) -> Locator {
    expect(row.locator("[data-dose-outcome]"))
        .to_have_text("Open")
        .await
        .unwrap();
    row.get_by_role(AriaRole::Button, named("Record dose"))
        .press("Enter", None)
        .await
        .unwrap();
    let dialog = row.get_by_role(AriaRole::Dialog, named("Record dose"));
    expect(dialog.clone()).to_be_visible().await.unwrap();
    dialog
}

async fn confirm_dose(dialog: &Locator) {
    dialog
        .get_by_role(AriaRole::Button, named("Confirm dose"))
        .press("Enter", None)
        .await
        .unwrap();
}

async fn expect_taken(row: &Locator) {
    expect(row.locator("[data-dose-outcome]"))
        .to_have_text("Taken")
        .await
        .unwrap();
    expect(row.clone())
        .to_contain_text("This dose is part of the recorded history and cannot be changed.")
        .await
        .unwrap();
    for action in ["Record dose", "Record not taken"] {
        expect(row.get_by_role(AriaRole::Button, named(action)))
            .to_have_count(0)
            .await
            .unwrap();
    }
    expect(row.locator("form[data-outcome-action]"))
        .to_have_count(0)
        .await
        .unwrap();
}

async fn capture_reconciled_draft(page: &Page, row: &Locator) {
    for (size, viewport) in [("mobile", MOBILE), ("desktop", DESKTOP)] {
        page.set_viewport_size(viewport).await.unwrap();
        for appearance in ["light", "dark"] {
            harness::device_appearance(page, appearance).await;
            expect_taken(row).await;
            let amount = row.get_by_text("Unsaved dose amount: 4", true);
            expect(amount.clone()).to_be_visible().await.unwrap();
            let above_dock: bool = amount
                .evaluate(
                    r"element => {
                        element.scrollIntoView({ behavior: 'instant', block: 'center' });
                        const bounds = element.getBoundingClientRect();
                        const dockTop = document.querySelector('[data-mobile-shortcuts]')
                            ?.getBoundingClientRect().top || innerHeight;
                        return bounds.top >= 0 && bounds.bottom <= Math.min(dockTop, innerHeight);
                    }",
                    None::<&()>,
                )
                .await
                .unwrap();
            assert!(above_dock, "the reconciled draft is obscured at {size}");
            let fits: bool = page
                .evaluate(
                    "() => document.documentElement.scrollWidth <= innerWidth",
                    None::<&()>,
                )
                .await
                .unwrap();
            assert!(
                fits,
                "the reconciled draft overflows at {size} in {appearance}"
            );
            harness::capture(
                page,
                &format!("dose-occurrence-reconciled-{size}-{appearance}"),
            )
            .await;
        }
    }
}

async fn expect_recording_effects(journey: &harness::Journey, schedule_id: i64, recorded: bool) {
    let takes = medication_takes::Entity::find()
        .filter(medication_takes::Column::ScheduleId.eq(schedule_id))
        .all(&journey.admin)
        .await
        .unwrap();
    assert_eq!(takes.len(), usize::from(recorded));
    if let Some(take) = takes.first() {
        assert_eq!(take.dose_amount, Some(Decimal::new(2, 0)));
        assert_eq!(take.taken_from_medication_id, Some(MEDICATION_ID));
    }
    let stock = medications::Entity::find_by_id(MEDICATION_ID)
        .one(&journey.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        stock.current_supply,
        Some(Decimal::new(if recorded { 8 } else { 10 }, 0))
    );
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dose_occurrence_stock_shows_product_strength_separately_from_dose() {
    harness::journey(MOBILE, |journey| {
        Box::pin(async move {
            let (schedule_id, path) = seed_occurrence(journey).await;
            let now = chrono::Utc::now().naive_utc();
            let system = "https://dmd.nhs.uk";
            let code = "980011000001";
            nhs_dmd_barcodes::ActiveModel {
                gtin: Set("05000000080011".into()),
                system: Set(system.into()),
                code: Set(code.into()),
                concept_class: Set(Some("AMPP".into())),
                display: Set("Synthetic 500 mg tablets".into()),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(&journey.admin)
            .await
            .unwrap();
            medications::ActiveModel {
                id: Set(MEDICATION_ID),
                dmd_system: Set(Some(system.into())),
                dmd_code: Set(Some(code.into())),
                dmd_concept_class: Set(Some("AMPP".into())),
                ..Default::default()
            }
            .update(&journey.admin)
            .await
            .unwrap();
            harness::sign_in(journey).await;
            journey.page.goto(&path, None).await.unwrap();
            let row = occurrence(&journey.page);
            let dialog = open_dose(&row).await;
            let stock = dialog.get_by_role(AriaRole::Group, named("Stock source"));
            expect(stock.clone())
                .to_contain_text(MEDICATION)
                .await
                .unwrap();
            let amount = dialog.get_by_label("Dose amount", true);
            expect(amount.clone()).to_have_value("2").await.unwrap();
            expect(dialog.get_by_text("2 tablets", true))
                .to_be_visible()
                .await
                .unwrap();
            expect(stock.clone())
                .to_contain_text("Remaining stock: 10 tablets")
                .await
                .unwrap();
            amount.fill("4", None).await.unwrap();
            expect(stock).to_contain_text("500 mg").await.unwrap();
            expect(dialog.get_by_text(MEDICATION, true))
                .to_be_visible()
                .await
                .unwrap();
            expect_recording_effects(journey, schedule_id, false).await;
            for (layout, viewport) in [("mobile", MOBILE), ("desktop", DESKTOP)] {
                journey.page.set_viewport_size(viewport).await.unwrap();
                for appearance in ["light", "dark"] {
                    harness::device_appearance(&journey.page, appearance).await;
                    harness::capture(&journey.page, &format!("dose-stock-{layout}-{appearance}"))
                        .await;
                }
            }
            journey.page.set_viewport_size(MOBILE).await.unwrap();
            dialog
                .get_by_role(AriaRole::Button, named("Confirm dose"))
                .press("Tab", None)
                .await
                .unwrap();
            let cancel = dialog.get_by_role(AriaRole::Button, named("Cancel"));
            expect(cancel.clone()).to_be_focused().await.unwrap();
            cancel.press("Enter", None).await.unwrap();
            expect(row.get_by_role(AriaRole::Button, named("Record dose")))
                .to_be_focused()
                .await
                .unwrap();
            expect_recording_effects(journey, schedule_id, false).await;
            for (id, class) in [(80012, "AMPP"), (80013, "VTM")] {
                seed_medication(journey, id, "Alternative").await;
                medications::ActiveModel {
                    id: Set(id),
                    dmd_system: Set(Some(system.into())),
                    dmd_code: Set(Some(code.into())),
                    dmd_concept_class: Set(Some(class.into())),
                    current_supply: Set(None),
                    ..Default::default()
                }
                .update(&journey.admin)
                .await
                .unwrap();
            }
            journey.page.goto(&path, None).await.unwrap();
            let dialog = open_dose(&row).await;
            let choices = dialog.get_by_role(AriaRole::Combobox, named("Stock source"));
            expect(choices.locator("option"))
                .to_have_count(2)
                .await
                .unwrap();
            for id in [MEDICATION_ID, 80012] {
                let option = choices.locator(format!("option[value='{id}']"));
                expect(option.clone())
                    .to_contain_text("500 mg")
                    .await
                    .unwrap();
                expect(option)
                    .to_contain_text("Synthetic cabinet")
                    .await
                    .unwrap();
            }
            expect(choices.locator("option[value='80012']"))
                .to_contain_text("Untracked stock")
                .await
                .unwrap();
            choices.press("a", None).await.unwrap();
            expect(choices.clone())
                .to_have_value("80012")
                .await
                .unwrap();
            dialog
                .get_by_label("Dose amount", true)
                .fill("invalid", None)
                .await
                .unwrap();
            confirm_dose(&dialog).await;
            expect(dialog.locator("[aria-invalid='true']"))
                .to_have_attribute("name", "dose_amount")
                .await
                .unwrap();
            expect(choices).to_have_value("80012").await.unwrap();
            expect_recording_effects(journey, schedule_id, false).await;
            nhs_dmd_barcodes::ActiveModel {
                gtin: Set("05000000080012".into()),
                system: Set(system.into()),
                code: Set(code.into()),
                concept_class: Set(Some("AMPP".into())),
                display: Set("Conflicting 250 mg tablets".into()),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(&journey.admin)
            .await
            .unwrap();
            journey.page.goto(&path, None).await.unwrap();
            let dialog = open_dose(&row).await;
            let options = dialog.locator("option[value='80011']");
            expect(options.clone())
                .to_contain_text(MEDICATION)
                .await
                .unwrap();
            let text = dialog
                .locator("select")
                .text_content()
                .await
                .unwrap()
                .unwrap();
            assert!(!text.contains("500 mg") && !text.contains("250 mg"));
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dose_occurrence_stale_draft_is_visible_without_recording_actions() {
    harness::journey(DESKTOP, |journey| {
        Box::pin(async move {
            let (schedule_id, path) = seed_occurrence(journey).await;
            harness::sign_in(journey).await;
            let desktop = &journey.page;
            let (context, mobile, _) = member_session(journey).await;
            desktop.goto(&path, None).await.unwrap();
            mobile.goto(&path, None).await.unwrap();

            let mobile_row = occurrence(&mobile);
            let mobile_dialog = open_dose(&mobile_row).await;
            let draft = mobile_dialog.get_by_label("Dose amount", true);
            draft.fill("4", None).await.unwrap();

            let desktop_row = occurrence(desktop);
            let desktop_dialog = open_dose(&desktop_row).await;
            expect(desktop_dialog.get_by_label("Dose amount", true))
                .to_have_value("2")
                .await
                .unwrap();
            let review = context.new_page().await.unwrap();
            review.goto(&path, None).await.unwrap();
            let review_row = occurrence(&review);
            expect(review_row.locator("[data-dose-outcome]"))
                .to_have_text("Open")
                .await
                .unwrap();

            confirm_dose(&desktop_dialog).await;
            expect_taken(&desktop_row).await;
            review.reload(None).await.unwrap();
            expect_taken(&review_row).await;
            expect(review_row.get_by_text("Unsaved dose amount:", false))
                .to_have_count(0)
                .await
                .unwrap();

            expect(mobile_row.locator("[data-dose-outcome]"))
                .to_have_text("Open")
                .await
                .unwrap();
            expect(draft.clone()).to_have_value("4").await.unwrap();
            harness::device_appearance(&mobile, "light").await;
            draft.scroll_into_view_if_needed().await.unwrap();
            harness::capture(&mobile, "dose-occurrence-unreconciled-mobile-light").await;
            confirm_dose(&mobile_dialog).await;
            expect_taken(&mobile_row).await;
            expect_recording_effects(journey, schedule_id, true).await;

            capture_reconciled_draft(&mobile, &mobile_row).await;
            context.close().await.unwrap();
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dose_occurrence_stale_draft_cannot_record_after_membership_revocation() {
    harness::journey(DESKTOP, |journey| {
        Box::pin(async move {
            let (schedule_id, path) = seed_occurrence(journey).await;
            let (context, mobile, membership_id) = member_session(journey).await;
            mobile.goto(&path, None).await.unwrap();
            let row = occurrence(&mobile);
            let dialog = open_dose(&row).await;
            dialog
                .get_by_label("Dose amount", true)
                .fill("4", None)
                .await
                .unwrap();

            household_memberships::ActiveModel {
                id: Set(membership_id),
                status: Set("revoked".into()),
                revoked_at: Set(Some(chrono::Utc::now().naive_utc())),
                permissions_version: Set(2),
                ..Default::default()
            }
            .update(&journey.admin)
            .await
            .unwrap();

            confirm_dose(&dialog).await;
            expect(mobile.locator("body"))
                .to_contain_text("You are not authorized to perform this action")
                .await
                .unwrap();
            expect(row).to_have_count(0).await.unwrap();
            expect_recording_effects(journey, schedule_id, false).await;
            context.close().await.unwrap();
        })
    })
    .await;
}

async fn activate(row: &Locator, text: &str) {
    row.get_by_role(AriaRole::Button, named(text))
        .press("Enter", None)
        .await
        .unwrap();
}

async fn correction_journey(locale: &'static str, source: &'static str) {
    harness::journey(DESKTOP, |journey| {
        Box::pin(async move {
            let all: serde_json::Value = serde_yaml_ng::from_str(source).unwrap();
            let labels = &all[locale];
            let ui = |key: &str| labels["dose_records"][key].as_str().unwrap();
            let outcome = |key: &str| labels["dose_outcomes"][key].as_str().unwrap();
            let refused = labels["dashboard"]["outcomes"]["reasons"]["refused"]
                .as_str()
                .unwrap();
            let (schedule_id, path) = seed_occurrence(journey).await;
            let base = path.split_once('?').unwrap().0;
            harness::sign_in(journey).await;
            let signed_in = journey.page.context().unwrap();
            let context = signed_in
                .browser()
                .unwrap()
                .new_context_with_options(
                    BrowserContextOptions::builder()
                        .locale(locale.into())
                        .viewport(DESKTOP)
                        .build(),
                )
                .await
                .unwrap();
            context
                .add_cookies(&signed_in.cookies(None).await.unwrap())
                .await
                .unwrap();
            let page = context.new_page().await.unwrap();
            let today = chrono::Utc::now().date_naive();
            for (days, viewport) in [(2, DESKTOP), (1, MOBILE)] {
                if days == 1 {
                    seed_medication(journey, 80012, "Alternative").await;
                    for id in [MEDICATION_ID, 80012] {
                        medications::ActiveModel {
                            id: Set(id),
                            dmd_system: Set(Some("https://dmd.nhs.uk".into())),
                            dmd_code: Set(Some("980011000001".into())),
                            dmd_concept_class: Set(Some("AMPP".into())),
                            ..Default::default()
                        }
                        .update(&journey.admin)
                        .await
                        .unwrap();
                    }
                }
                page.set_viewport_size(viewport).await.unwrap();
                let day = today - chrono::Duration::days(days);
                page.goto(&format!("{base}?start_date={day}&end_date={day}"), None)
                    .await
                    .unwrap();
                let row = page.locator("article[id^='dose-occurrence-']");
                let status = row.locator("[data-dose-outcome]");
                for reopen in [true, false] {
                    expect(status.clone())
                        .to_have_text(ui("open"))
                        .await
                        .unwrap();
                    activate(&row, ui("not_taken_action")).await;
                    let dialog = row.locator("dialog[open]");
                    let reason = dialog.get_by_label(ui("reason"), true);
                    reason
                        .press(
                            &refused
                                .chars()
                                .next()
                                .unwrap()
                                .to_ascii_lowercase()
                                .to_string(),
                            None,
                        )
                        .await
                        .unwrap();
                    expect(reason).to_have_value("refused").await.unwrap();
                    activate(&dialog, ui("confirm_not_taken")).await;
                    expect(status.clone())
                        .to_have_text(ui("not_taken"))
                        .await
                        .unwrap();
                    expect(row.get_by_text(&format!("{}: {refused}", ui("reason")), true))
                        .to_be_visible()
                        .await
                        .unwrap();
                    if reopen {
                        activate(&row, outcome("reopen")).await;
                        activate(&dialog, ui("confirm_reopen")).await;
                    }
                }
                activate(&row, ui("record")).await;
                let dialog = row.locator("dialog[open]");
                let time = dialog.get_by_label(outcome("taken_at"), true);
                if days == 2 {
                    let stock = dialog.get_by_role(AriaRole::Group, named(outcome("stock")));
                    expect(stock).to_contain_text(MEDICATION).await.unwrap();
                } else {
                    let stock = dialog.get_by_role(AriaRole::Combobox, named(outcome("stock")));
                    stock.press("a", None).await.unwrap();
                    expect(stock.clone()).to_have_value("80012").await.unwrap();
                    stock.select_option("80011", None).await.unwrap();
                    expect(stock).to_have_value("80011").await.unwrap();
                }
                let invalid = if days == 2 {
                    format!("{}T23:59:59", day.pred_opt().unwrap())
                } else {
                    format!("{today}T00:00")
                };
                time.fill(&invalid, None).await.unwrap();
                activate(&dialog, ui("confirm")).await;
                expect(dialog.locator("[aria-invalid='true']"))
                    .to_have_attribute("name", "taken_at")
                    .await
                    .unwrap();
                let error = if locale == "en" {
                    "does not match the occurrence window"
                } else {
                    ui("time_error")
                };
                expect(dialog.clone()).to_contain_text(error).await.unwrap();
                let valid = if days == 2 { "00:00" } else { "23:59:59" };
                time.fill(&format!("{day}T{valid}"), None).await.unwrap();
                activate(&dialog, ui("confirm")).await;
                expect(status).to_have_text(ui("taken")).await.unwrap();
                expect(row.get_by_role(AriaRole::Button, named(ui("record"))))
                    .to_have_count(0)
                    .await
                    .unwrap();
                let takes = medication_takes::Entity::find()
                    .filter(medication_takes::Column::ScheduleId.eq(schedule_id))
                    .all(&journey.admin)
                    .await
                    .unwrap();
                let count = if days == 2 { 1 } else { 2 };
                assert_eq!(takes.len(), count);
                assert!(
                    takes
                        .iter()
                        .all(|take| take.taken_from_medication_id == Some(MEDICATION_ID)
                            && take.dose_amount == Some(Decimal::new(2, 0)))
                );
                let stock = medications::Entity::find_by_id(MEDICATION_ID)
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    stock.current_supply,
                    Some(Decimal::new(if days == 2 { 8 } else { 6 }, 0))
                );
            }
            context.close().await.unwrap();
        })
    })
    .await;
}

macro_rules! correction_locale {
    ($name:ident,$locale:literal) => {
        #[tokio::test]
        #[ignore = "browser journeys run through task test:browser"]
        async fn $name() {
            correction_journey(
                $locale,
                include_str!(concat!(
                    env!("OUT_DIR"),
                    "/reports/locales/",
                    $locale,
                    ".yml"
                )),
            )
            .await;
        }
    };
}
correction_locale!(dose_occurrence_corrections_en, "en");
correction_locale!(dose_occurrence_corrections_cy, "cy");
correction_locale!(dose_occurrence_corrections_ga, "ga");
correction_locale!(dose_occurrence_corrections_pt, "pt");
correction_locale!(dose_occurrence_corrections_es, "es");
