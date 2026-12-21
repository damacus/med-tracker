use super::*;

async fn export(app: &Application, token: &str, version: u8) -> Value {
    let response = app
        .client
        .post(import_url(
            app,
            &format!("portable_export?version={version}"),
        ))
        .bearer_auth(token)
        .header(PASSPHRASE_HEADER, PASSPHRASE)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 202);
    let response =
        super::super::super::portable_export::complete_export(app, token, response).await;
    let bundle = Application::assert_status(response, 200).await;
    portable_crypto::decrypt(&bundle["data"], PASSPHRASE).unwrap()
}

async fn record_alternate(app: &Application, token: &str) -> rows::medications::Model {
    let mut original = app.fixture.medication.clone().into_active_model();
    original.name = Set(Some("Original source".into()));
    original.dmd_system = Set(Some("https://dmd.nhs.uk".into()));
    original.dmd_concept_class = Set(Some("VMP".into()));
    original.dmd_code = Set(Some("123456".into()));
    let original = original.update(&app.fixture.admin).await.unwrap();
    let mut stock = app
        .fixture
        .medication("Alternate stock", Decimal::TEN)
        .await
        .into_active_model();
    stock.dmd_system = Set(original.dmd_system.clone());
    stock.dmd_concept_class = Set(original.dmd_concept_class.clone());
    stock.dmd_code = Set(original.dmd_code.clone());
    let stock = stock.update(&app.fixture.admin).await.unwrap();
    let mut body = shared_take_body(&app.fixture);
    body["medication_take"]["taken_from_medication_id"] = json!(stock.id);
    body["medication_take"]
        .as_object_mut()
        .unwrap()
        .remove("client_uuid");
    let response = app
        .client
        .post(import_url(app, "medication_takes"))
        .bearer_auth(token)
        .json(&body)
        .send()
        .await
        .unwrap();
    Application::assert_status(response, 201).await;
    stock
}

fn target_records(records: &Value, other: &Application) -> Value {
    let take = &records["medication_takes"][0];
    let mut assignment = records["person_medications"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == take["source_portable_id"])
        .unwrap()
        .clone();
    assignment["person_portable_id"] = json!(other.fixture.adult.portable_id);
    let mut locations = records["locations"].clone();
    for location in locations.as_array_mut().unwrap() {
        location["name"] = json!(format!("Restored {}", location["portable_id"]));
    }
    json!({"locations":locations, "medications":records["medications"], "person_medications":[assignment], "medication_takes":[take]})
}

async fn restore_after_edit(same_name: bool) {
    let app = Application::new().await;
    let token = app.token().await;
    let stock = record_alternate(&app, &token).await;
    let mut changed = stock.clone().into_active_model();
    if same_name {
        changed.name = Set(Some("Original source".into()));
    } else {
        changed.dose_amount = Set(Some(3.0));
    }
    changed.update(&app.fixture.admin).await.unwrap();
    let mut payload = export(&app, &token, 6).await;
    let other = Application::new().await;
    let owner = other.token().await;
    payload["records"] = target_records(&payload["records"], &other);
    let take = &payload["records"]["medication_takes"][0];
    assert_eq!(take["taken_from_medication_portable_id"], stock.portable_id);
    assert_eq!(take["recorded_medication_name"], "Alternate stock");
    assert_eq!(take["dose_amount"], "2.0");
    let preview =
        Application::assert_status(import(&other, &owner, &payload, true).await, 200).await;
    assert_eq!(preview["data"]["errors"], json!([]));
    assert_eq!(preview["data"]["conflicts"], json!([]));
    for _ in 0..2 {
        Application::assert_status(import(&other, &owner, &payload, false).await, 201).await;
    }
    let restored = export(&other, &owner, 6).await;
    let restored_takes = restored["records"]["medication_takes"].as_array().unwrap();
    assert_eq!(restored_takes.len(), 1);
    for field in [
        "portable_id",
        "dose_amount",
        "recorded_medication_name",
        "taken_from_medication_portable_id",
        "taken_from_location_portable_id",
    ] {
        assert_eq!(restored_takes[0][field], take[field], "{field}");
    }
    if same_name {
        let mut conflict = payload.clone();
        let meds = conflict["records"]["medications"].as_array_mut().unwrap();
        meds[0]["location_portable_id"] = meds[1]["location_portable_id"].clone();
        let before = other.fixture.effect().await;
        let mut one_conflict = payload.clone();
        one_conflict["records"] = json!({"medications":[meds[0]]});
        Application::assert_status(import(&other, &owner, &one_conflict, false).await, 422).await;
        assert_eq!(other.fixture.effect().await, before);
        Application::assert_status(import(&other, &owner, &conflict, false).await, 422).await;
        assert_eq!(other.fixture.effect().await, before);
    }
    other.close().await;
    app.close().await;
}

