use crate::accessibility_level_a::{assert_no_violations, audit};
use crate::harness::{self, named};
use med_tracker::models::_entities::{
    household_memberships, medication_takes, people, person_household_approvals, person_schedules,
    schedules,
};
use playwright_rs::expect;
use playwright_rs::protocol::{Animations, AriaRole, ScreenshotOptions, Viewport};
use sea_orm::{ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set};

const GUARDIAN_NOTE: &str = "Guardian private note Q7Z";
const PRIVATE_TAKE: &str = "7.77";
const DIRECTORY: &str = "docs/screenshots/care-sharing";

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn guardian_avatar_picker_names_the_dependent_and_updates_other_households() {
    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| {
        Box::pin(async move {
            crate::fixtures::browser::seed_dependent_sharing(&journey.admin).await;
            let name = "Jordan Alexandra Morgan-Fernández of the Synthetic Care Household";
            for (id, key) in [(73001, 2), (73003, 7), (73005, 5)] {
                let mut model = people::ActiveModel { id: Set(id), avatar_key: Set(key), ..Default::default() };
                if id == 73003 { model.name = Set(name.into()); }
                model.update(&journey.admin).await.unwrap();
            }
            crate::dashboard_timeline::seed_medication(journey, 80701, "Synthetic avatar journey tablets").await;
            let self_dose = crate::dashboard_timeline::seed_schedule(journey, 80701, 73001, &["00:00".into()]).await;
            crate::dashboard_timeline::seed_medication(journey, 80702, "Synthetic dependent tablets").await;
            let dependent_dose = crate::dashboard_timeline::seed_schedule(journey, 80702, 73003, &["00:00".into()]).await;
            harness::sign_in(journey).await;
            accept_dependent_sharing(journey).await;

            let page = &journey.page;
            let detail = format!("{}/households/persistence-fixture/people/73003", journey.origin);
            page.goto(&detail, None).await.unwrap();
            expect(page.get_by_role(AriaRole::Heading, named(name))).to_be_visible().await.unwrap();
            let own_avatar = page.locator("main h1").locator("xpath=../..").locator("svg use").first();
            expect(own_avatar.clone()).to_have_attribute("href", "/static/person-avatars.svg#rocket").await.unwrap();
            let chooser = page.get_by_text("Choose an avatar", true);
            if chooser.count().await.unwrap() == 0 {
                let before = std::path::Path::new("target/guardian-avatar-before");
                std::fs::create_dir_all(before).unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport {width, height}).await.unwrap();
                    page.screenshot_to_file(&before.join(format!("{size}.png")), ScreenshotOptions::builder().full_page(true).build()).await.unwrap();
                }
            }
            chooser.press("Enter", None).await.unwrap();
            let picker = page.locator("[data-avatar-picker]");
            expect(picker.get_by_text(name, true)).to_be_visible().await.unwrap();
            let radio = |name| picker.get_by_role(AriaRole::Radio, named(name));
            let preview = picker.locator("[data-avatar-preview] svg use");
            radio("Rocket").press("ArrowRight", None).await.unwrap();
            expect(radio("Sailing boat")).to_be_focused().await.unwrap();
            expect(preview.clone()).to_have_attribute("href", "/static/person-avatars.svg#sailing-boat").await.unwrap();
            expect(own_avatar.clone()).to_have_attribute("href", "/static/person-avatars.svg#rocket").await.unwrap();
            picker.get_by_role(AriaRole::Button, named("Cancel")).press("Enter", None).await.unwrap();
            expect(chooser.clone()).to_be_focused().await.unwrap();
            expect(own_avatar.clone()).to_have_attribute("href", "/static/person-avatars.svg#rocket").await.unwrap();
            chooser.press("Enter", None).await.unwrap();
            expect(radio("Rocket")).to_be_checked().await.unwrap();
            radio("Flower").press("Space", None).await.unwrap();
            expect(preview).to_have_attribute("href", "/static/person-avatars.svg#flower").await.unwrap();

            let screenshots = std::path::Path::new("docs/screenshots/guardian-avatar-picker");
            std::fs::create_dir_all(screenshots).unwrap();
            for (size, width, height, appearance) in [("desktop", 1440, 1000, "light"), ("desktop", 1440, 1000, "dark"), ("mobile", 390, 844, "light"), ("mobile", 390, 844, "dark")] {
                page.set_viewport_size(Viewport { width, height }).await.unwrap();
                harness::device_appearance(page, appearance).await;
                assert!(picker.evaluate::<bool>("form => form.scrollWidth === form.clientWidth && document.documentElement.scrollWidth <= innerWidth", None::<()>).await.unwrap());
                page.screenshot_to_file(&screenshots.join(format!("preview-{size}-{appearance}.png")), ScreenshotOptions::builder().animations(Animations::Disabled).full_page(true).build()).await.unwrap();
            }
            assert_no_violations(&[audit(page, "guardian-avatar-picker").await]);
            let visible_between_bars = r#"notice => {
                const box = notice.getBoundingClientRect();
                const top = document.querySelector('.shell-header').getBoundingClientRect().bottom;
                const bottom = document.querySelector('[data-mobile-shortcuts]').getBoundingClientRect().top;
                return box.top >= top && box.bottom <= bottom;
            }"#;
            // SeaORM and SeaQuery do not build trigger DDL; the harness clones this test's database.
            journey.admin.execute_unprepared("CREATE FUNCTION reject_browser_avatar_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.item_type='Person' AND NEW.object_changes::jsonb ? 'avatar_source' THEN RAISE EXCEPTION 'Synthetic browser avatar audit failure'; END IF; RETURN NEW; END $$; CREATE TRIGGER reject_browser_avatar_audit BEFORE INSERT ON versions FOR EACH ROW EXECUTE FUNCTION reject_browser_avatar_audit()").await.unwrap();
            picker.get_by_role(AriaRole::Button, named("Save avatar")).press("Enter", None).await.unwrap();
            let error = page.locator("[data-managed-avatar-feedback][role=alert]");
            expect(error.clone()).to_be_focused().await.unwrap();
            expect(error.clone()).to_contain_text(name).await.unwrap();
            assert!(error.evaluate::<bool>(visible_between_bars, None::<()>).await.unwrap());
            expect(own_avatar.clone()).to_have_attribute("href", "/static/person-avatars.svg#rocket").await.unwrap();
            page.screenshot_to_file(&screenshots.join("retry-mobile-dark.png"), ScreenshotOptions::builder().full_page(true).build()).await.unwrap();
            journey.admin.execute_unprepared("DROP TRIGGER reject_browser_avatar_audit ON versions; DROP FUNCTION reject_browser_avatar_audit()").await.unwrap();
            radio("Flower").press("Space", None).await.unwrap();
            picker.get_by_role(AriaRole::Button, named("Save avatar")).press("Enter", None).await.unwrap();
            let confirmation = page.get_by_text(&format!("Avatar saved for {name}."), true);
            expect(confirmation.clone()).to_be_focused().await.unwrap();
            assert!(confirmation.evaluate::<bool>(visible_between_bars, None::<()>).await.unwrap());
            expect(own_avatar.clone()).to_have_attribute("href", "/static/person-avatars.svg#flower").await.unwrap();
            page.screenshot_to_file(&screenshots.join("saved-mobile-dark.png"), ScreenshotOptions::builder().full_page(true).build()).await.unwrap();
            page.reload(None).await.unwrap();
            expect(own_avatar).to_have_attribute("href", "/static/person-avatars.svg#flower").await.unwrap();
            page.goto(&format!("{}/households/persistence-fixture/dashboard?dashboard_person_id=all", journey.origin), None).await.unwrap();
            let everyone = page.locator("[data-testid=dashboard-person-selector-disclosure]");
            everyone.locator("summary").press("Enter", None).await.unwrap();
            for (id, recipient) in [(73001, "Synthetic adult"), (73003, name)] {
                let option = everyone.locator(format!("[data-person-id='{id}']"));
                expect(option.clone()).to_contain_text(recipient).await.unwrap();
                let target = option.evaluate::<String>("link => link.href", None::<()>).await.unwrap();
                assert!(url::Url::parse(&target).unwrap().query_pairs()
                    .any(|(key, value)| key == "dashboard_person_id" && value == id.to_string()));
                expect(option.locator("svg use")).to_have_attribute("href", "/static/person-avatars.svg#flower").await.unwrap();
            }
            let selected = everyone.locator("summary");
            let dependent = everyone.locator("[data-person-id='73003']");
            dependent.press("Enter", None).await.unwrap();
            expect(selected.clone()).to_contain_text(name).await.unwrap();
            expect(selected.clone()).to_be_focused().await.unwrap();
            expect(dependent).to_have_attribute("aria-current", "true").await.unwrap();
            page.evaluate::<()>("() => history.back()", None::<()>).await.unwrap();
            expect(selected).to_contain_text("Everyone").await.unwrap();
            for (id, recipient, schedule) in [(73001, "Synthetic adult", self_dose.id), (73003, name, dependent_dose.id)] {
                let action = page.locator(format!("button[data-dashboard-action][data-dose-form-url*='record_source_id={schedule}&']:visible")).first();
                let form_url = action.get_attribute("data-dose-form-url").await.unwrap().unwrap();
                assert!(form_url.contains(&format!("record_person_id={id}&")));
                action.press("Enter", None).await.unwrap();
                let dialog = page.locator("#record-dose-dialog");
                expect(dialog.clone()).to_contain_text(recipient).await.unwrap();
                expect(dialog.locator("[name=source_id]")).to_have_value(&schedule.to_string()).await.unwrap();
                page.keyboard().press("Escape", None).await.unwrap();
                expect(dialog).to_be_hidden().await.unwrap();
            }
            page.goto(&format!("{}/profile", journey.origin), None).await.unwrap();
            expect(page.locator("main [data-profile-avatar] svg use").first()).to_have_attribute("href", "/static/person-avatars.svg#flower").await.unwrap();
            assert_eq!(people::Entity::find_by_id(73005).one(&journey.admin).await.unwrap().unwrap().avatar_key, 5);

            foreign_sign_in(journey).await;
            page.goto(&format!("{}/households/foreign-fixture/people/73003", journey.origin), None).await.unwrap();
            expect(page.get_by_role(AriaRole::Heading, named(name))).to_be_visible().await.unwrap();
            expect(page.locator("main h1").locator("xpath=../..").locator("svg use").first()).to_have_attribute("href", "/static/person-avatars.svg#flower").await.unwrap();
            expect(page.get_by_text("Choose an avatar", true)).to_have_count(0).await.unwrap();
            page.goto(&format!("{}/households/foreign-fixture/dashboard?dashboard_person_id=all", journey.origin), None).await.unwrap();
            let option = page.locator("[data-testid=dashboard-person-selector-disclosure]");
            option.locator("summary").press("Enter", None).await.unwrap();
            let target = option.locator("[data-person-id='73003']");
            expect(target.clone()).to_contain_text(name).await.unwrap();
            expect(target.locator("svg use")).to_have_attribute("href", "/static/person-avatars.svg#flower").await.unwrap();
        })
    }).await;
}

