use crate::harness::{self, named};
use med_tracker::models::_entities::{dosages, medications, person_medications, schedules};
use playwright_rs::{
    expect,
    protocol::{AriaRole, Page, Viewport},
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder, prelude::Decimal};
use serde_json::{Value, json};

const HOUSEHOLD_ID: i64 = 72001;
const INVENTORY: &str = "/households/persistence-fixture/medications";

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn medication_wizard_without_dose_supports_scalar_details_edit() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(&format!("{}{INVENTORY}/new", journey.origin), None)
                    .await
                    .unwrap();
                let name = "Synthetic medicine with no starting dose";
                page.locator("#name").fill(name, None).await.unwrap();
                let next = page.locator("[data-continue]");
                next.click(None).await.unwrap();
                expect(page.locator("#dose_amount"))
                    .to_have_value("")
                    .await
                    .unwrap();
                page.locator("[data-review-plan]")
                    .click(None)
                    .await
                    .unwrap();
                next.click(None).await.unwrap();
                page.locator("#current_supply")
                    .fill("10", None)
                    .await
                    .unwrap();
                next.click(None).await.unwrap();
                page.locator("[data-save]").click(None).await.unwrap();
                expect(page.get_by_role(AriaRole::Heading, named(&format!("{name} created!"))))
                    .to_be_visible()
                    .await
                    .unwrap();
                let initial = medications::Entity::find()
                    .filter(medications::Column::HouseholdId.eq(HOUSEHOLD_ID))
                    .filter(medications::Column::Name.eq(name))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(initial.dose_amount, None);
                assert_eq!(initial.current_supply, Some(Decimal::new(10, 0)));
                page.get_by_role(AriaRole::Link, named("Done"))
                    .click(None)
                    .await
                    .unwrap();
                open_edit(page).await;
                assert_edit_scope(page, Some("10"), &initial.location_id.to_string()).await;
                let form = page.locator("[data-medication-inline] #medication-form");
                form.get_by_label("Dose", true)
                    .fill("1.25", None)
                    .await
                    .unwrap();
                form.get_by_label("Unit", true)
                    .select_option("capsule", None)
                    .await
                    .unwrap();
                form.get_by_label("Reorder Threshold", true)
                    .fill("3.5", None)
                    .await
                    .unwrap();
                harness::capture(page, "medication-form-scalar-edit-desktop").await;
                save_details(page).await;

                let saved = medications::Entity::find_by_id(initial.id)
                    .filter(medications::Column::HouseholdId.eq(HOUSEHOLD_ID))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert_details(&saved);
                assert_eq!(saved.dose_amount, Some(1.25));
                assert_eq!(saved.dose_unit.as_deref(), Some("capsule"));
                assert_eq!(saved.reorder_threshold, Decimal::new(35, 1));
                assert_eq!(saved.current_supply, initial.current_supply);
                assert_eq!(saved.location_id, initial.location_id);
                assert!(
                    dosages::Entity::find()
                        .filter(dosages::Column::HouseholdId.eq(HOUSEHOLD_ID))
                        .filter(dosages::Column::MedicationId.eq(saved.id))
                        .all(&journey.admin)
                        .await
                        .unwrap()
                        .is_empty()
                );
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn medication_wizard_saves_options_and_details_edit_preserves_them() {
    use med_tracker::models::_entities::locations;
    use sea_orm::Set;

    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                let now = chrono::Utc::now().naive_utc();
                let location = locations::Entity::insert(locations::ActiveModel {
                    household_id: Set(HOUSEHOLD_ID),
                    name: Set("Synthetic second cabinet".into()),
                    portable_id: Set(uuid::Uuid::new_v4().to_string()),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                })
                .exec(&journey.admin)
                .await
                .unwrap()
                .last_insert_id;
                let location_value = location.to_string();
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(&format!("{}{INVENTORY}/new", journey.origin), None)
                    .await
                    .unwrap();
                let name = "Synthetic wizard medicine";
                let next = page.locator("[data-continue]");
                for (input, value) in [
                    ("name", name),
                    ("friendly_name", "Synthetic short name"),
                    ("description", "Synthetic initial notes"),
                ] {
                    page.locator(format!("#{input}"))
                        .fill(value, None)
                        .await
                        .unwrap();
                }
                expect(page.locator("#location_id"))
                    .to_have_value("79001")
                    .await
                    .unwrap();
                page.locator("#location_id")
                    .select_option(location_value.as_str(), None)
                    .await
                    .unwrap();
                next.click(None).await.unwrap();

                expect(page.locator("#person_id"))
                    .to_have_value("")
                    .await
                    .unwrap();
                let reminders = page.locator("#wizard-reminders");
                expect(reminders.clone()).to_be_hidden().await.unwrap();
                expect(reminders).to_be_disabled().await.unwrap();
                page.locator("#dose_amount")
                    .fill("1.25", None)
                    .await
                    .unwrap();
                page.locator("#dose_unit")
                    .select_option("capsule", None)
                    .await
                    .unwrap();
                page.locator("#schedule_type")
                    .select_option("weekly", None)
                    .await
                    .unwrap();
                expect(page.locator("[data-schedule-panel='multiple_daily']"))
                    .to_be_hidden()
                    .await
                    .unwrap();
                expect(page.locator("[data-schedule-panel='weekly']"))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.locator("#weekly-day")
                    .select_option("thursday", None)
                    .await
                    .unwrap();
                page.locator("#weekly-time")
                    .fill("09:45", None)
                    .await
                    .unwrap();
                next.click(None).await.unwrap();
                expect(page.locator("[data-review-plan]"))
                    .to_be_focused()
                    .await
                    .unwrap();
                page.locator("[data-review-plan]")
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("[data-plan-summary]"))
                    .to_contain_text("09:45")
                    .await
                    .unwrap();
                next.click(None).await.unwrap();

                page.locator("#current_supply")
                    .fill("12.5", None)
                    .await
                    .unwrap();
                page.locator("#reorder_threshold")
                    .fill("3", None)
                    .await
                    .unwrap();
                let add = page.locator("[data-add-option]");
                add.click(None).await.unwrap();
                let extra = page.locator("[data-extra-option='0']");
                for (field, value) in [
                    ("amount", "2.5"),
                    ("unit", "capsule"),
                    ("frequency", "Synthetic alternate directions"),
                    ("current_supply", "5.5"),
                    ("reorder_threshold", "2"),
                ] {
                    extra
                        .locator(format!("[data-option-field='{field}']"))
                        .fill(value, None)
                        .await
                        .unwrap();
                }
                add.click(None).await.unwrap();
                let removed = page.locator("[data-extra-option='1']");
                removed
                    .locator("[data-option-field='amount']")
                    .fill("9", None)
                    .await
                    .unwrap();
                removed
                    .get_by_role(AriaRole::Button, Default::default())
                    .click(None)
                    .await
                    .unwrap();
                expect(removed).to_have_count(0).await.unwrap();
                harness::capture(page, "medication-form-wizard-supply-mobile").await;
                next.click(None).await.unwrap();
                page.locator("#warnings")
                    .fill("Synthetic initial warning", None)
                    .await
                    .unwrap();
                page.locator("[data-save]").click(None).await.unwrap();
                expect(page.get_by_role(AriaRole::Heading, named(&format!("{name} created!"))))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(
                    page.locator("main")
                        .get_by_text("2.5 capsule · Synthetic alternate directions", true),
                )
                .to_be_visible()
                .await
                .unwrap();

                let saved = medications::Entity::find()
                    .filter(medications::Column::HouseholdId.eq(HOUSEHOLD_ID))
                    .filter(medications::Column::Name.eq(name))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(saved.friendly_name.as_deref(), Some("Synthetic short name"));
                assert_eq!(
                    saved.description.as_deref(),
                    Some("Synthetic initial notes")
                );
                assert_eq!(saved.warnings.as_deref(), Some("Synthetic initial warning"));
                assert_eq!(saved.location_id, location);
                assert_eq!(saved.dose_amount, None);
                assert_eq!(saved.current_supply, Some(Decimal::new(18, 0)));
                assert_eq!(saved.reorder_threshold, Decimal::new(5, 0));
                let config = &saved.default_schedule_config;
                assert_eq!(config["schedule_type"], "weekly");
                assert_eq!(config["times"], json!(["09:45"]));
                assert_eq!(config["weekdays"], json!(["thursday"]));
                assert!(config.get("reminders_enabled").is_none());

                let options = || {
                    dosages::Entity::find()
                        .filter(dosages::Column::HouseholdId.eq(HOUSEHOLD_ID))
                        .filter(dosages::Column::MedicationId.eq(saved.id))
                        .order_by_asc(dosages::Column::Id)
                };
                let before = options().all(&journey.admin).await.unwrap();
                let [primary, alternate] = before.as_slice() else {
                    panic!("Expected the primary and one alternate option, got {before:?}");
                };
                assert_eq!(primary.amount, Decimal::new(125, 2));
                assert_eq!(primary.unit, "capsule");
                assert_eq!(primary.frequency, "Once weekly");
                assert_eq!(primary.current_supply, Some(Decimal::new(125, 1)));
                assert_eq!(primary.reorder_threshold, Some(Decimal::new(3, 0)));
                assert_eq!(alternate.amount, Decimal::new(25, 1));
                assert_eq!(alternate.unit, "capsule");
                assert_eq!(alternate.frequency, "Synthetic alternate directions");
                assert_eq!(alternate.current_supply, Some(Decimal::new(55, 1)));
                assert_eq!(alternate.reorder_threshold, Some(Decimal::new(2, 0)));
                assert!(
                    schedules::Entity::find()
                        .filter(schedules::Column::HouseholdId.eq(HOUSEHOLD_ID))
                        .filter(schedules::Column::MedicationId.eq(saved.id))
                        .all(&journey.admin)
                        .await
                        .unwrap()
                        .is_empty()
                );
                assert!(
                    person_medications::Entity::find()
                        .filter(person_medications::Column::HouseholdId.eq(HOUSEHOLD_ID))
                        .filter(person_medications::Column::MedicationId.eq(saved.id))
                        .all(&journey.admin)
                        .await
                        .unwrap()
                        .is_empty()
                );

                page.get_by_role(AriaRole::Link, named("Done"))
                    .click(None)
                    .await
                    .unwrap();
                open_edit(page).await;
                assert_edit_scope(page, None, &location_value).await;
                harness::capture(page, "medication-form-options-edit-mobile").await;
                save_details(page).await;
                let edited = medications::Entity::find_by_id(saved.id)
                    .filter(medications::Column::HouseholdId.eq(HOUSEHOLD_ID))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert_details(&edited);
                assert_eq!(edited.location_id, saved.location_id);
                assert_eq!(edited.dose_amount, saved.dose_amount);
                assert_eq!(edited.dose_unit, saved.dose_unit);
                assert_eq!(edited.current_supply, saved.current_supply);
                assert_eq!(edited.reorder_threshold, saved.reorder_threshold);
                assert_eq!(options().all(&journey.admin).await.unwrap(), before);
            })
        },
    )
    .await;
}

