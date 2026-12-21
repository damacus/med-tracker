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

#[tokio::test]
async fn recorded_dose_survives_alternate_stock_restore_without_relabelling() {
    let app = Application::new().await;
    let token = app.token().await;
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
        .post(import_url(&app, "medication_takes"))
        .bearer_auth(&token)
        .json(&body)
        .send()
        .await
        .unwrap();
    Application::assert_status(response, 201).await;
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
    assert_eq!(
        personal.get("taken_from_medication_portable_id"),
        Some(&Value::Null)
    );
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
    *records = json!({"locations":locations, "medications":records["medications"], "person_medications":[assignment], "medication_takes":[take]});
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