#[tokio::test]
async fn recorded_dose_restores_after_alternate_default_changes() {
    restore_after_edit(false).await;
}

#[tokio::test]
async fn recorded_dose_restores_identical_names_at_distinct_locations() {
    restore_after_edit(true).await;
}

#[tokio::test]
async fn recorded_dose_does_not_reconstruct_changed_products() {
    let app = Application::new().await;
    let token = app.token().await;
    let stock = record_alternate(&app, &token).await;
    for id in [app.fixture.medication.id, stock.id] {
        rows::medications::ActiveModel {
            id: Set(id),
            dmd_code: Set(Some("654321".into())),
            ..Default::default()
        }
        .update(&app.fixture.admin)
        .await
        .unwrap();
    }
    let mut payload = export(&app, &token, 6).await;
    let take = payload["records"]["medication_takes"][0].clone();
    assert!(take.get("taken_from_medication_portable_id").is_none());
    assert!(take.get("recorded_alternate_stock").is_none());
    assert!(
        payload["records"]["medications"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["portable_id"] != stock.portable_id)
    );
    let other = Application::new().await;
    let owner = other.token().await;
    let mut fresh = payload.clone();
    fresh["records"] = target_records(&payload["records"], &other);
    Application::assert_status(import(&other, &owner, &fresh, false).await, 201).await;
    let restored = export(&other, &owner, 6).await;
    let restored_take = &restored["records"]["medication_takes"][0];
    assert_eq!(restored_take["recorded_medication_name"], "Alternate stock");
    assert_eq!(
        restored_take["taken_from_location_portable_id"],
        take["taken_from_location_portable_id"]
    );
    assert!(
        restored_take
            .get("taken_from_medication_portable_id")
            .is_none()
    );
    assert!(restored_take.get("recorded_alternate_stock").is_none());
    other.close().await;
    assert_eq!(take["recorded_medication_name"], "Alternate stock");
    let before = app.fixture.effect().await;
    payload["records"] = json!({"medication_takes":[take]});
    Application::assert_status(import(&app, &token, &payload, false).await, 201).await;
    payload["records"]["medication_takes"][0]["taken_from_medication_portable_id"] = Value::Null;
    Application::assert_status(import(&app, &token, &payload, false).await, 422).await;
    assert_eq!(app.fixture.effect().await, before);
    app.close().await;
}

