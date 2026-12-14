use crate::harness::{self, named};
use base64::Engine as _;
use med_tracker::models::_entities::{
    accounts, household_memberships, medication_dose_occurrences, medication_takes,
    person_medications,
};
use playwright_rs::expect;
use playwright_rs::protocol::{Animations, AriaRole, FilePayload, ScreenshotOptions, Viewport};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set, sea_query::Expr};

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn household_free_profile_preserves_editing_and_personal_history() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                crate::polish_followups::prepare_avatar_storage().await;
                harness::sign_in(journey).await;
                let page = &journey.page;
                let account = accounts::Entity::find()
                    .filter(accounts::Column::Email.eq("persistence@example.test"))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                let profile_icon = page.locator("[data-app-profile] [data-profile-avatar] svg use");
                let saved_icon = profile_icon.get_attribute("href").await.unwrap().unwrap();
                assert!(saved_icon.starts_with("/static/person-avatars.svg#"));
                let assignment = person_medications::Entity::find().filter(person_medications::Column::PersonId.eq(account.person_id)).one(&journey.admin).await.unwrap().unwrap();
                let now = chrono::Utc::now().naive_utc();
                medication_takes::ActiveModel {
                    household_id: Set(assignment.household_id), person_medication_id: Set(Some(assignment.id)),
                    taken_from_medication_id: Set(Some(assignment.medication_id)), dose_amount: Set(Some(sea_orm::prelude::Decimal::new(2, 0))), dose_unit: Set(Some("tablet".into())),
                    taken_at: Set(Some(now)), created_at: Set(now), updated_at: Set(now), ..Default::default()
                }.insert(&journey.admin).await.unwrap();
                let recorder = household_memberships::Entity::find()
                    .filter(household_memberships::Column::HouseholdId.eq(assignment.household_id))
                    .filter(household_memberships::Column::PersonId.eq(account.person_id))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                let scheduled = now - chrono::Duration::days(1);
                medication_dose_occurrences::ActiveModel {
                    household_id: Set(assignment.household_id),
                    person_medication_id: Set(Some(assignment.id)),
                    portable_id: Set(uuid::Uuid::new_v4().to_string()),
                    window_starts_on: Set(scheduled.date()),
                    window_ends_on: Set(Some(scheduled.date())),
                    position: Set(1),
                    scheduled_at: Set(Some(scheduled)),
                    outcome: Set("not_taken".into()),
                    reason: Set(Some("refused".into())),
                    note: Set(Some("Synthetic refused dose".into())),
                    resolved_by_membership_id: Set(Some(recorder.id)),
                    resolved_at: Set(Some(now)),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                household_memberships::Entity::update_many()
                    .col_expr(
                        household_memberships::Column::Status,
                        Expr::value("revoked"),
                    )
                    .col_expr(
                        household_memberships::Column::RevokedAt,
                        Expr::value(chrono::Utc::now().naive_utc()),
                    )
                    .filter(household_memberships::Column::PersonId.eq(account.person_id))
                    .exec(&journey.admin)
                    .await
                    .unwrap();
                page.goto(&format!("{}/households/choose", journey.origin), None)
                    .await
                    .unwrap();
                let directory = std::path::Path::new("docs/screenshots/personal-profile");
                std::fs::create_dir_all(directory).unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    page.screenshot_to_file(&directory.join(format!("arrival-{size}.png")), ScreenshotOptions::builder().full_page(true).build()).await.unwrap();
                }
                page.get_by_role(AriaRole::Link, named("Profile"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("[data-testid=profile-personal-info-card]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.locator("[data-profile-tab=look-and-feel]")).to_be_visible().await.unwrap();
                let tabs = page.locator("[role=tablist]");
                let selected = tabs.locator("[role=tab][aria-selected=true]");
                for (width, appearance) in [(1280, "light"), (320, "dark")] {
                    page.set_viewport_size(Viewport { width, height: 900 }).await.unwrap();
                    harness::device_appearance(page, appearance).await;
                    for (key, id) in [("ArrowRight", "look-and-feel"), ("End", "advanced"), ("ArrowLeft", "notifications"), ("Home", "profile")] {
                        selected.press(key, None).await.unwrap();
                        expect(selected.clone()).to_be_focused().await.unwrap();
                        expect(selected.clone()).to_have_attribute("aria-controls", id).await.unwrap();
                        expect(page.locator(format!("[role=tabpanel]#{id}"))).to_be_visible().await.unwrap();
                        assert!(tabs.evaluate::<bool>(include_str!("section-selection.js"), None::<()>).await.unwrap(), "visible selection and labels at {width}px");
                        if id == "look-and-feel" {
                            page.screenshot_to_file(&directory.join(format!("sections-{width}.png")), ScreenshotOptions::builder().animations(Animations::Disabled).build()).await.unwrap();
                        }
                    }
                }
                let current = page.context().unwrap();
                let welsh = current.browser().unwrap().new_context_with_options(
                    playwright_rs::protocol::BrowserContextOptions::builder()
                        .locale("cy-GB".into())
                        .viewport(Viewport { width: 320, height: 800 })
                        .build()
                ).await.unwrap();
                welsh.add_cookies(&current.cookies(None).await.unwrap()).await.unwrap();
                let translated = welsh.new_page().await.unwrap();
                translated.goto(&format!("{}/profile#look-and-feel", journey.origin), None).await.unwrap();
                expect(translated.locator("[role=tab][aria-selected=true]")).to_have_text("Golwg a theimlad").await.unwrap();
                assert!(translated.locator("[role=tablist]").evaluate::<bool>(include_str!("section-selection.js"), None::<()>).await.unwrap());
                welsh.close().await.unwrap();
                page.set_viewport_size(Viewport { width: 390, height: 844 }).await.unwrap();
                harness::device_appearance(page, "light").await;
                expect(page.locator("#use-display-name")).to_be_visible().await.unwrap();
                assert_eq!(
                    page.locator("[data-app-drawer-layout]")
                        .count()
                        .await
                        .unwrap(),
                    0
                );
                page.locator("#use-display-name").check(None).await.unwrap();
                for name in ["Synthetic account first", "Synthetic account final"] {
                    page.locator("#account-display-name").fill(name, None).await.unwrap();
                    page.locator("#profile-identity-form button[type=submit]").click(None).await.unwrap();
                    expect(page.locator("#profile-identity-form:not([data-submitting]) button[type=submit]")).to_be_focused().await.unwrap();
                    assert_eq!(page.evaluate::<String>("() => document.querySelector('#account-display-name').value", None::<()>).await.unwrap(), name);
                }
                for name in ["Synthetic clinical first", "Synthetic clinical final"] {
                    page.locator("#clinical-name").fill(name, None).await.unwrap();
                    page.locator("#profile-identity-form button[type=submit]").click(None).await.unwrap();
                    expect(page.locator("#profile-identity-form:not([data-submitting]) button[type=submit]")).to_be_focused().await.unwrap();
                    assert_eq!(page.evaluate::<String>("() => document.querySelector('#clinical-name').value", None::<()>).await.unwrap(), name);
                }
                page.locator("#use-display-name").uncheck(None).await.unwrap();
                expect(page.locator("#account-display-name")).not().to_be_visible().await.unwrap();
                page.locator("#profile-identity-form button[type=submit]").click(None).await.unwrap();
                expect(page.locator("#profile-identity-form:not([data-submitting]) button[type=submit]")).to_be_focused().await.unwrap();
                let identity = accounts::Entity::find_by_id(account.id).one(&journey.admin).await.unwrap().unwrap();
                assert_eq!(identity.name.as_deref(), Some("Synthetic clinical final"));
                page.locator("#use-display-name").check(None).await.unwrap();
                assert_eq!(page.evaluate::<String>("() => document.querySelector('#account-display-name').value", None::<()>).await.unwrap(), "Synthetic account final");
                page.locator("#use-display-name").uncheck(None).await.unwrap();
                page.locator("#profile-avatar > summary").click(None).await.unwrap();
                let bytes = base64::engine::general_purpose::STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABAQMAAAAl21bKAAAAA1BMVEX/AAAZ4gk3AAAACklEQVQI12NgAAAAAgAB4iG8MwAAAABJRU5ErkJggg==").unwrap();
                page.locator("#profile-avatar-file").set_input_files_payload(FilePayload::new("synthetic.png", "image/png", bytes), None).await.unwrap();
                page.locator("form[action='/profile/avatar'] button[type=submit]").click(None).await.unwrap();
                expect(page.locator("form[action='/profile/avatar/remove']")).to_be_visible().await.unwrap();
                assert!(page.evaluate::<bool>("async () => { const image = document.querySelector('[data-profile-avatar] img'); await image.decode(); return image.naturalWidth > 0 && new URL(image.src).pathname === '/profile/avatar'; }", None::<()>).await.unwrap());
                page.locator("form[action='/profile/avatar/remove'] button").click(None).await.unwrap();
                expect(page.locator("form[action='/profile/avatar/remove']")).to_have_count(0).await.unwrap();
                expect(page.locator("#profile-avatar > summary svg use")).to_have_attribute("href", &saved_icon).await.unwrap();
                page.locator("#profile-avatar > summary").click(None).await.unwrap();
                page.locator("[data-profile-tab=look-and-feel]").click(None).await.unwrap();
                page.locator("#profile-timezone > summary")
                    .click(None)
                    .await
                    .unwrap();
                page.evaluate::<bool>("() => { document.querySelector('#profile-timezone-select').add(new Option('Invalid/Zone', 'Invalid/Zone')); return true; }", None::<()>).await.unwrap();
                page.locator("#profile-timezone-select").select_option("Invalid/Zone", None).await.unwrap();
                page.locator("#profile-timezone-form button[type=submit]").click(None).await.unwrap();
                expect(page.locator("#profile-timezone-form [role=alert]")).to_be_visible().await.unwrap();
                expect(page.locator("#profile-timezone-form [role=alert]")).to_be_focused().await.unwrap();
                page.screenshot_to_file(&directory.join("invalid-timezone-mobile.png"), ScreenshotOptions::builder().full_page(true).build()).await.unwrap();
                page.locator("#profile-timezone-select")
                    .select_option("America/New_York", None)
                    .await
                    .unwrap();
                page.locator("#profile-timezone-form button[type=submit]")
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("#profile-timezone-summary"))
                    .to_contain_text("America/New_York")
                    .await
                    .unwrap();
                page.reload(None).await.unwrap();
                expect(page.locator("#profile-timezone-summary"))
                    .to_contain_text("America/New_York")
                    .await
                    .unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    for theme in ["default-light", "default-dark"] {
                        page.evaluate::<()>(
                            "theme => { document.documentElement.dataset.theme = theme; document.querySelector('.theme-controller').value = theme; }",
                            Some(&theme),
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
                        page.screenshot_to_file(
                            &directory.join(format!("profile-{size}-{theme}.png")),
                            ScreenshotOptions::builder()
                                .animations(Animations::Disabled)
                                .full_page(true)
                                .build(),
                        )
                        .await
                        .unwrap();
                    }
                }
                page.locator("[data-profile-tab=profile]").click(None).await.unwrap();
                page.get_by_role(AriaRole::Link, named("My taken-dose history"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("My taken-dose history")))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Synthetic tablets"))).to_be_visible().await.unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    assert!(!page.evaluate::<bool>("() => document.documentElement.scrollWidth > innerWidth", None::<()>).await.unwrap());
                    page.screenshot_to_file(
                        &directory.join(format!("history-{size}.png")),
                        ScreenshotOptions::builder().full_page(true).build(),
                    ).await.unwrap();
                }
                page.get_by_role(AriaRole::Link, named("Care history")).click(None).await.unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Care history"))).to_be_visible().await.unwrap();
                let refusal = "li:has-text('Synthetic refused dose')";
                expect(page.locator(refusal)).to_contain_text("Scheduled for").await.unwrap();
                expect(page.locator(refusal)).to_contain_text("Recorded at").await.unwrap();
                let directory = std::path::Path::new("docs/screenshots/care-history");
                std::fs::create_dir_all(directory).unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    assert!(!page.evaluate::<bool>("() => document.documentElement.scrollWidth > innerWidth", None::<()>).await.unwrap());
                    page.screenshot_to_file(
                        &directory.join(format!("{size}.png")),
                        ScreenshotOptions::builder().full_page(true).build(),
                    ).await.unwrap();
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn profile_zip_explains_archive_limits_before_download() {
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
                        "{}/profile?household=persistence-fixture#advanced",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                page.get_by_text("Data exports", true).click(None).await.unwrap();
                let directory = std::path::Path::new("docs/screenshots/personal-profile");
                std::fs::create_dir_all(directory).unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    let warning = page.get_by_text(concat!(env!("MEDTRACKER_WORDMARK"), " cannot restore data from this ZIP"), false);
                    expect(warning).to_be_visible().await.unwrap();
                    let archive =
                        page.get_by_role(AriaRole::Button, named("Unencrypted ZIP archive"));
                    expect(archive.clone())
                        .to_have_attribute("aria-describedby", "profile-zip-warning")
                        .await
                        .unwrap();
                    expect(archive).to_be_visible().await.unwrap();
                    page.evaluate::<()>(
                        "() => { document.querySelector('#profile-zip-warning').scrollIntoView({block: 'center', behavior: 'instant'}); }",
                        None::<()>,
                    )
                        .await
                        .unwrap();
                    page.screenshot_to_file(
                        &directory.join(format!("zip-archive-{size}.png")),
                        ScreenshotOptions::builder()
                            .full_page(false)
                            .animations(Animations::Disabled)
                            .build(),
                    )
                    .await
                    .unwrap();
                }
            })
        },
    )
    .await;
}
