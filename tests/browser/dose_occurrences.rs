use crate::harness::{self, named};
use med_tracker::models::_entities::{
    household_memberships, medication_takes, medications, people,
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
