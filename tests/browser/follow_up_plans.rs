use med_tracker::models::_entities::{
    carer_relationships, health_event_entries, health_events, household_memberships, people,
    person_access_grants,
};
use playwright_rs::{
    expect,
    protocol::{AriaRole, BrowserContextOptions, EmulateMediaOptions, Media, Page, Viewport},
};

use sea_orm::{ActiveModelTrait, EntityTrait, Set};

use crate::harness;

async fn set_media(page: &Page, media: Media) {
    page.emulate_media(EmulateMediaOptions::builder().media(media).build())
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn personal_recap_resumes_privately_without_creating_an_action() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let reports = format!(
                    "{}/households/persistence-fixture/reports?person_id=73001",
                    journey.origin
                );
                page.goto(&reports, None).await.unwrap();
                page.get_by_role(AriaRole::Link, harness::named("Make a follow-up plan"))
                    .click(None)
                    .await
                    .unwrap();
                let source = page.get_by_label("Source type", true);
                expect(source.clone()).to_be_visible().await.unwrap();
                page.wait_for_load_state(None).await.unwrap();
                source.select_option("recollection", None).await.unwrap();
                let notes = page.get_by_label("Source notes", true);
                let corrected = "I remember the fictional clinic mentioning Wednesday.";
                notes.fill("I remember Tuesday.", None).await.unwrap();
                expect(page.get_by_text("Saved", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                notes.fill(corrected, None).await.unwrap();
                expect(page.get_by_text("Saved", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                set_media(page, Media::Print).await;
                expect(notes.clone()).to_be_hidden().await.unwrap();
                set_media(page, Media::Screen).await;
                expect(notes.clone()).to_be_visible().await.unwrap();
                let draft = page.url();
                page.goto(&format!("{}/account/security", journey.origin), None)
                    .await
                    .unwrap();
                page.locator("#security form[action='/logout'] button")
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, harness::named("Welcome back")))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.goto(&draft, None).await.unwrap();
                assert!(!page.content().await.unwrap().contains(corrected));
                harness::sign_in(journey).await;
                page.goto(&reports, None).await.unwrap();
                page.get_by_role(AriaRole::Link, harness::named("Resume draft"))
                    .click(None)
                    .await
                    .unwrap();
                expect(source.clone())
                    .to_have_value("recollection")
                    .await
                    .unwrap();
                expect(source)
                    .to_contain_text("Personal recap")
                    .await
                    .unwrap();
                expect(page.get_by_text("your own recollection", false))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(notes).to_have_value(corrected).await.unwrap();
                expect(page.get_by_label("Action wording", true))
                    .to_have_value("")
                    .await
                    .unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    for theme in ["light", "dark"] {
                        harness::device_appearance(page, theme).await;
                        harness::capture(page, &format!("personal-recap-{size}-{theme}")).await;
                    }
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn reports_opens_the_signed_in_persons_manual_follow_up_plan() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                person_access_grants::Entity::delete_by_id(78001)
                    .exec(&journey.admin)
                    .await
                    .unwrap();
                harness::sign_in(journey).await;
                let reports = format!(
                    "{}/households/persistence-fixture/reports?person_id=73001",
                    journey.origin
                );
                let page = &journey.page;
                page.goto(&reports, None).await.unwrap();
                expect(page.locator("body[data-navigation-ready]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, harness::named("Make a follow-up plan"))
                    .click(None)
                    .await
                    .unwrap();
                expect(
                    page.get_by_role(AriaRole::Heading, harness::named("Make a follow-up plan")),
                )
                .to_be_visible()
                .await
                .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Synthetic adult")
                    .await
                    .unwrap();
                expect(page.get_by_label("Action wording", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.wait_for_load_state(None).await.unwrap();
                let incomplete = "Note which nights";
                page.get_by_label("Action wording", true)
                    .fill(incomplete, None)
                    .await
                    .unwrap();
                expect(page.get_by_text("Saved", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                let draft = page.url();
                page.goto(&format!("{}/account/security", journey.origin), None)
                    .await
                    .unwrap();
                page.locator("#security form[action='/logout'] button")
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, harness::named("Welcome back")))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.goto(&draft, None).await.unwrap();
                assert!(!page.content().await.unwrap().contains(incomplete));
                harness::sign_in(journey).await;
                page.goto(&reports, None).await.unwrap();
                page.get_by_role(AriaRole::Link, harness::named("Resume draft"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_label("Action wording", true))
                    .to_have_value(incomplete)
                    .await
                    .unwrap();
                page.wait_for_load_state(None).await.unwrap();
                page.get_by_role(AriaRole::Button, harness::named("Discard"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_text("Saved", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_label("Action wording", true))
                    .to_have_value("")
                    .await
                    .unwrap();
                page.goto(&draft, None).await.unwrap();
                expect(page.get_by_label("Action wording", true))
                    .to_have_value("")
                    .await
                    .unwrap();
                page.goto(&reports, None).await.unwrap();
                expect(page.get_by_role(AriaRole::Link, harness::named("View plan")))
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
async fn follow_up_plan_print_preview_keeps_unfinished_and_private_details_out() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let reports = format!(
                    "{}/households/persistence-fixture/reports?person_id=73001",
                    journey.origin
                );
                let page = &journey.page;
                page.goto(&reports, None).await.unwrap();
                page.get_by_role(AriaRole::Link, harness::named("Make a follow-up plan"))
                    .click(None)
                    .await
                    .unwrap();

                let now = chrono::Utc::now().naive_utc();
                people::ActiveModel {
                    id: Set(73005),
                    date_of_birth: Set(chrono::NaiveDate::from_ymd_opt(1982, 1, 1)),
                    ..Default::default()
                }
                .update(&journey.admin)
                .await
                .unwrap();
                let recipient = household_memberships::ActiveModel {
                    household_id: Set(72001),
                    person_id: Set(73005),
                    role: Set("administrator".into()),
                    joined_at: Set(now),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                expect(page.get_by_label("Action wording", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                let draft_url = page.url();
                let source = "Fictional notes from Bay Medical Centre";
                let diary = "For the next week, I’ll note which nights pain wakes me up.";
                let promise = "My GP said they would send a referral for a home assessment.";
                let question = "When should I come back for a review?";
                let incomplete = "Unfinished draft wording";
                let wording = page.get_by_label("Action wording", true);
                let responsibility = page.get_by_label("Who will act?", true);
                let confirm = page.get_by_role(AriaRole::Button, harness::named("Confirm action"));

                page.get_by_label("Source type", true)
                    .select_option("recollection", None)
                    .await
                    .unwrap();
                page.get_by_label("Source notes", true)
                    .fill(source, None)
                    .await
                    .unwrap();
                wording.fill(diary, None).await.unwrap();
                responsibility.select_option("me", None).await.unwrap();
                confirm.clone().click(None).await.unwrap();
                expect(wording.clone()).to_have_value("").await.unwrap();

                wording.fill(promise, None).await.unwrap();
                responsibility
                    .select_option("practice", None)
                    .await
                    .unwrap();
                page.get_by_label("Known date (optional)", true)
                    .fill("2026-12-15", None)
                    .await
                    .unwrap();
                confirm.click(None).await.unwrap();
                expect(wording.clone()).to_have_value("").await.unwrap();

                wording.fill(question, None).await.unwrap();
                page.get_by_role(AriaRole::Button, harness::named("Keep as a question"))
                    .click(None)
                    .await
                    .unwrap();
                expect(wording.clone()).to_have_value("").await.unwrap();

                wording.fill(incomplete, None).await.unwrap();
                expect(page.get_by_text("Saved", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                set_media(page, Media::Print).await;
                expect(wording.clone()).to_be_hidden().await.unwrap();
                expect(page.get_by_label("Source type", true))
                    .to_be_hidden()
                    .await
                    .unwrap();
                set_media(page, Media::Screen).await;
                page.goto(&reports, None).await.unwrap();
                page.get_by_role(AriaRole::Link, harness::named("View plan"))
                    .click(None)
                    .await
                    .unwrap();

                expect(page.get_by_role(AriaRole::Link, harness::named("Print my plan")))
                    .to_be_visible()
                    .await
                    .unwrap();
                let plan_url = page.url();
                page.get_by_role(
                    AriaRole::Button,
                    harness::named(&format!("Bring to next visit: {question}")),
                )
                .press("Enter", None)
                .await
                .unwrap();
                expect(page.get_by_role(
                    AriaRole::Heading,
                    harness::named("Questions for my next visit"),
                ))
                .to_be_visible()
                .await
                .unwrap();
                expect(page.get_by_text(question, true))
                    .to_have_count(1)
                    .await
                    .unwrap();
                for text in [diary, promise, question, "Awaiting confirmation"] {
                    expect(page.get_by_text(text, false))
                        .to_be_visible()
                        .await
                        .unwrap();
                }
                assert!(!page.content().await.unwrap().contains(incomplete));
                expect(page.get_by_text("from a personal recap", false).first())
                    .to_be_visible()
                    .await
                    .unwrap();
                page.get_by_text("Source information", true)
                    .first()
                    .click(None)
                    .await
                    .unwrap();
                let private_source = page.get_by_text(source, true).first();
                expect(private_source.clone())
                    .to_be_visible()
                    .await
                    .unwrap();
                set_media(page, Media::Print).await;
                expect(private_source.clone()).to_be_hidden().await.unwrap();
                expect(page.get_by_text("Source information", true).first())
                    .to_be_hidden()
                    .await
                    .unwrap();
                set_media(page, Media::Screen).await;
                expect(private_source).to_be_visible().await.unwrap();
                page.get_by_role(AriaRole::Link, harness::named("Print my plan"))
                    .click(None)
                    .await
                    .unwrap();
                let preview = page.locator("main");
                set_media(page, Media::Print).await;
                expect(page.get_by_text(diary, true))
                    .to_be_visible()
                    .await
                    .unwrap();
                set_media(page, Media::Screen).await;
                for text in [diary, promise, question, "Awaiting confirmation"] {
                    expect(preview.clone()).to_contain_text(text).await.unwrap();
                }
                let html = page.content().await.unwrap();
                assert!(!html.contains(incomplete));
                assert!(!html.contains(source));
                let recipient_context = page
                    .context()
                    .unwrap()
                    .browser()
                    .unwrap()
                    .new_context_with_options(
                        BrowserContextOptions::builder()
                            .viewport(Viewport {
                                width: 390,
                                height: 844,
                            })
                            .build(),
                    )
                    .await
                    .unwrap();
                let received = recipient_context.new_page().await.unwrap();
                sign_in_carer(&received, &journey.origin).await;
                let shared_tasks = format!(
                    "{}/households/persistence-fixture/reports/shared-follow-up",
                    journey.origin
                );
                let ordinary_reports =
                    format!("{}/households/persistence-fixture/reports", journey.origin);
                assert_eq!(
                    received
                        .goto(&ordinary_reports, None)
                        .await
                        .unwrap()
                        .unwrap()
                        .status(),
                    200
                );
                assert_private_plan(page, &received, &draft_url, &plan_url).await;
                assert_no_tasks(&received, &shared_tasks, diary).await;

                let care = carer_relationships::ActiveModel {
                    household_id: Set(72001),
                    patient_id: Set(73001),
                    carer_id: Set(73005),
                    relationship_type: Set(Some("family_member".into())),
                    active: Set(true),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                let grant = person_access_grants::ActiveModel {
                    household_id: Set(72001),
                    person_id: Set(73001),
                    household_membership_id: Set(recipient.id),
                    carer_relationship_id: Set(Some(care.id)),
                    access_level: Set("view".into()),
                    relationship_type: Set("family_member".into()),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                assert_no_tasks(&received, &shared_tasks, diary).await;
                page.get_by_role(AriaRole::Link, harness::named("Back to my plan"))
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_role(
                    AriaRole::Link,
                    harness::named(&format!("Ask for help with: {diary}")),
                )
                .click(None)
                .await
                .unwrap();
                expect(page.get_by_text(diary, true))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_label("Carer", true))
                    .to_have_value("")
                    .await
                    .unwrap();
                let picker = page.url();
                let preview_html = page.content().await.unwrap();
                for private in [source, incomplete, promise, question] {
                    assert!(!preview_html.contains(private));
                }
                page.get_by_label("Carer", true)
                    .select_option(recipient.id.to_string().as_str(), None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, harness::named("Share task"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_text("Synthetic foreign adult", true))
                    .to_be_visible()
                    .await
                    .unwrap();

                received.goto(&reports, None).await.unwrap();
                received
                    .get_by_role(AriaRole::Link, harness::named("Tasks shared with me"))
                    .click(None)
                    .await
                    .unwrap();
                expect(received.get_by_text(diary, true))
                    .to_be_visible()
                    .await
                    .unwrap();
                let shared_url = received.url();
                let control = "Fictional ordinary episode";
                health_events::ActiveModel {
                    household_id: Set(72001),
                    person_id: Set(73001),
                    event_kind: Set(0),
                    started_on: Set(now.date()),
                    title: Set(control.into()),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                let token = "synthetic-follow-up-session";
                crate::fixtures::browser::seed_api_session(
                    &journey.admin,
                    71001,
                    74001,
                    token,
                    77002,
                )
                .await;
                let private = [source, incomplete, promise, question, diary];
                assert_api_exclusions(&journey.origin, token, control, &private).await;
                page.goto(&reports, None).await.unwrap();
                expect(page.get_by_role(AriaRole::Link, harness::named("View plan")))
                    .to_be_visible()
                    .await
                    .unwrap();
                let report = page.content().await.unwrap();
                let gp_url = format!("{ordinary_reports}/gp-appointment?person_id=73001");
                page.goto(&gp_url, None).await.unwrap();
                let reason = "Fictional reason for the separate appointment";
                page.get_by_label("Why I’m here", true)
                    .fill(reason, None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Status, None))
                    .to_have_text("Draft saved")
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, harness::named("Preview A4 brief"))
                    .click(None)
                    .await
                    .unwrap();
                expect(
                    page.get_by_role(AriaRole::Heading, harness::named("GP appointment preview")),
                )
                .to_be_visible()
                .await
                .unwrap();
                expect(page.get_by_text(reason, true))
                    .to_be_visible()
                    .await
                    .unwrap();
                let brief = page.content().await.unwrap();
                for marker in private {
                    assert!(!report.contains(marker));
                    assert!(!brief.contains(marker));
                }
                let html = received.content().await.unwrap();
                for private in [source, incomplete, promise, question] {
                    assert!(!html.contains(private));
                }
                page.goto(&plan_url, None).await.unwrap();
                page.get_by_role(AriaRole::Link, harness::named("Print my plan"))
                    .click(None)
                    .await
                    .unwrap();
                assert_private_plan(page, &received, &draft_url, &plan_url).await;
                assert_eq!(
                    received
                        .goto(&picker, None)
                        .await
                        .unwrap()
                        .unwrap()
                        .status(),
                    404
                );

                page.goto(&picker, None).await.unwrap();
                page.get_by_role(
                    AriaRole::Button,
                    harness::named("Stop sharing with Synthetic foreign adult"),
                )
                .click(None)
                .await
                .unwrap();
                expect(page.get_by_label("Carer", true))
                    .to_have_value("")
                    .await
                    .unwrap();
                assert_no_tasks(&received, &shared_url, diary).await;
                page.get_by_label("Carer", true)
                    .select_option(recipient.id.to_string().as_str(), None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, harness::named("Share task"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_text("Synthetic foreign adult", true))
                    .to_be_visible()
                    .await
                    .unwrap();
                received.goto(&shared_url, None).await.unwrap();
                expect(received.get_by_text(diary, true))
                    .to_be_visible()
                    .await
                    .unwrap();

                page.goto(&plan_url, None).await.unwrap();
                page.get_by_role(
                    AriaRole::Button,
                    harness::named(&format!("Edit task: {diary}")),
                )
                .click(None)
                .await
                .unwrap();
                expect(page.get_by_label("Action wording", true))
                    .to_have_value(diary)
                    .await
                    .unwrap();
                assert_no_tasks(&received, &shared_url, diary).await;
                let edited = "Record how many nights pain wakes me.";
                page.get_by_label("Action wording", true)
                    .fill(edited, None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, harness::named("Confirm action"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_label("Action wording", true))
                    .to_have_value(incomplete)
                    .await
                    .unwrap();
                received.goto(&shared_url, None).await.unwrap();
                let html = received.content().await.unwrap();
                assert!(!html.contains(diary));
                assert!(!html.contains(edited));

                page.goto(&plan_url, None).await.unwrap();
                page.get_by_role(
                    AriaRole::Link,
                    harness::named(&format!("Ask for help with: {edited}")),
                )
                .click(None)
                .await
                .unwrap();
                page.get_by_label("Carer", true)
                    .select_option(recipient.id.to_string().as_str(), None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, harness::named("Share task"))
                    .click(None)
                    .await
                    .unwrap();
                received.goto(&shared_url, None).await.unwrap();
                expect(received.get_by_text(edited, true))
                    .to_be_visible()
                    .await
                    .unwrap();

                person_access_grants::ActiveModel {
                    id: Set(grant.id),
                    expires_at: Set(Some(now)),
                    ..Default::default()
                }
                .update(&journey.admin)
                .await
                .unwrap();
                received.goto(&shared_url, None).await.unwrap();
                assert!(!received.content().await.unwrap().contains(edited));
                recipient_context.close().await.unwrap();
            })
        },
    )
    .await;
}

async fn sign_in_carer(page: &Page, origin: &str) {
    page.goto(&format!("{origin}/login"), None).await.unwrap();
    page.get_by_label("Email address", true)
        .fill("foreign@example.test", None)
        .await
        .unwrap();
    page.get_by_label("Password", true)
        .fill("password", None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, harness::named("Sign in"))
        .click(None)
        .await
        .unwrap();
    page.get_by_role(
        AriaRole::Button,
        harness::named("Open household: Synthetic household"),
    )
    .click(None)
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn follow_up_plan_links_a_recorded_visit_and_keeps_undated_tracking_rows_blank() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let now = chrono::Utc::now();
                let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
                let event = health_events::ActiveModel {
                    household_id: Set(72001),
                    person_id: Set(73001),
                    event_kind: Set(0),
                    started_on: Set(day),
                    title: Set("Fictional episode".into()),
                    created_at: Set(now.naive_utc()),
                    updated_at: Set(now.naive_utc()),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                let visit_id = uuid::Uuid::new_v4().to_string();
                health_event_entries::ActiveModel {
                    portable_id: Set(visit_id.clone()),
                    household_id: Set(72001),
                    health_event_id: Set(event.id),
                    person_id: Set(73001),
                    entry_kind: Set(2),
                    contact_kind: Set(Some("gp_visit".into())),
                    occurred_on: Set(day),
                    title: Set(Some("Fictional GP visit".into())),
                    practice_name: Set(Some("Bay Medical Centre".into())),
                    body: Set("Private consultation notes".into()),
                    created_at: Set(now.fixed_offset()),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                harness::sign_in(journey).await;
                let reports = format!(
                    "{}/households/persistence-fixture/reports?person_id=73001",
                    journey.origin
                );
                let page = &journey.page;
                page.goto(&reports, None).await.unwrap();
                page.get_by_role(AriaRole::Link, harness::named("Make a follow-up plan"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                page.get_by_label("Link a recorded visit (optional)", true)
                    .select_option(visit_id.as_str(), None)
                    .await
                    .unwrap();
                page.get_by_label("Action wording", true)
                    .fill("Note which nights pain wakes me.", None)
                    .await
                    .unwrap();
                page.get_by_label("Who will act?", true)
                    .select_option("me", None)
                    .await
                    .unwrap();
                page.get_by_text("Printable tracking rows", true)
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_label("Number of nights", true)
                    .fill("7", None)
                    .await
                    .unwrap();
                page.get_by_label("What to track", true)
                    .fill("Did pain wake me?", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, harness::named("Confirm action"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_label("Action wording", true))
                    .to_have_value("")
                    .await
                    .unwrap();
                page.goto(&reports, None).await.unwrap();
                page.get_by_role(AriaRole::Link, harness::named("Resume draft"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_label("Link a recorded visit (optional)", true))
                    .to_have_value(&visit_id)
                    .await
                    .unwrap();
                page.goto(&reports, None).await.unwrap();
                page.get_by_role(AriaRole::Link, harness::named("View plan"))
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, harness::named("Print my plan"))
                    .click(None)
                    .await
                    .unwrap();
                let table = page.get_by_role(AriaRole::Table, harness::named("Tracking rows"));
                expect(table.clone())
                    .to_contain_text("Did pain wake me?")
                    .await
                    .unwrap();
                let rows = table.locator("tbody tr");
                expect(rows.clone()).to_have_count(7).await.unwrap();
                for index in 0..7 {
                    expect(rows.nth(index).locator("td").first())
                        .to_have_text("")
                        .await
                        .unwrap();
                }
                assert!(
                    !page
                        .content()
                        .await
                        .unwrap()
                        .contains("Private consultation notes")
                );
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    for theme in ["light", "dark"] {
                        harness::device_appearance(page, theme).await;
                        assert!(
                            page.evaluate::<bool>(
                                r#"() => [...document.querySelectorAll('.follow-up-tracking th')]
                            .every(cell => cell.scrollWidth <= cell.clientWidth)"#,
                                None::<()>
                            )
                            .await
                            .unwrap()
                        );
                        harness::capture(page, &format!("follow-up-plan-{size}-{theme}")).await;
                    }
                }
                page.get_by_role(AriaRole::Link, harness::named("Back to my plan"))
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_text("Reminder and private note", true)
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_label("Remind me at", true)
                    .fill("2030-01-01T10:00", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, harness::named("Set reminder"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_text("Reminder set for", false))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.get_by_text("Reminder and private note", true)
                    .click(None)
                    .await
                    .unwrap();
                let note = "Fictional note about asking a neighbour";
                page.get_by_label("Private note", true)
                    .fill(note, None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, harness::named("Save note"))
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_text("Reminder and private note", true)
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_label("Private note", true))
                    .to_have_value(note)
                    .await
                    .unwrap();
                let task_details = page.get_by_text("Reminder and private note", true);
                task_details.press("Enter", None).await.unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    for theme in ["light", "dark"] {
                        harness::device_appearance(page, theme).await;
                        page.get_by_text("Note which nights pain wakes me.", true)
                            .scroll_into_view_if_needed()
                            .await
                            .unwrap();
                        harness::capture(page, &format!("follow-up-task-{size}-{theme}")).await;
                        task_details.press("Enter", None).await.unwrap();
                        expect(page.get_by_label("Private note", true))
                            .to_have_value(note)
                            .await
                            .unwrap();
                        if size == "mobile" {
                            page.get_by_role(AriaRole::Button, harness::named("Save note"))
                                .evaluate::<bool>(
                                    "button => { button.scrollIntoView({ block: 'center' }); return true; }",
                                    None::<()>,
                                )
                                .await
                                .unwrap();
                        }
                        harness::capture(page, &format!("follow-up-task-details-{size}-{theme}"))
                            .await;
                        task_details.press("Enter", None).await.unwrap();
                    }
                }
                page.get_by_role(AriaRole::Link, harness::named("Print my plan"))
                    .click(None)
                    .await
                    .unwrap();
                assert!(!page.content().await.unwrap().contains(note));
                assert!(!page.content().await.unwrap().contains("2030-01-01"));

                page.get_by_role(AriaRole::Link, harness::named("Back to my plan"))
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_role(
                    AriaRole::Button,
                    harness::named("Mark done: Note which nights pain wakes me."),
                )
                .click(None)
                .await
                .unwrap();
                expect(page.get_by_role(AriaRole::Heading, harness::named("Completed")))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.get_by_role(
                    AriaRole::Button,
                    harness::named("Reopen task: Note which nights pain wakes me."),
                )
                .click(None)
                .await
                .unwrap();
                expect(page.get_by_text("Reminder set for", false))
                    .to_have_count(0)
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

async fn assert_no_tasks(page: &Page, url: &str, wording: &str) {
    assert_eq!(page.goto(url, None).await.unwrap().unwrap().status(), 200);
    expect(page.get_by_text("No tasks are available.", true))
        .to_be_visible()
        .await
        .unwrap();
    assert!(!page.content().await.unwrap().contains(wording));
}

async fn assert_private_plan(owner: &Page, other: &Page, draft: &str, plan: &str) {
    let download = owner.get_by_role(AriaRole::Link, harness::named("Download plan PDF"));
    expect(download.clone()).to_be_visible().await.unwrap();
    let pdf_url = download
        .evaluate::<String>("link => link.href", None::<()>)
        .await
        .unwrap();
    let valid = owner
        .evaluate::<bool>(
            r#"async url => {
            const response = await fetch(url);
            return response.status === 200
                && response.headers.get('content-type') === 'application/pdf'
                && response.headers.get('cache-control') === 'no-store'
                && (await response.text()).startsWith('%PDF-');
        }"#,
            Some(pdf_url.clone()),
        )
        .await
        .unwrap();
    assert!(valid, "owner should receive the current private PDF");
    for url in [draft, plan, pdf_url.as_str()] {
        assert_eq!(other.goto(url, None).await.unwrap().unwrap().status(), 404);
    }
}

async fn assert_api_exclusions(origin: &str, token: &str, control: &str, private: &[&str]) {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for route in [
        "health_events?include_entries=true",
        "sync/snapshot",
        "mobile_snapshot",
    ] {
        let response = client
            .get(format!("{origin}/api/v1/households/72001/{route}"))
            .bearer_auth(token)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK, "{route}");
        let body = response
            .json::<serde_json::Value>()
            .await
            .unwrap()
            .to_string();
        assert!(
            body.contains(control),
            "{route} omitted the ordinary episode"
        );
        for marker in private {
            assert!(!body.contains(*marker), "{route} exposed follow-up content");
        }
    }
}
