use super::*;
#[path = "terminal_person_schedule.rs"]
mod terminal;

async fn named_schedule_import(app: &Application, token: &str) -> Value {
    let source_id = super::super::schedule_lifecycle::create_schedule(app, token).await;
    let source = rows::schedules::Entity::find_by_id(source_id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let export = export_bundle(app, token).await;
    let mut payload = portable_crypto::decrypt(&export, PASSPHRASE).unwrap();
    let mut person = payload["records"]["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == app.fixture.adult.portable_id)
        .unwrap()
        .clone();
    person["dose_slot_times"] =
        json!({"breakfast":"09:00","lunch":null,"tea_time":null,"bedtime":null});
    let mut schedule = payload["records"]["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == source.portable_id)
        .unwrap()
        .clone();
    schedule["portable_id"] = json!(uuid::Uuid::new_v4());
    schedule["schedule_type"] = json!("daily");
    schedule["origin_time_zone"] = json!("UTC");
    schedule["schedule_config"] = json!({"dose_slots":["breakfast"],"times":["09:00"]});
    schedule["max_daily_doses"] = Value::Null;
    schedule["start_date"] = json!(chrono::Utc::now().date_naive().pred_opt().unwrap());
    schedule["end_date"] = Value::Null;
    payload["records"] = json!({"people":[person],"schedules":[schedule]});
    payload
}

#[tokio::test]
async fn named_dose_slots_restore_expired_schedule_at_its_original_clock_time() {
    let app = Application::new().await;
    let token = app.token().await;
    let mut payload = named_schedule_import(&app, &token).await;
    let schedule = &mut payload["records"]["schedules"][0];
    let ended = chrono::Utc::now().date_naive().pred_opt().unwrap();
    schedule["start_date"] = json!(ended.pred_opt().unwrap());
    schedule["end_date"] = json!(ended);
    schedule["schedule_config"]["times"] = json!(["08:00"]);
    let id = schedule["portable_id"].clone();
    let expected_config = schedule["schedule_config"].clone();
    for _ in 0..2 {
        Application::assert_status(import(&app, &token, &payload, false).await, 201).await;
    }
    let export = export_bundle(&app, &token).await;
    let output = portable_crypto::decrypt(&export, PASSPHRASE).unwrap();
    let restored = output["records"]["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == id)
        .unwrap();
    assert_eq!(restored["schedule_config"], expected_config);
    let person = output["records"]["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == app.fixture.adult.portable_id)
        .unwrap();
    assert_eq!(person["dose_slot_times"]["breakfast"], "09:00");
    let still_live = &mut payload["records"]["schedules"][0];
    still_live["portable_id"] = json!(uuid::Uuid::new_v4());
    still_live["end_date"] = Value::Null;
    Application::assert_status(import(&app, &token, &payload, false).await, 422).await;
    app.close().await;
}

async fn v1_export(app: &Application, token: &str) -> Value {
    let response = app
        .client
        .post(import_url(app, "portable_export?version=1"))
        .bearer_auth(token)
        .header(PASSPHRASE_HEADER, PASSPHRASE)
        .send()
        .await
        .unwrap();
    let response = super::super::portable_export::complete_export(app, token, response).await;
    let bundle = Application::assert_status(response, 200).await;
    portable_crypto::decrypt(&bundle["data"], PASSPHRASE).unwrap()
}

#[tokio::test]
async fn named_dose_slots_v1_export_uses_fixed_times_without_the_live_binding() {
    let app = Application::new().await;
    let token = app.token().await;
    let payload = named_schedule_import(&app, &token).await;
    let id = &payload["records"]["schedules"][0]["portable_id"];
    Application::assert_status(import(&app, &token, &payload, false).await, 201).await;
    let output = v1_export(&app, &token).await;
    let schedule = output["records"]["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| &row["portable_id"] == id)
        .unwrap();
    assert_eq!(schedule["schedule_config"]["times"], json!(["09:00"]));
    assert!(schedule["schedule_config"].get("dose_slots").is_none());
    assert_eq!(schedule["max_daily_doses"], 1);
    let mut schedule = schedule.clone();
    let cookie =
        super::super::platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email)
            .await;
    let change = super::super::person_owned_schedules::edit_dose_slots(
        &app,
        &cookie,
        app.fixture.adult.id,
        "08:00",
        "",
    )
    .await;
    Application::assert_status(change, 200).await;
    schedule["portable_id"] = json!(uuid::Uuid::new_v4());
    let restored_id = schedule["portable_id"].clone();
    let mut fixed = output;
    fixed["records"] = json!({"schedules":[schedule]});
    Application::assert_status(import(&app, &token, &fixed, false).await, 201).await;
    let export = export_bundle(&app, &token).await;
    let restored = portable_crypto::decrypt(&export, PASSPHRASE).unwrap();
    let schedule = restored["records"]["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == restored_id)
        .unwrap();
    assert_eq!(schedule["schedule_config"]["times"], json!(["09:00"]));
    app.close().await;
}

#[tokio::test]
async fn named_dose_slots_v1_replay_preserves_existing_legacy_binding() {
    let app = Application::new().await;
    let token = app.token().await;
    let cookie =
        super::super::platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email)
            .await;
    let person = &app.fixture.adult;
    let change = super::super::person_owned_schedules::edit_dose_slots(
        &app, &cookie, person.id, "09:00", "",
    )
    .await;
    Application::assert_status(change, 200).await;
    let medication = rows::medications::Entity::find_by_id(app.fixture.medication.id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let mut payload = json!({
        "format": "medtracker.portable.v3",
        "scope": "household",
        "exported_at": chrono::Utc::now(),
        "source_instance_id": "synthetic:test",
        "records": {"schedules": [{
            "portable_id": id,
            "person_portable_id": person.portable_id,
            "medication_portable_id": medication.portable_id,
            "active": true,
            "dose_amount": "1",
            "dose_unit": "tablet",
            "dose_cycle": "daily",
            "origin_time_zone": "UTC",
            "schedule_type": "daily",
            "schedule_config": {"dose_slots": ["breakfast"], "times": ["09:00"]},
            "max_daily_doses": null,
            "start_date": chrono::Utc::now().date_naive()
        }]}
    });
    Application::assert_status(import(&app, &token, &payload, false).await, 201).await;
    let source = rows::schedules::Entity::find()
        .filter(rows::schedules::Column::PortableId.eq(id))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    assert!(source.person_schedule_id.is_none());
    payload["format"] = json!("medtracker.portable.v1");
    payload["records"]["schedules"][0]["schedule_config"] = json!({"times": ["09:00"]});
    payload["records"]["schedules"][0]["max_daily_doses"] = json!(1);
    assert_v1_replay_keeps_binding(&app, &token, &source, &payload).await;
    app.close().await;
}

#[tokio::test]
async fn named_dose_slots_v1_replay_preserves_existing_person_owned_binding() {
    let app = Application::new().await;
    let token = app.token().await;
    let cookie =
        super::super::platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email)
            .await;
    let person = app.fixture.adult.id;
    let change =
        super::super::person_owned_schedules::edit_dose_slots(&app, &cookie, person, "09:00", "")
            .await;
    Application::assert_status(change, 200).await;
    let response = app.client.post(format!("{}/api/v1/households/{}/schedules", app.origin, app.fixture.household.id))
        .bearer_auth(&token)
        .json(&json!({"schedule": {
            "person_id": person.to_string(), "medication_id": app.fixture.medication.id.to_string(),
            "dose_amount": "1", "dose_unit": "tablet", "start_date": chrono::Utc::now().date_naive(),
            "origin_time_zone":"UTC", "schedule_type": "daily", "dose_cycle": "daily",
            "schedule_config": {"dose_slots": ["breakfast"]}
        }}))
        .send().await.unwrap();
    let created = Application::assert_status(response, 201).await;
    let source = rows::schedules::Entity::find_by_id(created["data"]["id"].as_i64().unwrap())
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    assert!(source.person_schedule_id.is_some());
    let mut payload = v1_export(&app, &token).await;
    let fixed = payload["records"]["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == source.portable_id)
        .unwrap();
    assert_eq!(fixed["max_daily_doses"], 1);
    payload["records"] = json!({"schedules": [fixed]});
    assert_v1_replay_keeps_binding(&app, &token, &source, &payload).await;
    payload["records"]["schedules"][0]["schedule_config"]["times"] = json!(["08:00"]);
    Application::assert_status(import(&app, &token, &payload, false).await, 422).await;
    app.close().await;
}

async fn assert_v1_replay_keeps_binding(
    app: &Application,
    token: &str,
    source: &rows::schedules::Model,
    payload: &Value,
) {
    assert!(source.max_daily_doses.is_none());
    let preflight = Application::assert_status(import(app, token, payload, true).await, 200).await;
    assert_eq!(preflight["data"]["errors"], json!([]));
    assert_eq!(preflight["data"]["conflicts"], json!([]));
    Application::assert_status(import(app, token, payload, false).await, 201).await;
    let restored = rows::schedules::Entity::find_by_id(source.id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(restored.schedule_config, source.schedule_config);
    assert_eq!(restored.max_daily_doses, source.max_daily_doses);
}

#[tokio::test]
async fn named_dose_slots_active_restore_rejects_an_explicit_cap_below_slot_count() {
    let app = Application::new().await;
    let token = app.token().await;
    let mut payload = named_schedule_import(&app, &token).await;
    payload["records"]["people"][0]["dose_slot_times"]["lunch"] = json!("13:00");
    let schedule = &mut payload["records"]["schedules"][0];
    schedule["schedule_type"] = json!("multiple_daily");
    schedule["schedule_config"] =
        json!({"dose_slots":["breakfast","lunch"],"times":["09:00","13:00"]});
    schedule["max_daily_doses"] = json!(1);
    Application::assert_status(import(&app, &token, &payload, false).await, 422).await;
    payload["records"]["schedules"][0]["max_daily_doses"] = Value::Null;
    Application::assert_status(import(&app, &token, &payload, false).await, 201).await;
    app.close().await;
}

#[tokio::test]
async fn named_dose_slots_round_trip_unused_times_and_local_history() {
    let app = Application::new().await;
    let token = app.token().await;
    let source_id = super::super::schedule_lifecycle::create_schedule(&app, &token).await;
    let source = rows::schedules::Entity::find_by_id(source_id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let export = export_bundle(&app, &token).await;
    let mut incoming = portable_crypto::decrypt(&export, PASSPHRASE).unwrap();
    let mut person = incoming["records"]["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == app.fixture.adult.portable_id)
        .unwrap()
        .clone();
    person["dose_slot_times"] =
        json!({"breakfast":"09:00","lunch":"13:00","tea_time":null,"bedtime":null});
    let mut copy = incoming["records"]["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == source.portable_id)
        .unwrap()
        .clone();
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now();
    let day = now.date_naive().pred_opt().unwrap();
    let start = day.pred_opt().unwrap();
    copy["portable_id"] = json!(id);
    copy["start_date"] = json!(start);
    copy["end_date"] = Value::Null;
    copy["schedule_type"] = json!("daily");
    copy["origin_time_zone"] = json!("UTC");
    copy["schedule_config"] = json!({"dose_slots":["breakfast"],"times":["09:00"]});
    copy["slot_timing_history"] = json!([{"effective_on":day,"changed_at":day.and_hms_opt(12,0,0).unwrap().and_utc(),"previous_times":["08:00"],"next_times":["09:00"]}]);
    incoming["records"] = json!({"people":[person],"schedules":[copy]});
    for _ in 0..2 {
        Application::assert_status(import(&app, &token, &incoming, false).await, 201).await;
    }
    let export = export_bundle(&app, &token).await;
    let output = portable_crypto::decrypt(&export, PASSPHRASE).unwrap();
    let restored = output["records"]["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == id)
        .unwrap();
    assert_eq!(restored["slot_timing_history"], copy["slot_timing_history"]);
    let profile = output["records"]["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == app.fixture.adult.portable_id)
        .unwrap();
    assert_eq!(profile["dose_slot_times"], person["dose_slot_times"]);
    let times=app.client.get(format!("{}/api/v1/households/{}/schedules/{id}/dose_occurrences?start_date={start}&end_date={day}",app.origin,app.fixture.household.id)).bearer_auth(&token).send().await.unwrap();
    let result = Application::assert_status(times, 200).await;
    assert_eq!(
        result["data"][0]["scheduled_at"],
        format!("{start}T08:00:00Z")
    );
    assert_eq!(
        result["data"][1]["scheduled_at"],
        format!("{day}T09:00:00Z")
    );
    incoming["records"]["schedules"][0]["slot_timing_history"][0]["previous_times"] =
        json!(["07:00"]);
    Application::assert_status(import(&app, &token, &incoming, false).await, 422).await;
    app.close().await;
}

async fn source_bundle(app: &Application, token: &str, source: &rows::schedules::Model) -> Value {
    let bundle = export_bundle(app, token).await;
    let mut payload = portable_crypto::decrypt(&bundle, PASSPHRASE).unwrap();
    let schedule = payload["records"]["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == source.portable_id)
        .unwrap()
        .clone();
    payload["records"] = json!({"schedules":[schedule]});
    payload
}

async fn import(
    app: &Application,
    token: &str,
    payload: &Value,
    dry_run: bool,
) -> reqwest::Response {
    app.client
        .post(import_url(
            app,
            if dry_run {
                "portable_imports/dry_run"
            } else {
                "portable_imports"
            },
        ))
        .bearer_auth(token)
        .header(PASSPHRASE_HEADER, PASSPHRASE)
        .json(&json!({"bundle":portable_crypto::encrypt(payload,PASSPHRASE).unwrap()}))
        .send()
        .await
        .unwrap()
}

async fn effects(app: &Application, source_id: i64) -> Value {
    let source = rows::schedules::Entity::find_by_id(source_id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let canonical =
        rows::person_schedules::Entity::find_by_id(source.person_schedule_id.as_ref().unwrap())
            .one(&app.fixture.admin)
            .await
            .unwrap()
            .unwrap();
    let stock = rows::medications::Entity::find_by_id(app.fixture.medication.id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let pauses = rows::medication_pause_periods::Entity::find()
        .filter(rows::medication_pause_periods::Column::ScheduleId.eq(source_id))
        .all(&app.fixture.admin)
        .await
        .unwrap();
    let notifications = rows::notification_events::Entity::find()
        .filter(rows::notification_events::Column::HouseholdId.eq(app.fixture.household.id))
        .count(&app.fixture.admin)
        .await
        .unwrap();
    json!({"source":source,"canonical":canonical,"stock":stock,"pauses":pauses,"notifications":notifications})
}

#[tokio::test]
async fn person_owned_schedule_restore_keeps_current_clinical_state_and_pause_projection() {
    let app = Application::new().await;
    let token = app.token().await;
    let source_id = super::super::schedule_lifecycle::create_schedule(&app, &token).await;
    let source = rows::schedules::Entity::find_by_id(source_id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let payload = source_bundle(&app, &token, &source).await;
    let before = effects(&app, source_id).await;
    for dry in [true, false, false] {
        let response = import(&app, &token, &payload, dry).await;
        assert_eq!(
            response.status().as_u16(),
            if dry { 200 } else { 201 },
            "{}",
            response.text().await.unwrap()
        );
        assert_eq!(effects(&app, source_id).await, before);
    }
    let mut clinical = payload.clone();
    clinical["records"]["schedules"][0]["dose_amount"] = json!("9");
    for dry in [true, false] {
        let response = import(&app, &token, &clinical, dry).await;
        let status = response.status().as_u16();
        let body = response.text().await.unwrap();
        assert_eq!(
            status,
            if dry { 200 } else { 422 },
            "clinical mismatch must reject atomically: {body}"
        );
        assert!(str::contains(&body, "person-owned"));
        assert_eq!(effects(&app, source_id).await, before);
    }
    let mut paused = payload.clone();
    paused["records"]["medication_pause_periods"] = json!([{"portable_id":uuid::Uuid::new_v4().to_string(),"source_type":"schedule","source_portable_id":source.portable_id,"reason":"clinician_advice","note":null,"started_at":"2026-10-01T09:00:00Z","ended_at":null,"legacy_context":false,"recorded_by_person_portable_id":app.fixture.adult.portable_id,"resumed_by_person_portable_id":null}]);
    for dry in [true, false] {
        let response = import(&app, &token, &paused, dry).await;
        let status = response.status().as_u16();
        let body = response.text().await.unwrap();
        assert_eq!(
            status,
            if dry { 200 } else { 422 },
            "pause mismatch must reject atomically: {body}"
        );
        assert!(str::contains(&body, "person-owned"));
        assert_eq!(effects(&app, source_id).await, before);
    }
    app.close().await;
}