async fn open_edit(page: &Page) {
    let edit = page.get_by_role(AriaRole::Link, named("Edit Medication"));
    expect(edit.clone()).to_be_visible().await.unwrap();
    page.wait_for_load_state(None).await.unwrap();
    edit.click(None).await.unwrap();
    expect(page.locator("[data-medication-inline] #medication-form"))
        .to_be_visible()
        .await
        .unwrap();
}

async fn assert_edit_scope(page: &Page, scalar_supply: Option<&str>, location: &str) {
    let form = page.locator("[data-medication-inline] #medication-form");
    for field in [
        "location_id",
        "current_supply",
        "etag",
        "authenticity_token",
    ] {
        expect(form.locator(format!("[name='{field}']")))
            .to_be_hidden()
            .await
            .unwrap();
    }
    let submitted: Value = page.evaluate(r#"() => {
        const data = new FormData(document.querySelector('[data-medication-inline] #medication-form'));
        return {
            location: data.get('location_id'),
            supply: data.get('current_supply'),
            names: [...data.keys()].sort(),
            has_etag: Boolean(data.get('etag')),
            has_token: Boolean(data.get('authenticity_token'))
        };
    }"#, None::<()>).await.unwrap();
    let mut names = vec![
        "authenticity_token",
        "description",
        "etag",
        "friendly_name",
        "location_id",
        "name",
        "warnings",
    ];
    if scalar_supply.is_some() {
        names.extend([
            "current_supply",
            "dose_amount",
            "dose_unit",
            "reorder_threshold",
        ]);
    }
    names.sort_unstable();
    assert_eq!(
        submitted,
        json!({
            "location": location, "supply": scalar_supply, "names": names,
            "has_etag": true, "has_token": true
        })
    );
}

async fn save_details(page: &Page) {
    let form = page.locator("[data-medication-inline] #medication-form");
    for (label, value) in [
        ("Name", "Renamed synthetic medicine"),
        ("Display name", "Updated synthetic display"),
        ("Description", "Revised synthetic description"),
        ("Warnings", "Revised synthetic warning"),
    ] {
        form.get_by_label(label, true)
            .fill(value, None)
            .await
            .unwrap();
    }
    form.get_by_role(AriaRole::Button, named("Save Medication"))
        .click(None)
        .await
        .unwrap();
    expect(page.get_by_role(AriaRole::Heading, named("Updated synthetic display")))
        .to_be_visible()
        .await
        .unwrap();
}

fn assert_details(record: &medications::Model) {
    assert_eq!(record.name.as_deref(), Some("Renamed synthetic medicine"));
    assert_eq!(
        record.friendly_name.as_deref(),
        Some("Updated synthetic display")
    );
    assert_eq!(
        record.description.as_deref(),
        Some("Revised synthetic description")
    );
    assert_eq!(
        record.warnings.as_deref(),
        Some("Revised synthetic warning")
    );
}