async fn create_dependent_plan(
    journey: &harness::Journey,
) -> (schedules::Model, person_schedules::Model) {
    create_dependent_plan_with_amount(journey, "2").await
}

async fn create_dependent_plan_with_amount(
    journey: &harness::Journey,
    amount: &str,
) -> (schedules::Model, person_schedules::Model) {
    let page = &journey.page;
    page.goto(
        &format!(
            "{}/households/persistence-fixture/people/73003/treatments/schedules/new",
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
        .fill(amount, None)
        .await
        .unwrap();
    page.get_by_label("Dose unit", true)
        .select_option("tablet", None)
        .await
        .unwrap();
    page.get_by_label("Start date", true)
        .fill("2026-01-01", None)
        .await
        .unwrap();
    page.get_by_label("End date", true)
        .fill("2027-12-31", None)
        .await
        .unwrap();
    page.get_by_label("Notes", true)
        .fill(GUARDIAN_NOTE, None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Add schedule"))
        .click(None)
        .await
        .unwrap();
    expect(page.locator("main"))
        .to_contain_text(GUARDIAN_NOTE)
        .await
        .unwrap();
    let origin = schedules::Entity::find()
        .filter(schedules::Column::PersonId.eq(73003))
        .filter(schedules::Column::HouseholdId.eq(72001))
        .one(&journey.admin)
        .await
        .unwrap()
        .unwrap();
    let plan = person_schedules::Entity::find()
        .filter(person_schedules::Column::PersonId.eq(73003))
        .one(&journey.admin)
        .await
        .unwrap()
        .unwrap();
    (origin, plan)
}

async fn dependent_option(journey: &harness::Journey) -> playwright_rs::protocol::SelectOption {
    let dependent = people::Entity::find_by_id(73003)
        .one(&journey.admin)
        .await
        .unwrap()
        .unwrap();
    playwright_rs::protocol::SelectOption::Label(dependent.name)
}

async fn accept_dependent_sharing(journey: &harness::Journey) {
    let page = &journey.page;
    page.goto(
        &format!(
            "{}/invitations/accept?token={}",
            journey.origin,
            crate::fixtures::browser::DEPENDENT_SHARING_TOKEN
        ),
        None,
    )
    .await
    .unwrap();
    page.get_by_label("Dependent whose care will be shared", true)
        .select_option(dependent_option(journey).await, None)
        .await
        .unwrap();
    page.locator("input[name=sharing_consent]")
        .check(None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Accept invitation"))
        .click(None)
        .await
        .unwrap();
    expect(page.get_by_role(AriaRole::Heading, named("Care sharing approved")))
        .to_be_visible()
        .await
        .unwrap();
}

async fn foreign_sign_in(journey: &harness::Journey) {
    let page = &journey.page;
    page.context().unwrap().clear_cookies(None).await.unwrap();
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
        .click(None)
        .await
        .unwrap();
    page.get_by_role(
        AriaRole::Button,
        named("Open household: Synthetic foreign household"),
    )
    .click(None)
    .await
    .unwrap();
}

async fn seed_private_take(journey: &harness::Journey, schedule_id: i64) {
    medication_takes::ActiveModel {
        household_id: Set(72001),
        schedule_id: Set(Some(schedule_id)),
        dose_amount: Set(Some(PRIVATE_TAKE.parse().unwrap())),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(chrono::Utc::now().naive_utc())),
        taken_from_medication_id: Set(Some(80001)),
        portable_id: Set("synthetic-private-take-73003".into()),
        client_uuid: Set(Some("private-take-marker".into())),
        created_at: Set(chrono::Utc::now().naive_utc()),
        updated_at: Set(chrono::Utc::now().naive_utc()),
        ..Default::default()
    }
    .insert(&journey.admin)
    .await
    .unwrap();
}

fn api_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .unwrap()
}

async fn bind_stock(origin: &str, plan: &str, medication: i64, revision: i64) -> reqwest::Response {
    api_client()
        .post(format!(
            "{origin}/api/v1/households/72002/shared_schedules/{plan}/stock_binding"
        ))
        .bearer_auth(crate::fixtures::browser::FOREIGN_BIND_TOKEN)
        .json(&serde_json::json!({
            "medication_id": medication,
            "clinical_revision": revision
        }))
        .send()
        .await
        .unwrap()
}

async fn capture_sharing(page: &playwright_rs::protocol::Page, screen: &str, width: u32) {
    let dir = std::path::Path::new(DIRECTORY);
    std::fs::create_dir_all(dir).unwrap();
    let size = if width < 600 { "mobile" } else { "desktop" };
    for appearance in ["light", "dark"] {
        harness::device_appearance(page, appearance).await;
        assert!(
            page.evaluate::<bool>(
                "() => document.documentElement.scrollWidth <= innerWidth",
                None::<()>
            )
            .await
            .unwrap()
        );
        page.screenshot_to_file(
            &dir.join(format!("{screen}-{size}-{appearance}.png")),
            ScreenshotOptions::builder()
                .animations(Animations::Disabled)
                .full_page(true)
                .build(),
        )
        .await
        .unwrap();
    }
}

async fn renew_guardian_approval(journey: &harness::Journey, page: &playwright_rs::protocol::Page) {
    use med_tracker::models::_entities::household_invitations;
    use sea_orm::{ActiveModelTrait, IntoActiveModel};
    use sha2::{Digest, Sha256};
    let prior = person_household_approvals::Entity::find()
        .filter(person_household_approvals::Column::HouseholdId.eq(72002))
        .filter(person_household_approvals::Column::PersonId.eq(73003))
        .one(&journey.admin)
        .await
        .unwrap()
        .unwrap();
    page.goto(&format!("{}/profile/care-sharing", journey.origin), None)
        .await
        .unwrap();
    page.locator("button[name=review]")
        .press("Enter", None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Confirm withdrawal"))
        .press("Enter", None)
        .await
        .unwrap();
    expect(page.locator("main"))
        .to_contain_text("Care sharing withdrawn")
        .await
        .unwrap();
    let withdrawal = med_tracker::models::_entities::versions::Entity::find()
        .filter(
            med_tracker::models::_entities::versions::Column::ItemType
                .eq("PersonHouseholdApproval"),
        )
        .filter(med_tracker::models::_entities::versions::Column::ItemId.eq(prior.id))
        .filter(med_tracker::models::_entities::versions::Column::Event.eq("withdraw"))
        .one(&journey.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(withdrawal.whodunnit.as_deref(), Some("71001"));
    assert!(withdrawal.actor_membership_id.is_none());
    let member = household_memberships::Entity::find()
        .filter(household_memberships::Column::HouseholdId.eq(prior.household_id))
        .filter(household_memberships::Column::PersonId.eq(prior.person_id))
        .one(&journey.admin)
        .await
        .unwrap()
        .unwrap();
    let left = api_client()
        .delete(format!(
            "{}/api/v1/households/{}/admin/memberships/{}",
            journey.origin, prior.household_id, member.id
        ))
        .bearer_auth(crate::fixtures::browser::FOREIGN_BIND_TOKEN)
        .send()
        .await
        .unwrap();
    assert!(
        left.status().is_success(),
        "departure failed: {}",
        left.status()
    );
    let mut fresh = household_invitations::Entity::find_by_id(prior.invitation_id)
        .one(&journey.admin)
        .await
        .unwrap()
        .unwrap()
        .into_active_model()
        .reset_all();
    let token = uuid::Uuid::new_v4().to_string();
    fresh.id = sea_orm::NotSet;
    fresh.accepted_at = Set(None);
    fresh.token_digest = Set(hex::encode(Sha256::digest(token.as_bytes())));
    fresh.insert(&journey.admin).await.unwrap();
    page.goto(
        &format!("{}/invitations/accept?token={token}", journey.origin),
        None,
    )
    .await
    .unwrap();
    page.get_by_label("Dependent whose care will be shared", true)
        .select_option(dependent_option(journey).await, None)
        .await
        .unwrap();
    page.locator("input[name=sharing_consent]")
        .check(None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Accept invitation"))
        .press("Enter", None)
        .await
        .unwrap();
    expect(page.get_by_role(AriaRole::Heading, named("Care sharing approved")))
        .to_be_visible()
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn guardian_discovery_manager_binds_only_eligible_household_stock() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                crate::fixtures::browser::seed_dependent_sharing(&journey.admin).await;
                harness::sign_in(journey).await;
                let (_, plan) = create_dependent_plan(journey).await;
                create_dependent_plan_with_amount(journey, "3").await;
                accept_dependent_sharing(journey).await;
                let context = journey.page.context().unwrap();
                let guardian = context
                    .browser()
                    .unwrap()
                    .new_context_with_options(
                        playwright_rs::protocol::BrowserContextOptions::builder()
                            .storage_state(context.storage_state(None).await.unwrap())
                            .build(),
                    )
                    .await
                    .unwrap();
                foreign_sign_in(journey).await;
                let page = &journey.page;
                page.goto(
                    &format!("{}/households/foreign-fixture/admin/users", journey.origin),
                    None,
                )
                .await
                .unwrap();
                page.get_by_role(AriaRole::Link, named("Shared care plans"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .not()
                    .to_contain_text(GUARDIAN_NOTE)
                    .await
                    .unwrap();
                expect(page.locator("[name=medication_id][value='80001']"))
                    .to_have_count(0)
                    .await
                    .unwrap();
                let binding_button = |amount: u8| page.get_by_role(AriaRole::Button, named(&format!(
                    "Use this stock Synthetic dependent adult · Synthetic tablets {amount} tablet · 2026-01-01 – 2027-12-31"
                )));
                expect(binding_button(2)).to_be_visible().await.unwrap();
                expect(binding_button(3)).to_be_visible().await.unwrap();
                let stock = binding_button(2).locator("xpath=..").get_by_role(
                    AriaRole::Radio,
                    named("Synthetic foreign medicine (Synthetic foreign cabinet)"),
                );
                expect(stock.clone()).to_be_visible().await.unwrap();
                stock.press("Space", None).await.unwrap();
                expect(stock.clone()).to_be_checked().await.unwrap();
                for width in [1440, 320] {
                    page.set_viewport_size(Viewport { width, height: 900 })
                        .await
                        .unwrap();
                    capture_sharing(page, "manager-stock", width).await;
                }
                assert_no_violations(&[audit(page, "manager-stock").await]);
                let guardian_page = guardian.new_page().await.unwrap();
                renew_guardian_approval(journey, &guardian_page).await;
                binding_button(2)
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("body"))
                    .to_contain_text("You are not authorized to perform this action")
                    .await
                    .unwrap();
                assert!(
                    schedules::Entity::find()
                        .filter(schedules::Column::HouseholdId.eq(72002))
                        .filter(schedules::Column::PersonScheduleId.eq(&plan.id))
                        .one(&journey.admin)
                        .await
                        .unwrap()
                        .is_none()
                );
                use med_tracker::models::_entities::versions;
                assert!(
                    versions::Entity::find()
                        .filter(versions::Column::HouseholdId.eq(72002))
                        .filter(versions::Column::ItemType.eq("SharedStockBinding"))
                        .one(&journey.admin)
                        .await
                        .unwrap()
                        .is_none()
                );
                page.goto(
                    &format!(
                        "{}/households/foreign-fixture/admin/shared-plans?lang=es",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                let spanish_button = page.get_by_role(
                    AriaRole::Button,
                    named("Usar estas existencias Synthetic dependent adult · Synthetic tablets 2 tablet · 2026-01-01 – 2027-12-31"),
                );
                let spanish_stock = spanish_button.locator("xpath=..").get_by_role(
                    AriaRole::Radio,
                    named("Synthetic foreign medicine (Synthetic foreign cabinet)"),
                );
                spanish_stock.press("Space", None).await.unwrap();
                expect(spanish_stock).to_be_checked().await.unwrap();
                spanish_button.press("Enter", None).await.unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Existencias vinculadas")
                    .await
                    .unwrap();
                assert!(page.url().ends_with("/admin/shared-plans?lang=es"));
                let bound = schedules::Entity::find()
                    .filter(schedules::Column::HouseholdId.eq(72002))
                    .filter(schedules::Column::PersonScheduleId.eq(plan.id))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(bound.medication_id, 80002);
                let audit_row = versions::Entity::find()
                    .filter(versions::Column::HouseholdId.eq(72002))
                    .filter(versions::Column::ItemType.eq("SharedStockBinding"))
                    .filter(versions::Column::ItemId.eq(bound.id))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(audit_row.actor_membership_id, Some(74002));
                let changes: serde_json::Value =
                    serde_json::from_str(audit_row.object_changes.as_deref().unwrap()).unwrap();
                assert_eq!(
                    changes["approval_id"][1].as_i64().unwrap(),
                    bound.sharing_approval_id.unwrap()
                );
                guardian_page
                    .goto(&format!("{}/profile/care-sharing", journey.origin), None)
                    .await
                    .unwrap();
                guardian_page
                    .locator("button[name=review]")
                    .press("Enter", None)
                    .await
                    .unwrap();
                let confirmation =
                    guardian_page.get_by_role(AriaRole::Button, named("Confirm withdrawal"));
                expect(confirmation.clone()).to_be_visible().await.unwrap();
                let declaration = guardian.new_page().await.unwrap();
                declaration
                    .goto(
                        &format!("{}/profile/guardian-declarations", journey.origin),
                        None,
                    )
                    .await
                    .unwrap();
                declaration
                    .get_by_role(AriaRole::Button, named("Withdraw my declaration"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(declaration.locator("main"))
                    .to_contain_text("Withdrawn")
                    .await
                    .unwrap();
                confirmation.press("Enter", None).await.unwrap();
                expect(guardian_page.locator("body"))
                    .to_contain_text("Record not found")
                    .await
                    .unwrap();
                guardian_page
                    .goto(&format!("{}/profile/care-sharing", journey.origin), None)
                    .await
                    .unwrap();
                expect(guardian_page.locator("main"))
                    .not()
                    .to_contain_text("Synthetic foreign household")
                    .await
                    .unwrap();
                let ended = schedules::Entity::find_by_id(bound.id)
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert!(ended.execution_ended_at.is_some());
                guardian.close().await.unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn guardian_discovers_and_withdraws_care_sharing_from_profile() {
    for width in [1440, 320] {
        harness::journey(Viewport { width, height: 900 }, |journey| {
            Box::pin(async move {
                crate::fixtures::browser::seed_dependent_sharing(&journey.admin).await;
                harness::sign_in(journey).await;
                let (_, plan) = create_dependent_plan(journey).await;
                accept_dependent_sharing(journey).await;
                let dependent = people::Entity::find_by_id(73003)
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                let page = &journey.page;
                page.get_by_role(AriaRole::Link, named("Return to your account"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Care sharing"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                let destination = "Synthetic foreign household";
                let action = format!("Withdraw sharing for {} with {destination}", dependent.name);
                let withdraw = page.get_by_role(AriaRole::Button, named(&action));
                expect(withdraw.clone()).to_be_visible().await.unwrap();
                expect(page.locator("main time"))
                    .to_contain_text("UTC")
                    .await
                    .unwrap();
                capture_sharing(page, "guardian-shares", width).await;
                assert_no_violations(&[audit(page, "guardian-shares").await]);
                expect(page.locator("main"))
                    .not()
                    .to_contain_text(GUARDIAN_NOTE)
                    .await
                    .unwrap();
                let binding = bind_stock(&journey.origin, &plan.id, 80002, 1).await;
                assert_eq!(binding.status(), reqwest::StatusCode::OK);
                withdraw.press("Enter", None).await.unwrap();
                page.get_by_role(AriaRole::Button, named("Confirm withdrawal"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Care sharing withdrawn")
                    .await
                    .unwrap();
                expect(withdraw).to_have_count(0).await.unwrap();
                let stale = bind_stock(&journey.origin, &plan.id, 80002, 1).await;
                assert!(matches!(stale.status().as_u16(), 403 | 404 | 409));
                let guardian_membership = household_memberships::Entity::find()
                    .filter(household_memberships::Column::HouseholdId.eq(72002))
                    .filter(household_memberships::Column::PersonId.eq(73001))
                    .one(&journey.admin)
                    .await
                    .unwrap();
                assert!(guardian_membership.is_none());
            })
        })
        .await;
    }
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dependent_sharing_consent_approval_and_manager_stock_binding() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                crate::fixtures::browser::seed_dependent_sharing(&journey.admin).await;
                harness::sign_in(journey).await;
                let page = &journey.page;
                let mut reports = Vec::new();
                // The current guardian creates the dependent's person-owned plan
                // in the origin household, including private clinical notes.
                let (origin_schedule, plan) = create_dependent_plan(journey).await;
                // Dependent-sharing acceptance shows the consent wording and the
                // dependent chooser before the approval page confirms sharing.
                page.goto(
                    &format!(
                        "{}/invitations/accept?token={}",
                        journey.origin,
                        crate::fixtures::browser::DEPENDENT_SHARING_TOKEN
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("I am a current declared guardian and approve sharing this dependent’s current and future care plans, pause status and latest dose safety status with this household. Private notes and detailed history stay private. Withdrawal or departure ends this approval.")
                    .await
                    .unwrap();
                page.get_by_label("Dependent whose care will be shared", true)
                    .select_option("73003", None)
                    .await
                    .unwrap();
                reports.push(audit(page, "dependent-consent").await);
                let directory = std::path::Path::new(DIRECTORY);
                std::fs::create_dir_all(directory).unwrap();
                for (name, width, height) in [("desktop", 1440, 1000), ("narrow", 320, 844), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    assert!(
                        !page
                            .evaluate::<bool>(
                                "() => document.documentElement.scrollWidth > innerWidth",
                                None::<()>
                            )
                            .await
                            .unwrap(),
                        "overflow on consent {name}"
                    );
                    page.screenshot_to_file(
                        &directory.join(format!("dependent-consent-{name}.png")),
                        ScreenshotOptions::builder()
                            .full_page(name == "desktop")
                            .build(),
                    )
                    .await
                    .unwrap();
                }
                // The consent checkbox is keyboard-operable: focus plus Space
                // toggles it without any pointer interaction.
                let consent = page.locator("input[name=sharing_consent]");
                consent.focus().await.unwrap();
                page.keyboard().press(" ", None).await.unwrap();
                expect(consent).to_be_checked().await.unwrap();
                page.get_by_role(AriaRole::Button, named("Accept invitation"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Care sharing approved")))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Status, None))
                    .to_contain_text("current and future plans are shared")
                    .await
                    .unwrap();
                reports.push(audit(page, "dependent-approved").await);
                for (name, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    page.screenshot_to_file(
                        &directory.join(format!("dependent-approved-{name}.png")),
                        ScreenshotOptions::builder()
                            .full_page(name == "desktop")
                            .build(),
                    )
                    .await
                    .unwrap();
                }
                let approval = person_household_approvals::Entity::find()
                    .filter(person_household_approvals::Column::PersonId.eq(73003))
                    .filter(person_household_approvals::Column::HouseholdId.eq(72002))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .expect("dependent sharing approval");
                assert!(approval.ended_at.is_none());
                assert!(approval.guardian_declaration_id.is_some());
                assert_eq!(approval.approved_by_account_id, 71001);
                let shared_member = household_memberships::Entity::find()
                    .filter(household_memberships::Column::PersonId.eq(73003))
                    .filter(household_memberships::Column::HouseholdId.eq(72002))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .expect("shared household membership");
                assert_eq!(shared_member.status.as_str(), "active");
                // Denial surface: an unknown token renders the invalid-link page.
                page.goto(
                    &format!("{}/invitations/accept?token=bogus-share", journey.origin),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Invitation link unavailable")
                    .await
                    .unwrap();
                reports.push(audit(page, "invitation-invalid").await);
                // The current guardian edits the plan cross-household without a
                // second consent: the same approval covers current and future
                // clinical revisions.
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/people/73003/treatments/schedules/{}/edit",
                        journey.origin, origin_schedule.id
                    ),
                    None,
                )
                .await
                .unwrap();
                page.get_by_label("Dose amount", true)
                    .fill("3", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Edit schedule"))
                    .click(None)
                    .await
                    .unwrap();
                let revised = person_schedules::Entity::find_by_id(&plan.id)
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(revised.clinical_revision, 2);
                let client = api_client();
                let shared = client
                    .get(format!(
                        "{}/api/v1/households/72002/shared_schedules",
                        journey.origin
                    ))
                    .bearer_auth(crate::fixtures::browser::FOREIGN_BIND_TOKEN)
                    .send()
                    .await
                    .unwrap();
                assert_eq!(shared.status(), reqwest::StatusCode::OK);
                let shared: serde_json::Value = shared.json().await.unwrap();
                let plans = shared["data"].as_array().unwrap();
                assert_eq!(plans.len(), 1, "one approval covers the shared plan");
                assert_eq!(plans[0]["id"].as_str().unwrap(), plan.id);
                assert_eq!(plans[0]["clinical_revision"].as_i64().unwrap(), 2);
                for private in ["notes", "pause_reason", "pause_note", "dose_history"] {
                    assert!(
                        plans[0].get(private).is_none(),
                        "shared plan must not expose {private}"
                    );
                }
                // A non-member account cannot even list the shared plans.
                let denied = client
                    .get(format!(
                        "{}/api/v1/households/72002/shared_schedules",
                        journey.origin
                    ))
                    .bearer_auth(crate::fixtures::browser::GUARDIAN_SESSION_TOKEN)
                    .send()
                    .await
                    .unwrap();
                assert!(matches!(denied.status().as_u16(), 401 | 403));
                // Exact-identity stock binding by the household manager: stale
                // revision and foreign-household stock are denied first.
                for (medication, revision) in [(80002_i64, 99_i64), (80001, 2)] {
                    let rejected =
                        bind_stock(&journey.origin, &plan.id, medication, revision).await;
                    assert!(
                        !rejected.status().is_success(),
                        "medication {medication} revision {revision} must not bind"
                    );
                }
                let bound = bind_stock(&journey.origin, &plan.id, 80002, 2).await;
                assert_eq!(bound.status(), reqwest::StatusCode::OK);
                let bound: serde_json::Value = bound.json().await.unwrap();
                assert!(bound["data"]["id"].as_i64().is_some());
                let approvals = person_household_approvals::Entity::find()
                    .filter(person_household_approvals::Column::PersonId.eq(73003))
                    .filter(person_household_approvals::Column::HouseholdId.eq(72002))
                    .all(&journey.admin)
                    .await
                    .unwrap();
                assert_eq!(
                    approvals.len(),
                    1,
                    "one approval covers current and future plans"
                );
                seed_private_take(journey, origin_schedule.id).await;
                assert_no_violations(&reports);
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn foreign_bound_schedule_hides_private_data_and_keeps_stock_local() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                crate::fixtures::browser::seed_dependent_sharing(&journey.admin).await;
                harness::sign_in(journey).await;
                let page = &journey.page;
                let mut reports = Vec::new();
                for (person_id, key) in [(73001, 2), (73003, 7), (73005, 5)] {
                    people::ActiveModel { id: Set(person_id), avatar_key: Set(key), ..Default::default() }
                        .update(&journey.admin).await.unwrap();
                }
                let (origin_schedule, plan) = create_dependent_plan(journey).await;
                accept_dependent_sharing(journey).await;
                // Bind the plan to the foreign household's own stock at the
                // current clinical revision so it renders as a local schedule.
                let bound = bind_stock(&journey.origin, &plan.id, 80002, 1).await;
                assert_eq!(bound.status(), reqwest::StatusCode::OK);
                let bound: serde_json::Value = bound.json().await.unwrap();
                let bound_id = bound["data"]["id"].as_i64().unwrap();
                seed_private_take(journey, origin_schedule.id).await;
                page.goto(
                    &format!("{}/households/persistence-fixture/dashboard?dashboard_person_id=73003", journey.origin),
                    None,
                ).await.unwrap();
                let selected_avatar = page.locator("[data-dashboard-selector] > summary svg use");
                let origin_avatar = selected_avatar.get_attribute("href").await.unwrap().unwrap();
                assert_eq!(origin_avatar, "/static/person-avatars.svg#rocket");
                // The household manager sees the bound schedule against local
                // stock without clinical affordances or foreign private data.
                foreign_sign_in(journey).await;
                page.goto(
                    &format!(
                        "{}/households/foreign-fixture/people/73003/treatments",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Synthetic foreign medicine")
                    .await
                    .unwrap();
                for denied in [
                    "Edit schedule",
                    "Add schedule",
                    "Assign medication",
                    GUARDIAN_NOTE,
                ] {
                    expect(page.locator("main"))
                        .not()
                        .to_contain_text(denied)
                        .await
                        .unwrap();
                }
                reports.push(audit(page, "foreign-bound-schedule").await);
                let directory = std::path::Path::new(DIRECTORY);
                std::fs::create_dir_all(directory).unwrap();
                for (name, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    assert!(
                        !page
                            .evaluate::<bool>(
                                "() => document.documentElement.scrollWidth > innerWidth",
                                None::<()>
                            )
                            .await
                            .unwrap(),
                        "overflow on foreign treatments {name}"
                    );
                    page.screenshot_to_file(
                        &directory.join(format!("foreign-bound-schedule-{name}.png")),
                        ScreenshotOptions::builder()
                            .full_page(name == "desktop")
                            .build(),
                    )
                    .await
                    .unwrap();
                }
                // Direct edit access is denied; detailed origin dose history and
                // private notes never project to the foreign household.
                page.goto(
                    &format!(
                        "{}/households/foreign-fixture/people/73003/treatments/schedules/{bound_id}/edit",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("body"))
                    .to_contain_text("You are not authorized to perform this action")
                    .await
                    .unwrap();
                page.goto(
                    &format!(
                        "{}/households/foreign-fixture/people/73003/treatments/schedules/{bound_id}/doses",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("body"))
                    .not()
                    .to_contain_text(PRIVATE_TAKE)
                    .await
                    .unwrap();
                expect(page.locator("body"))
                    .not()
                    .to_contain_text(GUARDIAN_NOTE)
                    .await
                    .unwrap();
                // Local stock selection stays visibly separate from clinical
                // permission: the record-dose dialog offers the household's own
                // stock even though the manager cannot edit the plan.
                page.goto(
                    &format!(
                        "{}/households/foreign-fixture/dashboard?dashboard_person_id=73003",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(selected_avatar).to_have_attribute("href", &origin_avatar).await.unwrap();
                let record = page
                    .locator(format!(
                        "#dashboard button[data-dashboard-action][data-dose-form-url*='record_source_type=schedule'][data-dose-form-url*='record_source_id={bound_id}&'][data-dose-form-url*='record_occurrence_key=']:visible"
                    ))
                    .first();
                expect(record.clone()).to_be_visible().await.unwrap();
                record.click(None).await.unwrap();
                expect(page.locator("#record-dose-dialog[open]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                let preview_checks = page.evaluate::<Vec<String>>(r#"async () => {
                    const form = document.querySelector('#record-dose-dialog form[data-dose-form]');
                    const actual = form.querySelector('[name=actual_dose_amount]');
                    const time = form.querySelector('[name=taken_at]');
                    const originalFetch = window.fetch;
                    let unit = form.querySelector('[name=dose_unit]').value;
                    window.fetch = async () => new Response(JSON.stringify({available:true, amount:'3', unit, label:`3 ${unit}`}), {status:200, headers:{'Content-Type':'application/json'}});
                    const preview = () => new Promise((resolve, reject) => {
                        const status = form.querySelector('[data-dose-availability]');
                        const timeout = setTimeout(() => { observer.disconnect(); reject(new Error('preview timed out')); }, 5000);
                        const observer = new MutationObserver(() => {
                            if (status.hidden || status.textContent !== status.dataset.checkingLabel) {
                                clearTimeout(timeout); observer.disconnect(); resolve();
                            }
                        });
                        observer.observe(status, {childList:true, characterData:true, subtree:true});
                        time.dispatchEvent(new Event('change', {bubbles:true}));
                        actual.dispatchEvent(new Event('input', {bubbles:true}));
                        if (!form.querySelector('[type=submit]').disabled || status.textContent !== status.dataset.checkingLabel) {
                            reject(new Error('Editing the amount bypassed the pending dose check'));
                        }
                    });
                    actual.value = '1.5';
                    await preview();
                    const kept = actual.value;
                    const ready = form.querySelector('[data-dose-availability]').textContent;
                    unit = 'ml';
                    await preview();
                    await preview();
                    const result = [kept, actual.value, form.querySelector('[data-actual-dose-unit]').textContent, String(actual.validity.valueMissing), ready];
                    window.fetch = originalFetch;
                    return result;
                }"#, None::<()>).await.unwrap();
                assert_eq!(preview_checks, ["1.5", "", "ml", "true", "Ready to record. Check the amount given."]);
                let dose_form = page.locator("#record-dose-dialog form[data-dose-form]");
                let ready = dose_form.get_by_text("Ready to record. Check the amount given.", true);
                let changed = dose_form.get_by_text("The unit changed. Enter the amount again.", true);
                let submit = dose_form.locator("button[type=submit]");
                expect(changed.clone()).to_be_visible().await.unwrap();
                expect(ready.clone()).to_be_hidden().await.unwrap();
                expect(submit.clone()).to_be_disabled().await.unwrap();
                expect(page.locator(format!("label[for=stock-source-schedule-{bound_id}]")))
                    .to_contain_text("Stock source")
                    .await
                    .unwrap();
                expect(page.locator(format!(
                    "#stock-source-schedule-{bound_id} option[value=\"80002\"]"
                )))
                .to_contain_text("Synthetic foreign cabinet")
                .await
                .unwrap();
                reports.push(audit(page, "foreign-stock-source-dialog").await);
                for (name, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    assert!(
                        !page
                            .evaluate::<bool>(
                                "() => document.documentElement.scrollWidth > innerWidth",
                                None::<()>
                            )
                            .await
                            .unwrap(),
                        "overflow on stock dialog {name}"
                    );
                    page.screenshot_to_file(
                        &directory.join(format!("foreign-stock-source-{name}.png")),
                        ScreenshotOptions::builder()
                            .full_page(name == "desktop")
                            .build(),
                    )
                    .await
                    .unwrap();
                }
                let amount = dose_form.locator("[name=actual_dose_amount]");
                for invalid in ["0", "0.015"] {
                    amount.fill(invalid, None).await.unwrap();
                    let reason = amount.evaluate::<String>("input => input.validationMessage", None::<()>).await.unwrap();
                    assert!(!reason.is_empty());
                    expect(dose_form.get_by_text(&reason, true)).to_be_visible().await.unwrap();
                    expect(changed.clone()).to_be_hidden().await.unwrap();
                    expect(submit.clone()).to_be_disabled().await.unwrap();
                    if invalid == "0.015" {
                        harness::capture(page, "dose-step-error-mobile").await;
                    }
                }
                amount.fill("3", None).await.unwrap();
                expect(changed).to_be_hidden().await.unwrap();
                expect(ready.clone()).to_be_visible().await.unwrap();
                expect(submit.clone()).to_be_enabled().await.unwrap();
                amount.fill("", None).await.unwrap();
                expect(ready).to_be_hidden().await.unwrap();
                expect(submit).to_be_disabled().await.unwrap();
                // Keyboard dialog handling: Escape dismisses the modal; the
                // close handler strips the record_* params and returns focus.
                page.keyboard().press("Escape", None).await.unwrap();
                expect(page.locator("#record-dose-dialog"))
                    .to_be_hidden()
                    .await
                    .unwrap();
                // Denial surface: a signed-in account with no current guardian
                // declarations sees the no-dependents alert.
                page.goto(
                    &format!(
                        "{}/invitations/accept?token={}",
                        journey.origin,
                        crate::fixtures::browser::FOREIGN_SHARING_TOKEN
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("p[role=alert]"))
                    .to_contain_text("No dependent has current eligible guardian authority")
                    .await
                    .unwrap();
                reports.push(audit(page, "sharing-no-dependents").await);
                assert_no_violations(&reports);
            })
        },
    )
    .await;
}
