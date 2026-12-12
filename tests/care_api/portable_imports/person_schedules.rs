use super::*;
#[path = "terminal_person_schedule.rs"]
mod terminal;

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
