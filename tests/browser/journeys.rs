use playwright_rs::expect;
use playwright_rs::protocol::{
    Animations, AriaRole, GetByRoleOptions, ScreenshotOptions, Viewport,
};
use sea_orm::{EntityTrait, Set};
use sha2::Digest as _;
use std::path::Path;

use crate::harness::named;
use crate::{fixtures, harness};

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn medication_onboarding_saves_daily_slot_dates_and_reminders() {
    use med_tracker::models::_entities::{medications, schedules};
    use sea_orm::{ColumnTrait, QueryFilter};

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
                        "{}/households/persistence-fixture/people/73001/dose-slots",
                        journey.origin
                    ),
                    None,
                ).await.unwrap();
                for (slot, time) in [("breakfast", "08:00"), ("lunch", "12:00"), ("tea_time", "16:00"), ("bedtime", "20:00")] {
                    page.locator(format!("[name='{slot}']")).fill(time, None).await.unwrap();
                }
                page.get_by_role(AriaRole::Button, named("Save dose slot times")).click(None).await.unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Edit dose slot times"))).to_be_visible().await.unwrap();
                let end =
                    (chrono::Utc::now().date_naive() + chrono::Duration::days(10)).to_string();
                for (name, cadence, end_date, reminders) in [
                    ("Ongoing synthetic tablets", "multiple_daily", "", false),
                    ("Fixed synthetic tablets", "daily", end.as_str(), true),
                ] {
                    page.goto(
                        &format!(
                            "{}/households/persistence-fixture/medications/new",
                            journey.origin
                        ),
                        None,
                    )
                    .await
                    .unwrap();
                    page.get_by_label("Name", true)
                        .fill(name, None)
                        .await
                        .unwrap();
                    page.get_by_role(AriaRole::Button, named("Continue"))
                        .click(None)
                        .await
                        .unwrap();
                    page.get_by_label("Person", true)
                        .select_option("73001", None)
                        .await
                        .unwrap();
                    page.get_by_label("Dose", true)
                        .fill("1", None)
                        .await
                        .unwrap();
                    page.locator("#schedule_type")
                        .select_option(cadence, None)
                        .await
                        .unwrap();
                    let slots = page.locator("[data-person-slots='73001']");
                    assert_eq!(slots.locator("[data-slot-time]").count().await.unwrap(), 4);
                    for (slot, time) in [("breakfast", "08:00"), ("lunch", "12:00"), ("tea_time", "16:00"), ("bedtime", "20:00")] {
                        expect(slots.locator(format!("input[aria-labelledby^='slot-label-73001-{slot}']")))
                            .to_have_value(time).await.unwrap();
                    }
                    let breakfast = slots.locator("[data-dose-slot='breakfast']");
                    breakfast.focus().await.unwrap();
                    page.keyboard().press("Space", None).await.unwrap();
                    if cadence == "multiple_daily" {
                        slots.get_by_text("Bedtime", true).click(None).await.unwrap();
                    }
                    expect(page.locator("#end_date"))
                        .to_have_value("")
                        .await
                        .unwrap();
                    page.locator("#end_date")
                        .fill(end_date, None)
                        .await
                        .unwrap();
                    if !reminders {
                        page.get_by_role(AriaRole::Switch, named("Schedule reminders")).click(None).await.unwrap();
                    }
                    page.get_by_role(AriaRole::Button, named("Review medication schedule"))
                        .click(None)
                        .await
                        .unwrap();
                    if cadence == "multiple_daily" {
                        assert!(page.evaluate::<bool>(r#"() => {
                            const box = selector => document.querySelector(selector).getBoundingClientRect();
                            const stage = box('[data-stage="1"]');
                            const review = box('[data-review-plan]');
                            const start = box('#start_date');
                            const end = box('#end_date');
                            return review.width < stage.width * 0.75 && Math.abs(review.x + review.width / 2 - stage.x - stage.width / 2) < 1
                                && Math.abs(start.y - end.y) < 1 && end.x > start.x
                                && Math.abs(box('#person_id').y - box('#schedule_type').y) < 1;
                        }"#, None::<()>).await.unwrap());
                        page.evaluate::<bool>(r#"() => {
                            const stage = document.querySelector('[data-stage="1"]');
                            window.scrollTo(0, scrollY + stage.getBoundingClientRect().top - 92);
                            return true;
                        }"#, None::<()>).await.unwrap();
                        harness::capture(page, "daily-medication-slots-desktop").await;
                        page.set_viewport_size(Viewport {
                            width: 390,
                            height: 844,
                        })
                        .await
                        .unwrap();
                        let layout = r#"() => [...document.querySelectorAll('[data-person-slots="73001"] [data-dose-slot-row]')].map(row => {
                            const time = row.querySelector('[data-slot-time]');
                            const label = row.querySelector('label');
                            const bounds = time.getBoundingClientRect();
                            const labelBounds = label.getBoundingClientRect();
                            return [Math.round(bounds.x), Math.round(bounds.y + scrollY), Math.round(bounds.height), Math.round(labelBounds.y + labelBounds.height / 2 - bounds.y - bounds.height / 2), Number(time.disabled)];
                        })"#;
                        let rows: Vec<[i32; 5]> = page.evaluate::<Vec<[i32; 5]>>(layout, None::<()>).await.unwrap();
                        assert!(rows.iter().all(|row| row[0] == rows[0][0] && row[2] == rows[0][2] && row[3] == 0));
                        assert_eq!(rows.iter().map(|row| row[4]).collect::<Vec<_>>(), [0, 1, 1, 0]);
                        slots.get_by_text("Lunch", true).click(None).await.unwrap();
                        let updated: Vec<[i32; 5]> = page.evaluate::<Vec<[i32; 5]>>(layout, None::<()>).await.unwrap();
                        assert_eq!(updated[1][4], 0);
                        assert!(rows.iter().zip(updated).all(|(before, after)| before[..4] == after[..4]));
                        slots.get_by_text("Lunch", true).click(None).await.unwrap();
                        page.get_by_role(AriaRole::Button, named("Review medication schedule")).click(None).await.unwrap();
                        page.evaluate::<bool>(r#"() => {
                            const slots = document.querySelector('[data-person-slots="73001"]');
                            window.scrollTo(0, scrollY + slots.getBoundingClientRect().top - 77);
                            return true;
                        }"#, None::<()>).await.unwrap();
                        harness::capture(page, "daily-medication-slots-mobile").await;
                    }
                    for _ in 0..2 {
                        page.get_by_role(AriaRole::Button, named("Continue"))
                            .click(None)
                            .await
                            .unwrap();
                    }
                    if cadence == "daily" {
                        // Simulate a stale dose-slot revision on the rendered wizard payload.
                        page.evaluate::<()>(
                            "() => { document.querySelector('[data-person-slots=\"73001\"] [name=\"slot_revision\"]').value = '-1'; }",
                            None::<()>,
                        ).await.unwrap();
                        page.get_by_role(AriaRole::Button, named("Save Medication")).click(None).await.unwrap();
                        expect(page.get_by_text("Dose slot times changed. Review them before saving.", true)).to_be_visible().await.unwrap();
                        assert!(
                            medications::Entity::find()
                                .filter(medications::Column::Name.eq(name))
                                .one(&journey.admin)
                                .await
                                .unwrap()
                                .is_none()
                        );
                        page.get_by_role(AriaRole::Button, named("Review medication schedule")).click(None).await.unwrap();
                        for _ in 0..2 {
                            page.get_by_role(AriaRole::Button, named("Continue")).click(None).await.unwrap();
                        }
                    }
                    page.get_by_role(AriaRole::Button, named("Save Medication"))
                        .click(None)
                        .await
                        .unwrap();
                    expect(page.get_by_role(AriaRole::Heading, named(&format!("{name} created!"))))
                        .to_be_visible()
                        .await
                        .unwrap();

                    let medicine = medications::Entity::find()
                        .filter(medications::Column::Name.eq(name))
                        .one(&journey.admin)
                        .await
                        .unwrap()
                        .unwrap();
                    assert!(medicine.default_schedule_config.get("reminders_enabled").is_none());
                    let schedule = schedules::Entity::find()
                        .filter(schedules::Column::MedicationId.eq(medicine.id))
                        .one(&journey.admin)
                        .await
                        .unwrap()
                        .unwrap();
                    assert_eq!(
                        schedule.end_date.map(|date| date.to_string()).as_deref(),
                        (!end_date.is_empty()).then_some(end_date)
                    );
                    assert_eq!(schedule.schedule_config["reminders_enabled"], reminders);
                    let selected = if cadence == "daily" {
                        serde_json::json!(["breakfast"])
                    } else {
                        serde_json::json!(["breakfast", "bedtime"])
                    };
                    assert_eq!(schedule.schedule_config["dose_slots"], selected);

                    let edit = format!(
                        "{}/households/persistence-fixture/people/73001/treatments/schedules/{}/edit",
                        journey.origin, schedule.id
                    );
                    page.goto(&edit, None).await.unwrap();
                    let toggle = page.get_by_role(AriaRole::Switch, named("Schedule reminders"));
                    assert_eq!(toggle.is_checked().await.unwrap(), reminders);
                    toggle.focus().await.unwrap();
                    page.keyboard().press("Space", None).await.unwrap();
                    page.get_by_role(AriaRole::Button, named("Edit schedule"))
                        .click(None)
                        .await
                        .unwrap();
                    let saved = page.locator(format!("a[href$='/schedules/{}/edit']", schedule.id));
                    saved.click(None).await.unwrap();
                    assert_eq!(toggle.is_checked().await.unwrap(), !reminders);

                    let updated = schedules::Entity::find_by_id(schedule.id)
                        .one(&journey.admin)
                        .await
                        .unwrap()
                        .unwrap();
                    assert_eq!(updated.schedule_config["reminders_enabled"], !reminders);
                    assert_eq!(updated.schedule_config["dose_slots"], selected);
                    assert_eq!(updated.schedule_config["times"], schedule.schedule_config["times"]);
                    assert_eq!(updated.start_date, schedule.start_date);
                    assert_eq!(updated.end_date, schedule.end_date);
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn medication_onboarding_hides_schedule_reminders_for_supplements() {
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
                        "{}/households/persistence-fixture/medications/new?category=vitamin",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                page.get_by_label("Name", true)
                    .fill("Synthetic vitamin", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Continue"))
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_label("Person", true)
                    .select_option("73001", None)
                    .await
                    .unwrap();
                expect(page.locator("#wizard-reminders"))
                    .to_be_hidden()
                    .await
                    .unwrap();
                expect(page.locator("#wizard-reminders"))
                    .to_be_disabled()
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

async fn guardian_recovery_screen(viewport: Viewport, screenshot: &'static str) {
    harness::journey(viewport, |journey| {
        Box::pin(async move {
            fixtures::browser::seed_guardian_recovery(&journey.admin, false).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            page.goto(
                &format!(
                    "{}/households/persistence-fixture/admin/carer_relationships",
                    journey.origin
                ),
                None,
            )
            .await
            .unwrap();
            page.get_by_role(AriaRole::Link, named("Recover a minor's guardian"))
                .click(None)
                .await
                .unwrap();
            page.get_by_role(AriaRole::Link, named("Review recovery"))
                .click(None)
                .await
                .unwrap();
            expect(page.get_by_role(
                AriaRole::Heading,
                named("Recover guardian: Synthetic recovery child"),
            ))
            .to_be_visible()
            .await
            .unwrap();
            expect(page.get_by_label("Eligible adult", true))
                .to_be_visible()
                .await
                .unwrap();
            expect(page.get_by_label(
                "I confirm that I want to appoint this adult as guardian.",
                true,
            ))
            .to_be_visible()
            .await
            .unwrap();
            let path = std::path::Path::new("docs/screenshots/browser-journeys")
                .join(format!("{screenshot}.png"));
            page.screenshot_to_file(
                &path,
                ScreenshotOptions::builder()
                    .animations(Animations::Disabled)
                    .full_page(true)
                    .build(),
            )
            .await
            .unwrap();
        })
    })
    .await;
}

async fn guardian_recovery_restore_screen(viewport: Viewport, screenshot: &'static str) {
    harness::journey(viewport, |journey| {
        Box::pin(async move {
            fixtures::browser::seed_guardian_recovery(&journey.admin, true).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            page.goto(
                &format!(
                    "{}/households/persistence-fixture/admin/carer_relationships/recover/73994",
                    journey.origin
                ),
                None,
            )
            .await
            .unwrap();
            expect(page.get_by_role(
                AriaRole::Heading,
                named("Recover guardian: Synthetic restore child"),
            ))
            .to_be_visible()
            .await
            .unwrap();
            expect(page.get_by_text(
                "Guardian who will regain access: Linked guardian <care>",
                true,
            ))
            .to_be_visible()
            .await
            .unwrap();
            expect(page.get_by_label(
                "I confirm that I want to restore this guardian's access.",
                true,
            ))
            .to_be_visible()
            .await
            .unwrap();
            let path = std::path::Path::new("docs/screenshots/browser-journeys")
                .join(format!("{screenshot}.png"));
            page.screenshot_to_file(
                &path,
                ScreenshotOptions::builder()
                    .animations(Animations::Disabled)
                    .full_page(true)
                    .build(),
            )
            .await
            .unwrap();
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn guardian_recovery_restore_desktop() {
    guardian_recovery_restore_screen(
        Viewport {
            width: 1440,
            height: 1000,
        },
        "guardian-recovery-restore-desktop",
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn guardian_recovery_restore_mobile() {
    guardian_recovery_restore_screen(
        Viewport {
            width: 390,
            height: 844,
        },
        "guardian-recovery-restore-mobile",
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn guardian_recovery_desktop() {
    guardian_recovery_screen(
        Viewport {
            width: 1440,
            height: 1000,
        },
        "guardian-recovery-desktop",
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn guardian_recovery_mobile() {
    guardian_recovery_screen(
        Viewport {
            width: 390,
            height: 844,
        },
        "guardian-recovery-mobile",
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn account_only_household_entry_works_with_keyboard_at_desktop_and_mobile_sizes() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                fixtures::browser::seed_household_entrant(&journey.admin, false).await;
                let page = &journey.page;
                page.goto(&format!("{}/login", journey.origin), None)
                    .await
                    .unwrap();
                page.get_by_label("Email address", true)
                    .fill("household-entry@example.test", None)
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
                expect(page.get_by_role(AriaRole::Heading, named("Choose a household")))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_label("Household name", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.screenshot_to_file(
                    Path::new("docs/screenshots/household-entry-empty-desktop.png"),
                    None,
                )
                .await
                .unwrap();
                page.set_viewport_size(Viewport {
                    width: 390,
                    height: 844,
                })
                .await
                .unwrap();
                page.screenshot_to_file(
                    Path::new("docs/screenshots/household-entry-empty-mobile.png"),
                    None,
                )
                .await
                .unwrap();
                page.get_by_label("Household name", true)
                    .fill(" ", None)
                    .await
                    .unwrap();
                page.get_by_label("Household name", true)
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Status, None))
                    .to_contain_text("Enter a household name")
                    .await
                    .unwrap();
                page.screenshot_to_file(
                    Path::new("docs/screenshots/household-entry-error-mobile.png"),
                    None,
                )
                .await
                .unwrap();
                let long_unicode_name = format!("Care {}", "😀".repeat(51));
                page.get_by_label("Household name", true)
                    .fill(&long_unicode_name, None)
                    .await
                    .unwrap();
                expect(page.get_by_label("Household name", true))
                    .to_have_value(&long_unicode_name)
                    .await
                    .unwrap();
                page.get_by_label("Household name", true)
                    .fill("Browser care home", None)
                    .await
                    .unwrap();
                page.get_by_label("Household name", true)
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("#dashboard"))
                    .to_be_visible()
                    .await
                    .unwrap();
                assert!(page.url().contains("/households/browser-care-home-"));
                page.screenshot_to_file(
                    Path::new("docs/screenshots/household-entry-dashboard-mobile.png"),
                    None,
                )
                .await
                .unwrap();
                page.set_viewport_size(Viewport {
                    width: 1440,
                    height: 1000,
                })
                .await
                .unwrap();
                page.screenshot_to_file(
                    Path::new("docs/screenshots/household-entry-dashboard-desktop.png"),
                    None,
                )
                .await
                .unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn account_only_invitation_opens_dashboard_at_desktop_and_mobile_sizes() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                fixtures::browser::seed_household_entrant(&journey.admin, true).await;
                let invitation = "browser-account-only-invitation";
                let digest = hex::encode(sha2::Sha256::digest(invitation.as_bytes()));
                fixtures::browser::seed_invitation(&journey.admin, &digest).await;
                let page = &journey.page;
                page.goto(&format!("{}/login", journey.origin), None)
                    .await
                    .unwrap();
                page.get_by_label("Email address", true)
                    .fill("household-entry@example.test", None)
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
                expect(page.get_by_role(AriaRole::Heading, named("Choose a household")))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.goto(
                    &format!("{}/invitations/accept?token={invitation}", journey.origin),
                    None,
                )
                .await
                .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Accept invitation")))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.screenshot_to_file(
                    Path::new("docs/screenshots/household-invitation-desktop.png"),
                    None,
                )
                .await
                .unwrap();
                page.set_viewport_size(Viewport {
                    width: 390,
                    height: 844,
                })
                .await
                .unwrap();
                page.screenshot_to_file(
                    Path::new("docs/screenshots/household-invitation-mobile.png"),
                    None,
                )
                .await
                .unwrap();
                page.get_by_label(
                    "I approve sharing my current and future care plans, pause status and latest dose safety status with this household. Private notes and detailed history stay private. Leaving ends this approval.",
                    true,
                )
                .check(None)
                .await
                .unwrap();
                page.get_by_role(AriaRole::Button, named("Accept invitation"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("#dashboard"))
                    .to_be_visible()
                    .await
                    .unwrap();
                assert!(
                    page.url()
                        .ends_with("/households/persistence-fixture/dashboard")
                );
                page.screenshot_to_file(
                    Path::new("docs/screenshots/household-invitation-dashboard-mobile.png"),
                    None,
                )
                .await
                .unwrap();
                page.set_viewport_size(Viewport {
                    width: 1440,
                    height: 1000,
                })
                .await
                .unwrap();
                page.screenshot_to_file(
                    Path::new("docs/screenshots/household-invitation-dashboard-desktop.png"),
                    None,
                )
                .await
                .unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn household_member_table_and_confirmation_at_desktop_and_mobile() {
    for (viewport, screenshot) in [
        (
            Viewport {
                width: 1440,
                height: 1000,
            },
            "members-desktop",
        ),
        (
            Viewport {
                width: 390,
                height: 844,
            },
            "members-mobile",
        ),
        (
            Viewport {
                width: 320,
                height: 844,
            },
            "members-narrow",
        ),
    ] {
        harness::journey(viewport, |journey| {
            Box::pin(async move {
                fixtures::browser::seed_suspended_members(&journey.admin).await;
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/admin/users?status=suspended",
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
                expect(page.get_by_role(AriaRole::Heading, named("Members")))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.locator("tbody"))
                    .to_contain_text("Inactive member")
                    .await
                    .unwrap();
                expect(page.locator("tbody"))
                    .to_contain_text("inactive@example.test")
                    .await
                    .unwrap();
                expect(page.locator("tbody"))
                    .to_contain_text("Accountless dependant")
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
                page.locator("summary[aria-label='Restore Inactive member']")
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Button, named("Confirm Restore")))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.evaluate::<bool>("() => { window.scrollTo(0,0); return true; }", None::<()>)
                    .await
                    .unwrap();
                page.screenshot_to_file(
                    Path::new(&format!(
                        "docs/screenshots/browser-journeys/{screenshot}.png"
                    )),
                    ScreenshotOptions::builder()
                        .animations(Animations::Disabled)
                        .full_page(true)
                        .build(),
                )
                .await
                .unwrap();
                page.get_by_role(
                    AriaRole::Link,
                    named("Edit household role for Accountless dependant"),
                )
                .click(None)
                .await
                .unwrap();
                expect(page.get_by_role(
                    AriaRole::Heading,
                    named("Edit household role for Accountless dependant"),
                ))
                .to_be_visible()
                .await
                .unwrap();
                expect(page.locator("body[data-navigation-ready]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.evaluate::<bool>("() => { window.scrollTo(0,0); return true; }", None::<()>)
                    .await
                    .unwrap();
                page.screenshot_to_file(
                    Path::new(&format!(
                        "docs/screenshots/browser-journeys/{screenshot}-role.png"
                    )),
                    ScreenshotOptions::builder()
                        .animations(Animations::Disabled)
                        .full_page(true)
                        .build(),
                )
                .await
                .unwrap();
            })
        })
        .await;
    }
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn higher_priority_catalogue_result_prefills_main_and_extra_doses() {
    use med_tracker::models::entities::nhs_dmd_barcode;

    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let now = chrono::Utc::now().naive_utc();
                nhs_dmd_barcode::Entity::insert(nhs_dmd_barcode::ActiveModel {
                    gtin: Set("5021265232062".into()),
                    code: Set("10000000000000001".into()),
                    display: Set("Synthetic NHS Supplement Pack".into()),
                    system: Set("https://dmd.nhs.uk".into()),
                    concept_class: Set(Some("AMPP".into())),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                })
                .exec(&journey.admin)
                .await
                .unwrap();

                harness::sign_in(journey).await;
                let page = &journey.page;
                harness::open_care_section(page, "Medication Finder").await;
                page.get_by_label("Barcode", true)
                    .fill("5021265232062", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Find barcode"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Synthetic NHS Supplement Pack")))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Add this medication"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Add a New Medication")))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Continue"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("#dose_amount"))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.locator("#dose_amount"))
                    .to_have_value("1")
                    .await
                    .unwrap();
                expect(page.locator("#dose_unit"))
                    .to_have_value("tablet")
                    .await
                    .unwrap();
                page.get_by_label("Person", true)
                    .select_option("73001", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Review medication schedule"))
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Continue"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("#extra-option-0-amount"))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.locator("#extra-option-0-amount"))
                    .to_have_value("1")
                    .await
                    .unwrap();
                expect(page.locator("#extra-option-0-unit"))
                    .to_have_value("capsule")
                    .await
                    .unwrap();
                expect(page.locator("#current_supply"))
                    .to_have_value("56")
                    .await
                    .unwrap();
                expect(page.locator("#extra-option-0-current_supply"))
                    .to_have_value("28")
                    .await
                    .unwrap();
                for (width, height, name) in [
                    (1440, 1000, "finder-curated-doses-desktop"),
                    (390, 844, "finder-curated-doses-mobile"),
                ] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    page.locator("[data-extra-option]")
                        .scroll_into_view_if_needed()
                        .await
                        .unwrap();
                    harness::capture(page, name).await;
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn barcode_miss_flows_into_manual_medication_wizard() {
    let viewport = Viewport {
        width: 1440,
        height: 1000,
    };
    harness::journey(viewport, |journey| {
        Box::pin(async move {
            let page = &journey.page;
            harness::sign_in(journey).await;
            harness::open_care_section(page, "Medication Finder").await;
            page.get_by_label("Barcode", true)
                .fill("9999999999999", None)
                .await
                .unwrap();
            for mode in ["barcode", "medicine"] {
                if mode == "medicine" {
                    page.get_by_label("Medicine name", true)
                        .fill("Unmatched synthetic medicine", None).await.unwrap();
                }
                let action = if mode == "barcode" { "Find barcode" } else { "Search medicines" };
                page.get_by_role(AriaRole::Button, named(action))
                    .click(None).await.unwrap();
                expect(page.get_by_role(AriaRole::Status, None))
                    .to_contain_text("No matching product").await.unwrap();
                for (width, height, name) in [(1440, 1000, "desktop"), (390, 844, "mobile")] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    let before_catalogue = page.evaluate::<Vec<bool>>(
                        r#"() => { const catalogue = document.querySelector("[data-medicine-form]"); return ["[data-lookup-status]", "[data-lookup-results]", "[data-manual-entry]"].map(selector => Boolean(document.querySelector(selector).compareDocumentPosition(catalogue) & Node.DOCUMENT_POSITION_FOLLOWING)); }"#,
                        None::<()>,
                    ).await.unwrap();
                    assert_eq!(before_catalogue, vec![mode == "barcode"; 3]);
                    page.evaluate::<bool>(
                        r#"() => { document.querySelector("[data-lookup-status]").scrollIntoView({block: "center"}); return true; }"#,
                        None::<()>,
                    ).await.unwrap();
                    expect(page.get_by_role(AriaRole::Status, None)).to_be_visible().await.unwrap();
                    expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
                    harness::capture(page, &format!("finder-{mode}-miss-{name}")).await;
                }
            }
            page.set_viewport_size(Viewport { width: 1440, height: 1000 }).await.unwrap();
            page.get_by_role(AriaRole::Button, named("Find barcode"))
                .click(None)
                .await
                .unwrap();
            expect(page.get_by_role(AriaRole::Status, None))
                .to_contain_text("No matching product")
                .await
                .unwrap();
            page.get_by_role(AriaRole::Link, named("Enter medication manually"))
                .click(None)
                .await
                .unwrap();
            expect(page.get_by_role(AriaRole::Heading, named("Add a New Medication")))
                .to_be_visible()
                .await
                .unwrap();
            expect(page.locator("[name=\"barcode\"]"))
                .to_have_value("9999999999999")
                .await
                .unwrap();
            page.get_by_label("Name", true)
                .fill("Scanner manual tablets", None)
                .await
                .unwrap();
            page.get_by_role(AriaRole::Button, named("Continue"))
                .click(None)
                .await
                .unwrap();
            expect(page.get_by_role(AriaRole::Heading, named("Dose and schedule")))
                .to_be_visible()
                .await
                .unwrap();
            page.get_by_label("Person", true)
                .select_option("73001", None)
                .await
                .unwrap();
            page.get_by_label("Dose", true)
                .fill("1", None)
                .await
                .unwrap();
            page.get_by_label("Unit", true)
                .select_option("tablet", None)
                .await
                .unwrap();
            page.get_by_role(AriaRole::Button, named("Review medication schedule"))
                .click(None)
                .await
                .unwrap();
            page.get_by_role(AriaRole::Button, named("Continue"))
                .click(None)
                .await
                .unwrap();
            page.get_by_label("Starting Supply", true)
                .fill("28", None)
                .await
                .unwrap();
            page.get_by_role(AriaRole::Button, named("Continue"))
                .click(None)
                .await
                .unwrap();
            page.get_by_label("Warnings", true)
                .fill("Synthetic warning", None)
                .await
                .unwrap();
            page.get_by_role(AriaRole::Button, named("Save Medication"))
                .click(None)
                .await
                .unwrap();
            expect(page.get_by_role(AriaRole::Heading, named("Scanner manual tablets created!")))
                .to_be_visible()
                .await
                .unwrap();
            page.get_by_role(AriaRole::Link, named("Manage Dose Options"))
                .click(None)
                .await
                .unwrap();
            expect(page.locator("text=/Current supply: 28(\\.0+)?$/"))
                .to_be_visible()
                .await
                .unwrap();
            page.get_by_role(AriaRole::Link, named("Back to Medication"))
                .click(None)
                .await
                .unwrap();
            page.reload(None).await.unwrap();
            expect(page.get_by_role(AriaRole::Heading, named("Scanner manual tablets")))
                .to_be_visible()
                .await
                .unwrap();
            expect(page.get_by_text("Synthetic warning", true))
                .to_be_visible()
                .await
                .unwrap();
            expect(page.locator("body[data-navigation-ready]"))
                .to_be_visible()
                .await
                .unwrap();
            harness::capture(page, "barcode-miss-desktop").await;
            page.get_by_role(AriaRole::Link, named("Manage Dose Options"))
                .click(None)
                .await
                .unwrap();
            let edit_option = page.get_by_role(
                AriaRole::Link,
                Some(
                    GetByRoleOptions::default()
                        .name("Edit dose option 1 for 1.0 tablet")
                        .exact(false),
                ),
            );
            edit_option.click(None).await.unwrap();
            page.get_by_label("Description", true)
                .fill("Edited dose option", None)
                .await
                .unwrap();
            page.get_by_role(AriaRole::Button, named("Save Dose Option"))
                .click(None)
                .await
                .unwrap();
            expect(page.locator("main"))
                .to_contain_text("Edited dose option")
                .await
                .unwrap();
            page.goto(
                &format!(
                    "{}/households/persistence-fixture/people/73001/treatments",
                    journey.origin
                ),
                None,
            )
            .await
            .unwrap();
            expect(page.locator("main"))
                .to_contain_text("Scanner manual tablets")
                .await
                .unwrap();
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn treatment_forms_create_and_edit_without_losing_clinical_fields() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let page = &journey.page;
                harness::sign_in(journey).await;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/people/73001/treatments/schedules/new",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                page.get_by_label("Medication", true)
                    .select_option("80001", None)
                    .await
                    .unwrap();
                page.get_by_label("Dose amount", true)
                    .fill("0.10", None)
                    .await
                    .unwrap();
                page.get_by_label("Dose unit", true)
                    .select_option("tablet", None)
                    .await
                    .unwrap();
                page.get_by_label("Start date", true)
                    .fill("2026-10-22", None)
                    .await
                    .unwrap();
                assert!(page.evaluate::<bool>(
                    r#"() => document.getElementById("start_date").required && !document.getElementById("end_date").required"#,
                    None::<()>,
                ).await.unwrap());
                page.get_by_label("End date", true)
                    .fill("2026-10-21", None)
                    .await
                    .unwrap();
                page.evaluate::<bool>(
                    r#"() => { document.getElementById("end_date").form.noValidate = true; return true; }"#,
                    None::<()>,
                ).await.unwrap();
                page.get_by_role(AriaRole::Button, named("Add schedule"))
                    .click(None).await.unwrap();
                expect(page.locator("main")).to_contain_text("Check the highlighted fields and try again.")
                    .await.unwrap();
                assert!(page.evaluate::<bool>(
                    r#"() => { const input = document.getElementById("end_date"); return input.getAttribute("aria-invalid") === "true" && input.classList.contains("input-error") && input.parentElement.contains(document.getElementById("end_date-error")) && document.getElementById("dose_amount").value === "0.10"; }"#,
                    None::<()>,
                ).await.unwrap());
                for (width, height, name) in [(1440, 1000, "desktop"), (390, 844, "mobile")] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    assert!(!page.evaluate::<bool>(
                        "() => document.documentElement.scrollWidth > innerWidth", None::<()>,
                    ).await.unwrap());
                    assert!(page.evaluate::<bool>(
                        r#"() => { const start = document.getElementById("start_date").getBoundingClientRect(); const end = document.getElementById("end_date").getBoundingClientRect(); return innerWidth < 640 || Math.abs(start.top - end.top) < 1; }"#, None::<()>,
                    ).await.unwrap());
                    page.screenshot_to_file(
                        Path::new(&format!("docs/screenshots/browser-journeys/schedule-required-date-{name}.png")),
                        ScreenshotOptions::builder().full_page(true).build(),
                    ).await.unwrap();
                }
                page.set_viewport_size(Viewport { width: 1440, height: 1000 }).await.unwrap();
                page.get_by_label("End date", true)
                    .fill("2026-11-22", None)
                    .await
                    .unwrap();
                page.get_by_label("Times", true)
                    .fill("08:00, 20:00", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Add schedule"))
                    .click(None)
                    .await
                    .unwrap();
                let schedule = page.locator("section[aria-labelledby='schedules-heading'] article");
                expect(page.locator("section[aria-labelledby='schedules-heading'] article"))
                    .to_contain_text("0.1 tablet")
                    .await
                    .unwrap();
                expect(page.locator("section[aria-labelledby='schedules-heading'] article"))
                    .to_contain_text("08:00, 20:00")
                    .await
                    .unwrap();
                page.screenshot_to_file(
                    Path::new(
                        "docs/screenshots/browser-journeys/typed-treatment-schedule-desktop.png",
                    ),
                    None,
                )
                .await
                .unwrap();
                schedule
                    .get_by_role(AriaRole::Link, named("Edit schedule"))
                    .click(None)
                    .await
                    .unwrap();
                page.set_viewport_size(Viewport {
                    width: 390,
                    height: 844,
                })
                .await
                .unwrap();
                page.get_by_label("Notes", true)
                    .fill("Typed schedule edit", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Edit schedule"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("section[aria-labelledby='schedules-heading'] article"))
                    .to_contain_text("Typed schedule edit")
                    .await
                    .unwrap();
                expect(page.locator("section[aria-labelledby='schedules-heading'] article"))
                    .to_contain_text("08:00, 20:00")
                    .await
                    .unwrap();
                page.screenshot_to_file(
                    Path::new(
                        "docs/screenshots/browser-journeys/typed-treatment-schedule-mobile.png",
                    ),
                    ScreenshotOptions::builder().full_page(true).build(),
                )
                .await
                .unwrap();
                let assignment =
                    page.locator("section[aria-labelledby='assignments-heading'] article");
                assignment
                    .get_by_role(AriaRole::Link, named("Edit assignment"))
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_label("Notes", true)
                    .fill("Typed assignment edit", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Edit assignment"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("section[aria-labelledby='assignments-heading'] article"))
                    .to_contain_text("Typed assignment edit")
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn legacy_manage_grant_does_not_show_treatment_edit_controls() {
    use med_tracker::models::entities::{grant, schedule};
    use sea_orm::{ActiveValue::Set, EntityTrait};
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let now = chrono::Utc::now().naive_utc();
                grant::Entity::insert(grant::ActiveModel {
                    household_id: Set(72001),
                    household_membership_id: Set(74001),
                    person_id: Set(73002),
                    access_level: Set("manage".into()),
                    relationship_type: Set("parent".into()),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                })
                .exec(&journey.admin)
                .await
                .unwrap();
                schedule::Entity::insert(schedule::ActiveModel {
                    household_id: Set(72001),
                    person_id: Set(73002),
                    medication_id: Set(80001),
                    active: Set(true),
                    dose_amount: Set(Some(sea_orm::prelude::Decimal::new(2, 0))),
                    dose_unit: Set(Some("tablet".into())),
                    dose_cycle: Set(Some(0)),
                    schedule_type: Set(4),
                    schedule_config: Set(serde_json::json!({})),
                    start_date: Set(chrono::NaiveDate::from_ymd_opt(2026, 1, 1)),
                    end_date: Set(chrono::NaiveDate::from_ymd_opt(2027, 1, 1)),
                    portable_id: Set(uuid::Uuid::new_v4().to_string()),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                })
                .exec(&journey.admin)
                .await
                .unwrap();
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/people/73002/treatments",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("section[aria-labelledby='schedules-heading'] article"))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Edit schedule")))
                    .to_have_count(0)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Add schedule")))
                    .to_have_count(0)
                    .await
                    .unwrap();
                harness::capture(page, "legacy-manage-denied-desktop").await;
                page.set_viewport_size(Viewport {
                    width: 390,
                    height: 844,
                })
                .await
                .unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Edit schedule")))
                    .to_have_count(0)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Link, named("Dose records")))
                    .to_be_visible()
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
                page.get_by_role(AriaRole::Navigation, named("Breadcrumb"))
                    .get_by_role(AriaRole::Link, named("Profile details"))
                    .press("Tab", None)
                    .await
                    .unwrap();
                expect(page.locator("section[aria-labelledby='schedules-heading'] h3 a"))
                    .to_be_focused()
                    .await
                    .unwrap();
                page.screenshot_to_file(
                    Path::new("docs/screenshots/browser-journeys/legacy-manage-denied-mobile.png"),
                    ScreenshotOptions::builder().full_page(true).build(),
                )
                .await
                .unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser, not the shared --tests lanes"]
async fn barcode_hit_resolves_existing_medicine_to_refill() {
    let viewport = Viewport {
        width: 390,
        height: 844,
    };
    harness::journey(viewport, |journey| {
        Box::pin(async move {
            let page = &journey.page;
            page.add_init_script(
                r#"window.__cameraStops = 0;
window.__scanSounds = 0;
window.AudioContext = class {
  constructor() { this.currentTime = 0; this.destination = {}; }
  resume() { return Promise.resolve(); }
  createOscillator() { return { connect() {}, start() { window.__scanSounds += 1; }, stop() {}, frequency: { setValueAtTime() {} } }; }
  createGain() { return { connect() {}, gain: { setValueAtTime() {}, exponentialRampToValueAtTime() {} } }; }
};
window.__barcodeScannerTestLibrary = { Html5Qrcode: class {
  static async getCameras() { return [{ id: 'synthetic-camera' }]; }
  async start(_camera, _settings, decoded) { window.__decodeBarcode = decoded; }
  async stop() { window.__cameraStops += 1; }
  clear() {}
} };"#,
            )
            .await
            .unwrap();
            harness::sign_in(journey).await;
            fixtures::seed_barcode_metadata(&journey.admin).await;
            page.get_by_role(AriaRole::Button, named("Scan stock"))
                .click(None)
                .await
                .unwrap();
            let dialog = page.get_by_role(AriaRole::Dialog, named("Scan stock"));
            expect(dialog.clone()).to_be_visible().await.unwrap();
            dialog
                .get_by_role(AriaRole::Button, named("Start Scanner"))
                .click(None)
                .await
                .unwrap();
            expect(dialog.get_by_text("Point the camera at the pack barcode.", false))
                .to_be_visible()
                .await
                .unwrap();
            dialog
                .get_by_role(AriaRole::Button, named("Close scanner"))
                .click(None)
                .await
                .unwrap();
            expect(dialog.clone()).to_be_hidden().await.unwrap();
            let stops: i64 = page
                .evaluate::<i64>("() => window.__cameraStops", None::<()>)
                .await
                .unwrap();
            assert_eq!(stops, 1);
            page.evaluate::<serde_json::Value>(
                "() => window.__decodeBarcode('1234567890123')",
                None::<()>,
            )
            .await
            .unwrap();
            expect(page.locator("#inventory-scan-barcode"))
                .to_have_value("")
                .await
                .unwrap();
            page.get_by_role(AriaRole::Button, named("Scan stock"))
                .click(None)
                .await
                .unwrap();
            dialog
                .get_by_role(AriaRole::Button, named("Start Scanner"))
                .click(None)
                .await
                .unwrap();
            page.evaluate::<serde_json::Value>(
                "() => window.__decodeBarcode('1234567890123')",
                None::<()>,
            )
            .await
            .unwrap();
            let sounds: i64 = page
                .evaluate::<i64>("() => window.__scanSounds", None::<()>)
                .await
                .unwrap();
            assert_eq!(sounds, 1);
            expect(dialog.locator("[data-lookup-status]"))
                .to_be_focused()
                .await
                .unwrap();
            expect(dialog.get_by_text("Medicine found in your household.", false))
                .to_be_visible()
                .await
                .unwrap();
            expect(dialog.get_by_role(AriaRole::Link, named("Add stock · Synthetic tablets · Synthetic cabinet")))
                .to_be_visible()
                .await
                .unwrap();
            expect(dialog.get_by_role(AriaRole::Button, named("Find barcode")))
                .to_be_visible()
                .await
                .unwrap();
            for (width, height, name) in [
                (1440, 1000, "scanner-result-desktop"),
                (390, 844, "scanner-result-mobile"),
            ] {
                page.set_viewport_size(Viewport { width, height })
                    .await
                    .unwrap();
                assert!(
                    !page
                        .evaluate::<bool>(
                            "() => document.documentElement.scrollWidth > innerWidth",
                            None::<()>,
                        )
                        .await
                        .unwrap()
                );
                harness::capture(page, name).await;
            }
            dialog
                .get_by_role(AriaRole::Link, named("Add stock · Synthetic tablets · Synthetic cabinet"))
                .click(None)
                .await
                .unwrap();
            expect(page.get_by_role(AriaRole::Dialog, named("Update stock")))
                .to_be_visible()
                .await
                .unwrap();
            expect(page.locator("body[data-navigation-ready]"))
                .to_be_visible()
                .await
                .unwrap();
            let refill = page.get_by_role(AriaRole::Dialog, named("Update stock"));
            expect(refill.clone())
                .to_contain_text("Synthetic tablets")
                .await
                .unwrap();
            expect(refill.get_by_text("tablets", true))
                .to_be_visible()
                .await
                .unwrap();
            for (width, height, name) in [
                (1440, 1000, "refill-context-desktop"),
                (390, 844, "barcode-hit-mobile"),
            ] {
                page.set_viewport_size(Viewport { width, height })
                    .await
                    .unwrap();
                expect(refill.clone()).to_be_visible().await.unwrap();
                assert!(
                    !page
                        .evaluate::<bool>(
                            "() => document.documentElement.scrollWidth > innerWidth",
                            None::<()>,
                        )
                        .await
                        .unwrap()
                );
                expect(page.locator("body[data-navigation-ready]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                harness::capture(page, name).await;
            }
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn medication_finder_typed_lookup_respects_keyboard_focus() {
    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| {
        Box::pin(async move {
            let page = &journey.page;
            page.add_init_script(r#"(() => {
                const fetch = window.fetch.bind(window);
                window.finderLookups = new Map();
                window.fetch = (resource, options) => {
                    const url = new URL(resource, location.origin);
                    if (!url.pathname.endsWith('/medications/lookup')) return fetch(resource, options);
                    return new Promise(resolve => window.finderLookups.set(url.searchParams.get('q'),
                        (body, status) => resolve(new Response(JSON.stringify(body), { status }))));
                };
            })()"#).await.unwrap();
            harness::sign_in(journey).await;
            let inventory = format!("{}/households/persistence-fixture/medications", journey.origin);
            page.goto(&format!("{inventory}/finder"), None).await.unwrap();
            let catalogue = page.locator("#medicine-name");
            let status = page.locator("[data-lookup-status]");
            let search = page.locator("[data-medicine-form] [type=submit]");
            let matches = serde_json::json!({
                "matches": [
                    { "id": 80001, "name": "Synthetic tablets", "location": "Synthetic cabinet", "current_supply": "10" },
                    { "id": 80002, "name": "Synthetic tablets", "location": "Travel bag", "current_supply": "20" }
                ],
                "results": [],
                "permissions": { "can_create": true }
            });
            catalogue.fill("Synthetic catalogue", None).await.unwrap();
            page.keyboard().press("Enter", None).await.unwrap();
            finish_finder_lookup(page, "Synthetic catalogue", &matches, 200).await;
            expect(status.clone()).to_be_focused().await.unwrap();
            let cabinet = page.get_by_role(AriaRole::Link, named("Add stock · Synthetic tablets · Synthetic cabinet"));
            let bag = page.get_by_role(AriaRole::Link, named("Add stock · Synthetic tablets · Travel bag"));
            page.keyboard().press("Tab", None).await.unwrap();
            expect(cabinet.clone()).to_be_focused().await.unwrap();
            expect(cabinet).to_have_text("Add stock").await.unwrap();
            page.keyboard().press("Tab", None).await.unwrap();
            expect(bag).to_be_focused().await.unwrap();
            harness::capture(page, "finder-keyboard-results-desktop").await;

            catalogue.fill("Tab away", None).await.unwrap();
            page.keyboard().press("Enter", None).await.unwrap();
            page.keyboard().press("Tab", None).await.unwrap();
            expect(page.locator("#medicine-form")).to_be_focused().await.unwrap();
            page.keyboard().press("Shift+Tab", None).await.unwrap();
            expect(catalogue.clone()).to_be_focused().await.unwrap();
            finish_finder_lookup(page, "Tab away", &matches, 200).await;
            expect(status.clone()).to_contain_text("Possible matches found").await.unwrap();
            expect(catalogue.clone()).to_be_focused().await.unwrap();

            catalogue.fill("Before editing", None).await.unwrap();
            page.keyboard().press("Enter", None).await.unwrap();
            expect(status.clone()).to_have_text("Searching medicines…").await.unwrap();
            catalogue.fill("Still editing", None).await.unwrap();
            finish_finder_lookup(page, "Before editing", &matches, 200).await;
            expect(status.clone()).to_contain_text("Possible matches found").await.unwrap();
            expect(catalogue.clone()).to_be_focused().await.unwrap();

            catalogue.fill("Superseded", None).await.unwrap();
            page.keyboard().press("Enter", None).await.unwrap();
            expect(status.clone()).to_have_text("Searching medicines…").await.unwrap();
            catalogue.fill("Latest", None).await.unwrap();
            search.press("Enter", None).await.unwrap();
            finish_finder_lookup(page, "Superseded", &matches, 200).await;
            finish_finder_lookup(page, "Latest", &serde_json::json!({
                "matches": [],
                "results": [{ "display": "Synthetic catalogue result" }],
                "permissions": { "can_create": true }
            }), 200).await;
            expect(status.clone()).to_have_text("Product found. Review the details before adding it.").await.unwrap();
            expect(status.clone()).to_be_focused().await.unwrap();

            for (query, response, message) in [
                ("Missing product", 200, "No matching product."),
                ("Lookup error", 503, "Medication search is temporarily unavailable."),
            ] {
                catalogue.fill(query, None).await.unwrap();
                page.keyboard().press("Enter", None).await.unwrap();
                finish_finder_lookup(page, query, &serde_json::json!({ "results": [], "permissions": {} }), response).await;
                expect(status.clone()).to_contain_text(message).await.unwrap();
                if response == 200 {
                    expect(status.clone()).to_be_focused().await.unwrap();
                    page.keyboard().press("Tab", None).await.unwrap();
                    expect(page.get_by_role(AriaRole::Link, named("Enter medication manually")))
                        .to_be_focused().await.unwrap();
                } else {
                    expect(catalogue.clone()).to_be_focused().await.unwrap();
                }
            }

            page.set_viewport_size(Viewport { width: 390, height: 844 }).await.unwrap();
            page.goto(&inventory, None).await.unwrap();
            let scanner = page.get_by_role(AriaRole::Button, named("Scan stock"));
            scanner.press("Enter", None).await.unwrap();
            let barcode = page.locator("#inventory-scan-barcode");
            barcode.fill("1234567890123", None).await.unwrap();
            page.keyboard().press("Enter", None).await.unwrap();
            finish_finder_lookup(page, "1234567890123", &matches, 200).await;
            expect(status.clone()).to_be_focused().await.unwrap();
            harness::capture(page, "finder-keyboard-results-mobile").await;

            barcode.fill("1234567890125", None).await.unwrap();
            page.keyboard().press("Enter", None).await.unwrap();
            finish_finder_lookup(page, "1234567890125", &serde_json::json!({ "results": [], "permissions": {} }), 200).await;
            expect(status.clone()).to_have_text("No matching product. You can enter the medication manually.").await.unwrap();
            expect(status.clone()).to_be_focused().await.unwrap();
            page.keyboard().press("Tab", None).await.unwrap();
            expect(page.get_by_role(AriaRole::Link, named("Enter medication manually"))).to_be_focused().await.unwrap();

            barcode.fill("1234567890124", None).await.unwrap();
            page.keyboard().press("Enter", None).await.unwrap();
            expect(status.clone()).to_have_text("Searching medicines…").await.unwrap();
            page.keyboard().press("Escape", None).await.unwrap();
            expect(scanner).to_be_focused().await.unwrap();
            finish_finder_lookup(page, "1234567890124", &matches, 200).await;
            expect(page.locator("#inventory-scan-dialog")).to_be_hidden().await.unwrap();
            assert_eq!(page.locator("[data-lookup-results] a").count().await.unwrap(), 0);
        })
    }).await;
}

async fn finish_finder_lookup(
    page: &playwright_rs::protocol::Page,
    query: &str,
    payload: &serde_json::Value,
    status: u16,
) {
    page.evaluate::<()>(
        r#"async ({ query, payload, status }) => {
            const deadline = performance.now() + 4000;
            while (!window.finderLookups.has(query) && performance.now() < deadline)
                await new Promise(requestAnimationFrame);
            const finish = window.finderLookups.get(query);
            window.finderLookups.delete(query);
            finish(payload, status);
            await new Promise(requestAnimationFrame);
        }"#,
        Some(&serde_json::json!({ "query": query, "payload": payload, "status": status })),
    )
    .await
    .unwrap();
}