#[tokio::test]
async fn recorded_dose_rejects_reserved_alternate_before_queueing() {
    let app = Application::new().await;
    let token = app.token().await;
    let stock = record_alternate(&app, &token).await;
    let response = app
        .client
        .post(import_url(
            &app,
            &format!("medications/{}/stock_allocations", stock.id),
        ))
        .bearer_auth(&token)
        .json(&json!({"stock_allocation":{
            "submission_id":uuid::Uuid::new_v4(),
            "person_id":app.fixture.account.person_id,
            "quantity":"1","stock_unit":"tablet"
        }}))
        .send()
        .await
        .unwrap();
    Application::assert_status(response, 201).await;
    let queued = || {
        rows::household_exports::Entity::find()
            .filter(rows::household_exports::Column::HouseholdId.eq(app.fixture.household.id))
            .count(&app.fixture.admin)
    };
    let jobs = queued().await.unwrap();
    let before = app.fixture.effect().await;
    let response = app
        .client
        .post(import_url(&app, "portable_export?version=6"))
        .bearer_auth(&token)
        .header(PASSPHRASE_HEADER, PASSPHRASE)
        .send()
        .await
        .unwrap();
    let failure = Application::assert_status(response, 422).await;
    assert!(
        failure["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("cannot preserve active stock reservations"))
    );
    assert_eq!(app.fixture.effect().await, before);
    assert_eq!(queued().await.unwrap(), jobs);
    app.close().await;
}

#[tokio::test]
async fn recorded_dose_survives_alternate_stock_restore_without_relabelling() {
    let app = Application::new().await;
    let token = app.token().await;
    let stock = record_alternate(&app, &token).await;
    let mut changed = stock.clone().into_active_model();
    changed.name = Set(Some("Replacement display".into()));
    changed.update(&app.fixture.admin).await.unwrap();

    let unrelated = app.fixture.medication("Unrelated", Decimal::TEN).await;
    let mut payload = export(&app, &token, 6).await;
    let records = &mut payload["records"];
    let take = records["medication_takes"][0].clone();
    assert_eq!(take["recorded_medication_name"], "Alternate stock");
    assert_eq!(take["taken_from_medication_portable_id"], stock.portable_id);
    assert!(
        records["medications"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["portable_id"] != unrelated.portable_id)
    );
    let old = export(&app, &token, 5).await;
    assert_eq!(
        old["records"]["medication_takes"][0].get("taken_from_medication_portable_id"),
        Some(&Value::Null)
    );
    assert!(
        old["records"]["medication_takes"][0]
            .get("recorded_medication_name")
            .is_none()
    );

    rows::household_memberships::ActiveModel {
        id: Set(app.fixture.membership.id),
        role: Set("member".into()),
        ..Default::default()
    }
    .update(&app.fixture.admin)
    .await
    .unwrap();
    rows::medications::ActiveModel {
        id: Set(stock.id),
        created_by_membership_id: Set(None),
        ..Default::default()
    }
    .update(&app.fixture.admin)
    .await
    .unwrap();
    let restricted = export(&app, &token, 6).await;
    let personal = &restricted["records"]["medication_takes"][0];
    assert_eq!(personal["recorded_medication_name"], "Alternate stock");
    assert!(personal.get("taken_from_medication_portable_id").is_none());
    assert!(personal.get("recorded_alternate_stock").is_none());
    assert!(
        restricted["records"]["medications"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["portable_id"] != stock.portable_id
                && row["portable_id"] != unrelated.portable_id)
    );

    let other = Application::new().await;
    let other_token = other.token().await;
    *records = target_records(records, &other);
    for (field, value) in [
        ("recorded_medication_name", json!("Invalid\u{0}text")),
        ("recorded_medication_name", json!(" ")),
        ("historical_entry", json!(true)),
    ] {
        let mut invalid = payload.clone();
        invalid["records"]["medication_takes"][0][field] = value;
        Application::assert_status(import(&other, &other_token, &invalid, false).await, 422).await;
    }
    let mut legacy = payload.clone();
    legacy["format"] = json!("medtracker.portable.v5");
    Application::assert_status(import(&other, &other_token, &legacy, false).await, 422).await;
    let mut no_evidence = payload.clone();
    no_evidence["records"]["medication_takes"][0]
        .as_object_mut()
        .unwrap()
        .remove("recorded_alternate_stock");
    let before = other.fixture.effect().await;
    Application::assert_status(import(&other, &other_token, &no_evidence, false).await, 422).await;
    assert_eq!(other.fixture.effect().await, before);
    let mut mismatched = payload.clone();
    mismatched["records"]["medications"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|row| row["portable_id"] == stock.portable_id)
        .unwrap()["dmd_code"] = json!("654321");
    Application::assert_status(import(&other, &other_token, &mismatched, false).await, 422).await;
    Application::assert_status(import(&other, &other_token, &payload, false).await, 201).await;
    payload["records"] = json!({"medication_takes":[take]});
    Application::assert_status(import(&other, &other_token, &payload, false).await, 201).await;
    let mut malformed = take["recorded_alternate_stock"].clone();
    malformed["dmd_code"] = json!("Invalid\u{0}product");
    let before = other.fixture.effect().await;
    for invalid in [
        malformed,
        json!({"invalid\u{0}key":"value"}),
        json!([]),
        Value::Null,
    ] {
        let mut replay = payload.clone();
        replay["records"]["medication_takes"][0]["recorded_alternate_stock"] = invalid;
        let preview =
            Application::assert_status(import(&other, &other_token, &replay, true).await, 200)
                .await;
        assert!(
            preview["data"]["errors"]
                .as_array()
                .is_some_and(|errors| !errors.is_empty())
        );
        Application::assert_status(import(&other, &other_token, &replay, false).await, 422).await;
        assert_eq!(other.fixture.effect().await, before);
    }
    let mut forged = payload.clone();
    forged["records"]["medication_takes"][0]["recorded_alternate_stock"]["dmd_code"] =
        json!("654321");
    Application::assert_status(import(&other, &other_token, &forged, false).await, 422).await;
    for invalid in [Value::Null, json!("Replacement display")] {
        payload["records"]["medication_takes"][0]["recorded_medication_name"] = invalid;
        let preview =
            Application::assert_status(import(&other, &other_token, &payload, true).await, 200)
                .await;
        assert!(
            preview["data"]["errors"]
                .as_array()
                .is_some_and(|errors| !errors.is_empty())
        );
        Application::assert_status(import(&other, &other_token, &payload, false).await, 422).await;
    }
    payload["records"]["medication_takes"][0]
        .as_object_mut()
        .unwrap()
        .remove("recorded_medication_name");
    Application::assert_status(import(&other, &other_token, &payload, false).await, 201).await;
    let restored = export(&other, &other_token, 6).await;
    let rows = restored["records"]["medication_takes"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    for field in [
        "portable_id",
        "taken_at",
        "dose_amount",
        "dose_unit",
        "taken_from_medication_portable_id",
        "taken_from_location_portable_id",
        "recorded_medication_name",
    ] {
        assert_eq!(rows[0][field], take[field], "{field}");
    }
    other.close().await;
    app.close().await;
}
