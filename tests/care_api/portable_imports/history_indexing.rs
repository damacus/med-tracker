use super::*;
#[path = "recorded_dose.rs"]
mod recorded_dose;
use med_tracker::models::{
    _entities::{
        shared_schedule_administrations as administrations,
        shared_schedule_adoption_facts as facts, shared_schedule_states,
    },
    access::{self, Actor, HouseholdScope, TenantTransaction},
};
use sea_orm::{
    QueryOrder,
    prelude::Decimal,
    sea_query::{Func, SimpleExpr},
};
use sha2::{Digest, Sha256};

async fn import(
    app: &Application,
    token: &str,
    payload: &Value,
    dry_run: bool,
) -> reqwest::Response {
    let bundle = portable_crypto::encrypt(payload, PASSPHRASE).unwrap();
    submit_bundle(app, token, &bundle, dry_run).await
}

async fn submit_bundle(
    app: &Application,
    token: &str,
    bundle: &Value,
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
        .json(&json!({"bundle":bundle}))
        .send()
        .await
        .unwrap()
}

fn take_bundle(
    source: &rows::schedules::Model,
    take_portable_id: &str,
    taken_at: &str,
    dose_amount: &str,
) -> Value {
    json!({"format":"medtracker.portable.v1","scope":"household","exported_at":"2026-10-29T10:00:00Z","source_instance_id":"synthetic:test",
        "records":{"medication_takes":[{
            "portable_id":take_portable_id,
            "client_uuid":uuid::Uuid::new_v4().to_string(),
            "source_type":"schedule",
            "source_portable_id":source.portable_id,
            "taken_at":taken_at,
            "dose_amount":dose_amount,
            "dose_unit":"tablet"}]}})
}

async fn exported_episode(app: &Application, event: &str) -> Value {
    let tenant = access::begin(&app.context.db, &app.fixture.scope(), None)
        .await
        .unwrap();
    let download = med_tracker::models::care::profile_export::build(&tenant, "health_data_json")
        .await
        .unwrap();
    tenant.commit().await.unwrap();
    let exported: Value = serde_json::from_slice(&download.bytes).unwrap();
    exported["records"]["health_events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == event)
        .unwrap()
        .clone()
}

#[tokio::test]
async fn portable_import_episode_entries_reject_future_provenance_and_impossible_local_days() {
    let app = Application::new().await;
    let token = app.token().await;
    let person = portable_id(&app, "people", app.fixture.adult.id).await;
    let mut payload = json!({
        "format":"medtracker.portable.v3", "scope":"household",
        "records":{"health_events":[{
            "portable_id": uuid::Uuid::new_v4().to_string(), "person_portable_id": person,
            "event_kind":"illness", "title":"Synthetic episode", "started_on":"2026-10-10",
            "entries": [{
                "portable_id": uuid::Uuid::new_v4().to_string(),
                "occurred_on":"2026-10-12", "occurred_time":null, "time_zone":null,
                "body":"Synthetic follow-up", "created_at":"2026-10-11T10:00:00Z"
            }]
        }]}
    });
    let preview = Application::assert_status(import(&app, &token, &payload, true).await, 200).await;
    assert_eq!(preview["data"]["errors"], json!([]));
    for (day, created_at) in [
        ("2026-10-12", "2026-10-11T09:59:59Z"),
        ("2099-12-31", "2026-10-11T10:00:00Z"),
        ("2026-10-12", "2099-12-31T12:00:00Z"),
    ] {
        let note = &mut payload["records"]["health_events"][0]["entries"][0];
        note["occurred_on"] = json!(day);
        note["created_at"] = json!(created_at);
        for dry_run in [true, false] {
            Application::assert_status(import(&app, &token, &payload, dry_run).await, 422).await;
        }
    }
    app.close().await;
}

#[tokio::test]
async fn portable_import_episode_entries_preserve_exported_medication_snapshots_on_replay() {
    use rows::health_event_medications as links;
    let app = Application::new().await;
    let token = app.token().await;
    let household = app.fixture.household.id;
    let person = portable_id(&app, "people", app.fixture.adult.id).await;
    let event = uuid::Uuid::new_v4().to_string();
    let original = json!({
        "format":"medtracker.portable.v3", "scope":"household",
        "records":{"health_events":[{
            "portable_id": event, "person_portable_id": person,
            "event_kind":"suspected_side_effect", "title":"Historical reaction",
            "started_on":"2026-10-10"
        }]}
    });
    Application::assert_status(import(&app, &token, &original, false).await, 201).await;
    let id = rows::health_events::Entity::find()
        .filter(rows::health_events::Column::HouseholdId.eq(household))
        .filter(rows::health_events::Column::PortableId.eq(&event))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap()
        .id;
    let now = chrono::Utc::now().naive_utc();
    let linked = links::Entity::find()
        .filter(links::Column::HouseholdId.eq(household))
        .filter(links::Column::HealthEventId.eq(id))
        .order_by_asc(links::Column::Id);
    for (medication_id, name) in [
        (None, "Unavailable medicine"),
        (Some(app.fixture.medication.id), "Original medicine name"),
    ] {
        links::ActiveModel {
            household_id: Set(household),
            health_event_id: Set(id),
            medication_id: Set(medication_id),
            medication_name: Set(name.to_owned()),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(&app.fixture.admin)
        .await
        .unwrap();
        let expected = linked.clone().all(&app.fixture.admin).await.unwrap();
        let mut exported = exported_episode(&app, &event).await;
        assert_eq!(
            exported["medication_portable_ids"]
                .as_array()
                .unwrap()
                .len(),
            usize::from(medication_id.is_some())
        );
        exported["entries"] = json!([{
            "portable_id": uuid::Uuid::new_v4().to_string(),
            "occurred_on":"2026-10-11", "occurred_time":null, "time_zone":null,
            "body":"Follow-up", "created_at":"2026-10-11T10:00:00Z"
        }]);
        let payload = json!({"format":"medtracker.portable.v3", "scope":"household", "records":{"health_events":[exported]}});
        for _ in 0..2 {
            Application::assert_status(import(&app, &token, &payload, false).await, 201).await;
            assert_eq!(
                linked.clone().all(&app.fixture.admin).await.unwrap(),
                expected
            );
        }
    }
    app.close().await;
}

#[tokio::test]
async fn portable_import_episode_entries_round_trip_and_preserve_existing_history() {
    let app = Application::new().await;
    let token = app.token().await;
    let person = portable_id(&app, "people", app.fixture.adult.id).await;
    let event = format!("episode-{}", app.fixture.client_uuid);
    let entry = json!({
        "portable_id": uuid::Uuid::new_v4().to_string(),
        "occurred_on": "2026-10-11", "occurred_time": "10:15:00",
        "time_zone": "Europe/London", "body": "Synthetic follow-up",
        "created_at": "2026-10-11T09:21:13Z"
    });
    let legacy = json!({
        "format":"medtracker.portable.v3", "scope":"household",
        "records":{"health_events":[{
            "portable_id": event, "person_portable_id": person,
            "event_kind":"illness", "title":"Synthetic episode",
            "started_on":"2026-10-10", "notes":"Original notes"
        }]}
    });
    Application::assert_status(import(&app, &token, &legacy, false).await, 201).await;
    let mut payload = legacy.clone();
    payload["records"]["health_events"][0]["entries"] = json!([entry]);
    let changes = rows::api_change_events::Entity::find()
        .filter(rows::api_change_events::Column::HouseholdId.eq(app.fixture.household.id))
        .filter(rows::api_change_events::Column::RecordPortableId.eq(event.as_str()));
    let previous = changes.clone().count(&app.fixture.admin).await.unwrap();
    for bundle in [&payload, &payload, &legacy] {
        Application::assert_status(import(&app, &token, bundle, false).await, 201).await;
        assert_eq!(
            changes.clone().count(&app.fixture.admin).await.unwrap(),
            previous + 1
        );
    }
    let imported = rows::health_event_entries::Entity::find()
        .filter(rows::health_event_entries::Column::HouseholdId.eq(app.fixture.household.id))
        .filter(
            rows::health_event_entries::Column::PortableId
                .eq(entry["portable_id"].as_str().unwrap()),
        )
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(imported.recorded_by_membership_id, None);
    let mut changed = entry.clone();
    changed["body"] = json!("Changed");
    for (field, value) in [
        ("started_on", json!("2026-10-12")),
        ("ended_on", json!("2026-10-10")),
        (
            "portable_id",
            json!(format!("other-{}", app.fixture.client_uuid)),
        ),
        ("entries", json!([changed])),
    ] {
        let mut conflict = if matches!(field, "started_on" | "ended_on") {
            legacy.clone()
        } else {
            payload.clone()
        };
        conflict["records"]["health_events"][0][field] = value;
        let preview =
            Application::assert_status(import(&app, &token, &conflict, true).await, 200).await;
        assert!(!preview["data"]["errors"].as_array().unwrap().is_empty());
        Application::assert_status(import(&app, &token, &conflict, false).await, 422).await;
    }
    let restored = exported_episode(&app, &event).await;
    assert_eq!(restored["notes"], "Original notes");
    let entries = restored["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    for field in [
        "portable_id",
        "occurred_on",
        "occurred_time",
        "time_zone",
        "body",
    ] {
        assert_eq!(entries[0][field], entry[field]);
    }
    assert_eq!(
        chrono::DateTime::parse_from_rfc3339(entries[0]["created_at"].as_str().unwrap()).unwrap(),
        chrono::DateTime::parse_from_rfc3339(entry["created_at"].as_str().unwrap()).unwrap()
    );
    app.close().await;
}

#[tokio::test]
async fn portable_import_validates_and_restores_references_within_a_bundle() {
    let app = Application::new().await;
    let token = app.token().await;
    let id = |kind: &str| format!("{kind}-{}", app.fixture.client_uuid);
    let first_location = id("first-location");
    let stock_location = id("stock-location");
    let medication = id("medication");
    let dosage = id("dosage");
    let schedule = id("schedule");
    let take = id("take");
    let occurrence = id("occurrence");
    let health_event = id("health-event");
    let person = portable_id(&app, "people", app.fixture.adult.id).await;
    let payload = json!({
        "format": "medtracker.portable.v2",
        "scope": "household",
        "records": {
            "locations": [
                {"portable_id": first_location, "name": "First cupboard"},
                {"portable_id": stock_location, "name": "Stock cupboard"}
            ],
            "medications": [{
                "portable_id": medication, "name": "Synthetic reference tablets",
                "location_portable_id": stock_location
            }],
            "dosage_options": [{
                "portable_id": dosage, "medication_portable_id": medication,
                "amount": "1", "unit": "tablet", "frequency": "daily",
                "default_max_daily_doses": 2, "default_min_hours_between_doses": "4",
                "default_dose_cycle": "daily"
            }],
            "schedules": [{
                "portable_id": schedule, "person_portable_id": person,
                "medication_portable_id": medication, "source_dosage_option_portable_id": dosage,
                "dose_amount": "1", "dose_unit": "tablet", "schedule_type": "daily",
                "schedule_config": {"times":["08:00"]}, "start_date": "2026-10-01", "active": true
            }],
            "medication_takes": [{
                "portable_id": take, "source_type": "schedule", "source_portable_id": schedule,
                "taken_at": "2026-10-10T08:00:00Z", "dose_amount": "1", "dose_unit": "tablet",
                "taken_from_medication_portable_id": medication,
                "taken_from_location_portable_id": stock_location
            }],
            "dose_occurrences": [{
                "portable_id": occurrence, "source_type": "schedule", "source_portable_id": schedule,
                "window_starts_on": "2026-10-10", "window_ends_on": "2026-10-10", "position": 1,
                "outcome": "taken", "resolved_at": "2026-10-10T08:00:00Z",
                "medication_take_portable_id": take
            }],
            "health_events": [{
                "portable_id": health_event, "person_portable_id": person,
                "event_kind": "suspected_side_effect", "title": "Synthetic health event",
                "started_on": "2026-10-10", "medication_portable_ids": [medication]
            }]
        }
    });
    let mut invalid = payload.clone();
    invalid["records"]["medications"][0]["location_portable_id"] = json!(id("missing-location"));
    invalid["records"]["dose_occurrences"][0]["source_type"] = json!("person_medication");
    invalid["records"]["dose_occurrences"][0]["source_portable_id"] =
        json!(app.fixture.assignment.portable_id);
    let rejected =
        Application::assert_status(import(&app, &token, &invalid, true).await, 200).await;
    let errors = rejected["data"]["errors"].as_array().unwrap();
    for message in [
        "medications[0].location_portable_id references unknown locations portable ID",
        "dose_occurrences[0].medication_take_portable_id does not match source",
    ] {
        assert!(
            errors.iter().any(|error| error.as_str() == Some(message)),
            "{rejected}"
        );
    }
    let mut historical_location = payload.clone();
    historical_location["records"]["medication_takes"][0]["taken_from_location_portable_id"] =
        json!(first_location);
    let rejected =
        Application::assert_status(import(&app, &token, &historical_location, true).await, 200)
            .await;
    assert!(rejected["data"]["errors"].as_array().unwrap().iter().any(|error|
        error == "medication_takes[0].taken_from_location_portable_id does not match medication location"));
    historical_location["format"] = json!("medtracker.portable.v3");
    let preview =
        Application::assert_status(import(&app, &token, &historical_location, true).await, 200)
            .await;
    assert_eq!(preview["data"]["errors"], json!([]), "{preview}");

    let mut missing_required = payload.clone();
    missing_required["records"]["medications"][0]["location_portable_id"] = Value::Null;
    let response = import(&app, &token, &missing_required, true).await;
    assert_eq!(response.status().as_u16(), 422);
    assert!(str::contains(
        &response.text().await.unwrap(),
        "medications[0].location_portable_id is required"
    ));

    let preview = Application::assert_status(import(&app, &token, &payload, true).await, 200).await;
    assert_eq!(preview["data"]["errors"], json!([]), "{preview}");
    assert_eq!(preview["data"]["counts"]["locations"], 2);
    let persisted_locations = location::Entity::find()
        .filter(location::Column::HouseholdId.eq(app.fixture.household.id))
        .filter(
            location::Column::PortableId.is_in([first_location.as_str(), stock_location.as_str()]),
        )
        .count(&app.fixture.admin)
        .await
        .unwrap();
    assert_eq!(persisted_locations, 0);

    let restored =
        Application::assert_status(import(&app, &token, &payload, false).await, 201).await;
    assert_eq!(restored["data"]["errors"], json!([]), "{restored}");
    let response = app
        .client
        .get(import_url(&app, "sync/snapshot"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let snapshot = Application::assert_status(response, 200).await;
    for (kind, portable_id, field, expected) in [
        (
            "medications",
            &medication,
            "location_portable_id",
            &stock_location,
        ),
        (
            "schedules",
            &schedule,
            "source_dosage_option_portable_id",
            &dosage,
        ),
        ("medication_takes", &take, "source_portable_id", &schedule),
        (
            "dose_occurrences",
            &occurrence,
            "medication_take_portable_id",
            &take,
        ),
    ] {
        let record = snapshot["data"]["records"][kind]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["portable_id"] == portable_id.as_str())
            .unwrap_or_else(|| panic!("missing restored {kind} record"));
        assert_eq!(record[field], expected.as_str(), "{kind}.{field}");
    }
    let events = snapshot["data"]["records"]["health_events"]
        .as_array()
        .unwrap();
    let event = events
        .iter()
        .find(|row| row["portable_id"] == health_event.as_str())
        .unwrap();
    assert_eq!(event["medication_portable_ids"], json!([medication]));
    app.close().await;
}

#[tokio::test]
async fn portable_import_attributes_supported_assignment_sources_and_rejects_unknown_types() {
    let app = Application::new().await;
    let token = app.token().await;
    let take_id = format!("assignment-take-{}", app.fixture.client_uuid);
    let person = portable_id(&app, "people", app.fixture.assignment.person_id).await;
    let mut payload = json!({
        "format": "medtracker.portable.v1",
        "scope": "household",
        "records": {"medication_takes": [{
            "portable_id": take_id,
            "source_type": "unsupported",
            "source_portable_id": app.fixture.assignment.portable_id,
            "taken_at": "2026-10-10T08:00:00Z",
            "dose_amount": "1",
            "dose_unit": "tablet"
        }]}
    });
    let changes = rows::api_change_events::Entity::find()
        .filter(rows::api_change_events::Column::HouseholdId.eq(app.fixture.household.id))
        .filter(rows::api_change_events::Column::RecordPortableId.eq(take_id.as_str()));

    for dry_run in [true, false] {
        let denied =
            Application::assert_status(import(&app, &token, &payload, dry_run).await, 403).await;
        assert_eq!(denied["error"]["code"], "forbidden");
    }
    assert!(take_row(&app, &take_id).await.is_none());
    assert_eq!(changes.clone().count(&app.fixture.admin).await.unwrap(), 0);

    payload["records"]["medication_takes"][0]["source_type"] = json!("person_medication");
    let restored =
        Application::assert_status(import(&app, &token, &payload, false).await, 201).await;
    assert_eq!(restored["data"]["applied"], true);
    let take = take_row(&app, &take_id).await.unwrap();
    assert_eq!(take.person_medication_id, Some(app.fixture.assignment.id));
    let change = changes.one(&app.fixture.admin).await.unwrap().unwrap();
    assert_eq!(change.metadata["person_portable_id"], person);
    app.close().await;
}

fn assignment_history(app: &Application) -> Value {
    let id = |prefix: &str| format!("{prefix}-{}", app.fixture.client_uuid);
    let retired = id("retired");
    let as_needed = id("as-needed");
    let original = id("original");
    let current = id("current");
    let taken = id("routine-take");
    let person = &app.fixture.adult.portable_id;
    json!({
        "format": "medtracker.portable.v3", "scope": "household",
        "records": {
            "locations": [
                {"portable_id": original, "name": "Original cupboard"},
                {"portable_id": current, "name": "Current cupboard"}
            ],
            "medications": [
                {"portable_id": id("regular"), "name": "Synthetic teal tablets",
                 "current_supply": "31.0", "location_portable_id": current},
                {"portable_id": id("occasional"), "name": "Synthetic violet tablets",
                 "current_supply": "17.0", "location_portable_id": current}
            ],
            "person_medications": [
                {"portable_id": retired, "person_portable_id": person,
                 "medication_portable_id": id("regular"), "administration_kind": "routine",
                 "active": false, "retired_at": "2026-10-10T10:00:00.000000Z",
                 "dose_amount": "1.0", "dose_unit": "tablet", "position": 2},
                {"portable_id": as_needed, "person_portable_id": person,
                 "medication_portable_id": id("occasional"), "administration_kind": "as_needed",
                 "active": false, "retired_at": null, "dose_amount": "2.0", "dose_unit": "tablet", "position": 3}
            ],
            "medication_pause_periods": [
                {"portable_id": id("closed"), "source_type": "person_medication",
                 "source_portable_id": retired, "reason": "clinician_advice", "legacy_context": false,
                 "started_at": "2026-10-01T09:00:00.000000Z", "ended_at": "2026-10-04T09:00:00.000000Z"},
                {"portable_id": id("open"), "source_type": "person_medication",
                 "source_portable_id": as_needed, "reason": "side_effects", "legacy_context": false,
                 "note": "Synthetic private pause",
                 "started_at": "2026-10-09T09:00:00.000000Z", "ended_at": null}
            ],
            "medication_takes": [
                {"portable_id": taken, "source_type": "person_medication", "source_portable_id": retired,
                 "taken_at": "2026-10-05T08:00:00.000000Z", "dose_amount": "1.0", "dose_unit": "tablet",
                 "taken_from_medication_portable_id": id("regular"), "taken_from_location_portable_id": original},
                {"portable_id": id("occasional-take"), "source_type": "person_medication", "source_portable_id": as_needed,
                 "taken_at": "2026-10-06T10:15:00.000000Z", "dose_amount": "2.0", "dose_unit": "tablet",
                 "taken_from_medication_portable_id": id("occasional"), "taken_from_location_portable_id": original}
            ],
            "dose_occurrences": [{
                "portable_id": id("outcome"), "source_type": "person_medication", "source_portable_id": retired,
                "window_starts_on": "2026-10-05", "window_ends_on": "2026-10-05", "position": 1,
                "outcome": "taken", "resolved_at": "2026-10-05T08:00:00.000000Z", "medication_take_portable_id": taken
            }]
        }
    })
}

async fn assert_assignment_history(app: &Application, token: &str, payload: &Value) {
    let response = app
        .client
        .get(import_url(app, "sync/snapshot"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    let snapshot = Application::assert_status(response, 200).await;
    let saved = &snapshot["data"]["records"];
    for (kind, expected) in payload["records"].as_object().unwrap() {
        let records = saved[kind].as_array().unwrap();
        for entry in expected.as_array().unwrap() {
            let row = records
                .iter()
                .find(|row| row["portable_id"] == entry["portable_id"])
                .unwrap_or_else(|| panic!("missing restored {kind}"));
            for (field, value) in entry.as_object().unwrap() {
                assert_eq!(row.get(field), Some(value), "{kind}.{field}");
            }
        }
    }
    let assignments = &payload["records"]["person_medications"];
    let outcomes = saved["dose_occurrences"].as_array().unwrap();
    for (index, count) in [(0, 1), (1, 0)] {
        assert_eq!(
            outcomes
                .iter()
                .filter(|row| row["source_portable_id"] == assignments[index]["portable_id"])
                .count(),
            count
        );
    }
}

#[tokio::test]
async fn portable_assignment_history_preserves_retirement_pauses_and_original_doses() {
    let app = Application::new().await;
    let token = app.token().await;
    let foreign = Fixture::new().await;
    let payload = assignment_history(&app);
    let before = import_effects(&app).await;
    let mut wrong_link = payload.clone();
    wrong_link["records"]["dose_occurrences"][0]["medication_take_portable_id"] =
        payload["records"]["medication_takes"][1]["portable_id"].clone();
    let mut foreign_source = payload.clone();
    foreign_source["records"]["medication_takes"][1]["source_portable_id"] =
        json!(foreign.assignment.portable_id);
    for (invalid, reason) in [
        (
            wrong_link,
            "medication_take_portable_id does not match source",
        ),
        (
            foreign_source,
            "source_portable_id references unknown person_medications",
        ),
    ] {
        for dry in [true, false] {
            let response = import(&app, &token, &invalid, dry).await;
            assert_eq!(response.status().as_u16(), if dry { 200 } else { 422 });
            let body = response.text().await.unwrap();
            assert!(str::contains(&body, reason));
            for sensitive in [
                "Synthetic private pause",
                "Synthetic teal tablets",
                "2026-10-06T10:15",
                &foreign.assignment.portable_id,
            ] {
                assert!(!str::contains(&body, sensitive));
            }
            assert_eq!(import_effects(&app).await, before);
        }
    }
    let preview = Application::assert_status(import(&app, &token, &payload, true).await, 200).await;
    assert_eq!(preview["data"]["errors"], json!([]));
    assert_eq!(preview["data"]["conflicts"], json!([]));
    assert_eq!(preview["data"]["counts"]["person_medications"], 2);
    assert_eq!(preview["data"]["counts"]["dose_occurrences"], 1);
    assert_eq!(import_effects(&app).await, before);
    let bundle = portable_crypto::encrypt(&payload, PASSPHRASE).unwrap();
    let reencrypted = portable_crypto::encrypt(&payload, PASSPHRASE).unwrap();
    for envelope in [&bundle, &bundle, &reencrypted] {
        let result =
            Application::assert_status(submit_bundle(&app, &token, envelope, false).await, 201)
                .await;
        assert_eq!(result["data"]["applied"], true);
        assert_assignment_history(&app, &token, &payload).await;
        let after = import_effects(&app).await;
        assert_eq!(after["takes"], before["takes"].as_u64().unwrap() + 2);
        for field in ["stock", "notifications", "deliveries", "jobs"] {
            assert_eq!(after[field], before[field], "{field}");
        }
    }
    foreign.close().await;
    app.close().await;
}

async fn take_row(
    app: &Application,
    take_portable_id: &str,
) -> Option<rows::medication_takes::Model> {
    rows::medication_takes::Entity::find()
        .filter(rows::medication_takes::Column::HouseholdId.eq(app.fixture.household.id))
        .filter(rows::medication_takes::Column::PortableId.eq(take_portable_id))
        .one(&app.fixture.admin)
        .await
        .unwrap()
}

async fn fact_row(app: &Application, take_id: i64) -> Option<facts::Model> {
    facts::Entity::find_by_id(take_id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
}

async fn index_rows(app: &Application, take_id: i64) -> Vec<administrations::Model> {
    administrations::Entity::find()
        .filter(administrations::Column::MedicationTakeId.eq(take_id))
        .all(&app.fixture.admin)
        .await
        .unwrap()
}

async fn schedule_patch(app: &Application, token: &str, source_id: i64, fields: Value) -> u16 {
    app.client
        .patch(format!(
            "{}/api/v1/households/{}/schedules/{source_id}",
            app.origin, app.fixture.household.id
        ))
        .bearer_auth(token)
        .json(&json!({"schedule":fields}))
        .send()
        .await
        .unwrap()
        .status()
        .as_u16()
}

async fn record_take(app: &Application, token: &str, source_id: i64, taken_at: &str) -> u16 {
    app.client
        .post(format!(
            "{}/api/v1/households/{}/medication_takes",
            app.origin, app.fixture.household.id
        ))
        .bearer_auth(token)
        .json(&json!({"medication_take":{"source_type":"schedule","source_id":source_id.to_string(),"dose_amount":"2","dose_unit":"tablet","taken_at":taken_at,"client_uuid":uuid::Uuid::new_v4().to_string()}}))
        .send()
        .await
        .unwrap()
        .status()
        .as_u16()
}

async fn post_take(
    app: &Application,
    token: &str,
    source_id: i64,
    taken_at: &str,
) -> rows::medication_takes::Model {
    let response = Application::assert_status(
        app.client
            .post(format!(
                "{}/api/v1/households/{}/medication_takes",
                app.origin, app.fixture.household.id
            ))
            .bearer_auth(token)
            .json(&json!({"medication_take":{"source_type":"schedule","source_id":source_id.to_string(),"dose_amount":"2","dose_unit":"tablet","taken_at":taken_at,"client_uuid":uuid::Uuid::new_v4().to_string()}}))
            .send()
            .await
            .unwrap(),
        201,
    )
    .await;
    rows::medication_takes::Entity::find_by_id(response["data"]["id"].as_i64().unwrap())
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn restore_indexes_prior_take_without_operational_side_effects() {
    let app = Application::new().await;
    let token = app.token().await;
    let source_id = super::super::schedule_lifecycle::create_schedule(&app, &token).await;
    assert_eq!(
        schedule_patch(&app, &token, source_id, json!({"max_daily_doses":1})).await,
        200
    );
    let source = rows::schedules::Entity::find_by_id(source_id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let plan = source.person_schedule_id.clone().unwrap();
    let before = import_effects(&app).await;
    let take_portable_id = uuid::Uuid::new_v4().to_string();
    let taken_at = (chrono::Utc::now().date_naive() - chrono::Duration::days(1))
        .and_hms_opt(12, 0, 0)
        .unwrap()
        .and_utc();
    let payload = take_bundle(&source, &take_portable_id, &taken_at.to_rfc3339(), "2");
    let dry = import(&app, &token, &payload, true).await;
    assert_eq!(dry.status().as_u16(), 200, "{}", dry.text().await.unwrap());
    assert!(
        take_row(&app, &take_portable_id).await.is_none(),
        "dry run must not write history"
    );
    let response = import(&app, &token, &payload, false).await;
    assert_eq!(
        response.status().as_u16(),
        201,
        "{}",
        response.text().await.unwrap()
    );
    let take = take_row(&app, &take_portable_id)
        .await
        .expect("restored take must exist");
    assert!(
        !take.historical_entry,
        "older payloads default to normal entry provenance"
    );
    assert_eq!(take.schedule_id, Some(source_id));
    assert_eq!(take.person_medication_id, None);
    assert!(
        (take.taken_at.unwrap().and_utc() - taken_at).abs() <= chrono::Duration::microseconds(1),
        "restore must preserve the original taken_at, not stamp restore time"
    );
    let fact = fact_row(&app, take.id)
        .await
        .expect("restored take on a linked source must mint its original evidence");
    assert_eq!(fact.person_schedule_id.as_deref(), Some(plan.as_str()));
    assert_eq!(fact.source_schedule_id, source_id);
    assert_eq!(fact.person_id, source.person_id);
    assert_eq!(fact.household_id, app.fixture.household.id);
    assert_eq!(fact.captured_by_account_id, app.fixture.account.id);
    assert_eq!(fact.captured_by_person_id, app.fixture.adult.id);
    assert_eq!(fact.captured_by_membership_id, app.fixture.membership.id);
    assert!(
        fact.guardian_declaration_id.is_none(),
        "self capture records no declaration"
    );
    let entries = index_rows(&app, take.id).await;
    assert_eq!(entries.len(), 1, "exactly one safety index row must exist");
    assert_eq!(entries[0].person_schedule_id, plan);
    assert_eq!(entries[0].household_id, app.fixture.household.id);
    assert_eq!(entries[0].taken_at, take.taken_at.unwrap());
    let state = shared_schedule_states::Entity::find_by_id(&plan)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(state.latest_taken_at, take.taken_at);
    let after = import_effects(&app).await;
    assert_eq!(
        after["takes"].as_u64().unwrap(),
        before["takes"].as_u64().unwrap() + 1
    );
    for field in [
        "stock",
        "memberships",
        "declarations",
        "carers",
        "grants",
        "notifications",
        "deliveries",
        "jobs",
    ] {
        assert_eq!(after[field], before[field], "{field}");
    }
    let replay = import(&app, &token, &payload, false).await;
    assert_eq!(
        replay.status().as_u16(),
        201,
        "repeated restore of unchanged history stays idempotent: {}",
        replay.text().await.unwrap()
    );
    assert_eq!(
        rows::medication_takes::Entity::find()
            .filter(rows::medication_takes::Column::HouseholdId.eq(app.fixture.household.id))
            .count(&app.fixture.admin)
            .await
            .unwrap(),
        1
    );
    assert_eq!(index_rows(&app, take.id).await.len(), 1);
    assert!(fact_row(&app, take.id).await.is_some());
    assert_eq!(import_effects(&app).await, after);
    let later = taken_at + chrono::Duration::minutes(1);
    let denied = record_take(&app, &token, source_id, &later.to_rfc3339()).await;
    assert_eq!(
        denied, 422,
        "restored history must bound a later live dose under the daily maximum"
    );
    app.close().await;
}

#[tokio::test]
async fn historical_entry_provenance_survives_portable_roundtrip_and_replay() {
    let app = Application::new().await;
    let token = app.token().await;
    let source_id = super::super::schedule_lifecycle::create_schedule(&app, &token).await;
    let source = rows::schedules::Entity::find_by_id(source_id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let mut payload = take_bundle(&source, &id, "2026-01-02T12:00:00Z", "2");
    payload["records"]["medication_takes"][0]["historical_entry"] = json!(true);
    assert_eq!(
        import(&app, &token, &payload, false)
            .await
            .status()
            .as_u16(),
        201
    );
    assert!(take_row(&app, &id).await.unwrap().historical_entry);
    assert_eq!(
        import(&app, &token, &payload, false)
            .await
            .status()
            .as_u16(),
        201
    );
    let exported = super::export_bundle(&app, &token).await;
    let bundle = portable_crypto::decrypt(&exported, PASSPHRASE).unwrap();
    let take = bundle["records"]["medication_takes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == id)
        .unwrap();
    assert_eq!(take["historical_entry"], true);
    app.close().await;
}

async fn dependent(app: &Application, token: &str) -> i64 {
    let child = Application::assert_status(
        app.client
            .post(format!(
                "{}/api/v1/households/{}/people",
                app.origin, app.fixture.household.id
            ))
            .bearer_auth(token)
            .json(&json!({"person":{"name":"Synthetic restore dependent","date_of_birth":"2020-01-01","person_type":"minor","has_capacity":false,"initial_guardian_declaration":true}}))
            .send()
            .await
            .unwrap(),
        201,
    )
    .await;
    child["data"]["id"].as_i64().unwrap()
}

#[tokio::test]
async fn restore_requires_current_person_or_guardian_authority_for_linked_source_history() {
    let app = Application::new().await;
    let token = app.token().await;
    let child = dependent(&app, &token).await;
    let created = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/schedules",
            app.origin, app.fixture.household.id
        ))
        .bearer_auth(&token)
        .json(&json!({"schedule":{"person_id":child.to_string(),"medication_id":app.fixture.medication.id.to_string(),"dose_amount":"2","dose_unit":"tablet","start_date":"2026-01-01","end_date":"2027-01-01","schedule_type":"prn","schedule_config":{},"dose_cycle":"daily"}}))
        .send()
        .await
        .unwrap();
    let source_id = Application::assert_status(created, 201).await["data"]["id"]
        .as_i64()
        .unwrap();
    let source = rows::schedules::Entity::find_by_id(source_id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(source.person_id, child);
    let plan = source.person_schedule_id.clone().unwrap();
    let declaration = current_declaration(&app, child)
        .await
        .expect("dependent creation records the guardian declaration");
    let take_portable_id = uuid::Uuid::new_v4().to_string();
    let payload = take_bundle(
        &source,
        &take_portable_id,
        &(chrono::Utc::now() - chrono::Duration::hours(1)).to_rfc3339(),
        "2",
    );
    let response = import(&app, &token, &payload, false).await;
    assert_eq!(
        response.status().as_u16(),
        201,
        "current guardian must be allowed to restore the subject's history: {}",
        response.text().await.unwrap()
    );
    let take = take_row(&app, &take_portable_id).await.unwrap();
    let fact = fact_row(&app, take.id).await.unwrap();
    assert_eq!(
        fact.guardian_declaration_id,
        Some(declaration),
        "guardian capture records the exact current declaration"
    );
    assert_eq!(index_rows(&app, take.id).await.len(), 1);
    let withdrawn_take = uuid::Uuid::new_v4().to_string();
    let mut pending = take_bundle(
        &source,
        &withdrawn_take,
        &(chrono::Utc::now() - chrono::Duration::minutes(10)).to_rfc3339(),
        "2",
    );
    pending["records"]["locations"] = json!([{
        "portable_id": uuid::Uuid::new_v4().to_string(), "name": "Synthetic private cupboard"
    }]);
    let locations = table_count(&app, "locations").await;
    let envelope = portable_crypto::encrypt(&pending, PASSPHRASE).unwrap();
    let preview =
        Application::assert_status(submit_bundle(&app, &token, &envelope, true).await, 200).await;
    assert_eq!(preview["data"]["errors"], json!([]));
    assert_eq!(preview["data"]["conflicts"], json!([]));
    let withdraw = sea_orm::sea_query::Query::update()
        .table("guardian_declarations")
        .value("withdrawn_at", Expr::expr(Func::cust("clock_timestamp")))
        .value("revision", Expr::col("revision").add(1))
        .and_where(Expr::col("subject_person_id").eq(child))
        .and_where(Expr::col("withdrawn_at").is_null())
        .to_owned();
    app.fixture
        .admin
        .execute_raw(app.fixture.admin.get_database_backend().build(&withdraw))
        .await
        .unwrap();
    for dry in [false, true] {
        let denied = submit_bundle(&app, &token, &envelope, dry).await;
        assert_eq!(denied.status().as_u16(), 403);
        let body = denied.text().await.unwrap();
        for sensitive in [
            &withdrawn_take[..],
            &source.portable_id,
            "Synthetic private cupboard",
        ] {
            assert!(!str::contains(&body, sensitive));
        }
        assert_eq!(table_count(&app, "locations").await, locations);
    }
    assert!(
        take_row(&app, &withdrawn_take).await.is_none(),
        "denied history leaves no take behind"
    );
    assert_eq!(
        facts::Entity::find()
            .filter(facts::Column::SourceScheduleId.eq(source_id))
            .count(&app.fixture.admin)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        administrations::Entity::find()
            .filter(administrations::Column::PersonScheduleId.eq(&plan))
            .count(&app.fixture.admin)
            .await
            .unwrap(),
        1
    );
    app.close().await;
}

#[tokio::test]
async fn restored_history_conflicts_on_altered_facts_and_foreign_references() {
    let app = Application::new().await;
    let token = app.token().await;
    let source_id = super::super::schedule_lifecycle::create_schedule(&app, &token).await;
    let source = rows::schedules::Entity::find_by_id(source_id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let take_portable_id = uuid::Uuid::new_v4().to_string();
    let taken_at = chrono::Utc::now() - chrono::Duration::hours(2);
    let payload = take_bundle(&source, &take_portable_id, &taken_at.to_rfc3339(), "2");
    let response = import(&app, &token, &payload, false).await;
    assert_eq!(
        response.status().as_u16(),
        201,
        "{}",
        response.text().await.unwrap()
    );
    let take = take_row(&app, &take_portable_id).await.unwrap();
    for (field, change, label) in [
        (
            "dose_amount",
            json!("9"),
            "changed dose must conflict with captured history",
        ),
        (
            "taken_at",
            json!((taken_at + chrono::Duration::hours(1)).to_rfc3339()),
            "changed dose time must conflict with captured history",
        ),
        (
            "source_portable_id",
            json!(uuid::Uuid::new_v4().to_string()),
            "foreign source references must not resolve",
        ),
    ] {
        let mut forged = payload.clone();
        forged["records"]["medication_takes"][0][field] = change;
        let response = import(&app, &token, &forged, false).await;
        assert_eq!(
            response.status().as_u16(),
            422,
            "{label}: {}",
            response.text().await.unwrap()
        );
    }
    let mut wrong_kind = payload.clone();
    wrong_kind["records"]["medication_takes"][0]["portable_id"] =
        json!(uuid::Uuid::new_v4().to_string());
    wrong_kind["records"]["medication_takes"][0]["source_type"] = json!("person_medication");
    let response = import(&app, &token, &wrong_kind, false).await;
    assert_eq!(
        response.status().as_u16(),
        422,
        "a schedule portable ID must not resolve as a person_medication source: {}",
        response.text().await.unwrap()
    );
    let unchanged = import(&app, &token, &payload, false).await;
    assert_eq!(unchanged.status().as_u16(), 201);
    assert_eq!(index_rows(&app, take.id).await.len(), 1);
    assert!(fact_row(&app, take.id).await.is_some());
    assert_eq!(
        rows::medication_takes::Entity::find()
            .filter(rows::medication_takes::Column::HouseholdId.eq(app.fixture.household.id))
            .count(&app.fixture.admin)
            .await
            .unwrap(),
        1,
        "forged variants leave no new rows behind"
    );
    app.close().await;
}

async fn current_declaration(app: &Application, subject: i64) -> Option<i64> {
    let scope = HouseholdScope {
        actor: Actor {
            account_id: app.fixture.account.id,
        },
        household_id: app.fixture.household.id,
        request_id: uuid::Uuid::new_v4().to_string(),
    };
    let tenant = access::begin(
        &app.fixture.runtime,
        &scope,
        app.context.config.settings.as_ref(),
    )
    .await
    .unwrap();
    let query = sea_orm::sea_query::Query::select()
        .expr_as(
            Func::cust("med_tracker.sharing_guardian").arg(Expr::val(subject)),
            "declaration_id",
        )
        .to_owned();
    let row = tenant
        .transaction()
        .query_one_raw(tenant.transaction().get_database_backend().build(&query))
        .await
        .unwrap()
        .unwrap();
    let declaration = row.try_get::<Option<i64>>("", "declaration_id").unwrap();
    tenant.rollback().await.unwrap();
    declaration
}

async fn runtime(app: &Application) -> TenantTransaction {
    access::begin(
        &app.fixture.runtime,
        &HouseholdScope {
            actor: Actor {
                account_id: app.fixture.account.id,
            },
            household_id: app.fixture.household.id,
            request_id: uuid::Uuid::new_v4().to_string(),
        },
        app.context.config.settings.as_ref(),
    )
    .await
    .unwrap()
}

/// Evidence minting on an already-linked source additionally requires the
/// transaction-local restore marker the portable import sets, so row-level
/// forgery checks must mark the same take before asserting predicate denials.
async fn restoring(app: &Application, take_id: i64) -> TenantTransaction {
    let scope = runtime(app).await;
    scope
        .transaction()
        .query_one_raw(sea_orm::Statement::from_sql_and_values(
            sea_orm::DbBackend::Postgres,
            "SELECT set_config('med_tracker.restoring_take_id', $1, true)",
            [take_id.to_string().into()],
        ))
        .await
        .unwrap();
    scope
}

async fn rehash(app: &Application, fact: &mut facts::Model) {
    let text =
        |value: Option<String>| sea_orm::sea_query::Expr::val(value).cast_as(Alias::new("text"));
    let number =
        |value: Option<i64>| sea_orm::sea_query::Expr::val(value).cast_as(Alias::new("bigint"));
    let time = |value| {
        sea_orm::sea_query::Expr::expr(Func::cust("to_char").args([
            sea_orm::sea_query::Expr::val(value).cast_as(Alias::new("timestamp")),
            sea_orm::sea_query::Expr::val("YYYY-MM-DD\"T\"HH24:MI:SS.US"),
        ]))
    };
    let values: Vec<SimpleExpr> = vec![
        text(Some("live-adoption-v1".into())),
        text(fact.person_schedule_id.clone()),
        number(Some(fact.source_schedule_id)),
        text(Some(fact.source_portable_id.clone())),
        number(Some(fact.person_id)),
        number(Some(fact.household_id)),
        number(Some(fact.medication_take_id)),
        text(Some(fact.take_portable_id.clone())),
        number(Some(fact.original_version_id)),
        text(fact.client_uuid.clone()),
        time(fact.taken_at),
        sea_orm::sea_query::Expr::val(fact.dose_amount).cast_as(Alias::new("numeric")),
        text(fact.dose_unit.clone()),
        number(fact.taken_from_medication_id),
        number(fact.taken_from_location_id),
        time(fact.take_created_at),
        time(fact.take_updated_at),
    ];
    let encoded = sea_orm::sea_query::Expr::expr(Func::cust("jsonb_build_array").args(values))
        .cast_as(Alias::new("text"));
    let query = sea_orm::sea_query::Query::select()
        .expr_as(
            Func::cust("convert_to").args([encoded, sea_orm::sea_query::Expr::val("UTF8")]),
            Alias::new("bytes"),
        )
        .to_owned();
    let bytes = app
        .fixture
        .admin
        .query_one_raw(app.fixture.admin.get_database_backend().build(&query))
        .await
        .unwrap()
        .unwrap()
        .try_get::<Vec<u8>>("", "bytes")
        .unwrap();
    fact.fact_hash = Sha256::digest(bytes).to_vec();
}

#[tokio::test]
async fn restored_facts_reject_forged_retargered_and_late_receipts() {
    let app = Application::new().await;
    let token = app.token().await;
    let source_id = super::super::schedule_lifecycle::create_schedule(&app, &token).await;
    let source = rows::schedules::Entity::find_by_id(source_id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let plan = source.person_schedule_id.clone().unwrap();
    let take_portable_id = uuid::Uuid::new_v4().to_string();
    let taken_at = chrono::Utc::now() - chrono::Duration::hours(1);
    let payload = take_bundle(&source, &take_portable_id, &taken_at.to_rfc3339(), "2");
    let response = import(&app, &token, &payload, false).await;
    assert_eq!(
        response.status().as_u16(),
        201,
        "{}",
        response.text().await.unwrap()
    );
    let take = take_row(&app, &take_portable_id).await.unwrap();
    let minted = fact_row(&app, take.id).await.unwrap();
    let second = post_take(&app, &token, source_id, &chrono::Utc::now().to_rfc3339()).await;
    assert!(
        fact_row(&app, second.id).await.is_none(),
        "an operationally recorded take carries no restore receipt"
    );
    let original = rows::versions::Entity::find()
        .filter(rows::versions::Column::ItemType.eq("MedicationTake"))
        .filter(rows::versions::Column::ItemId.eq(second.id))
        .filter(rows::versions::Column::Event.eq("create"))
        .order_by_asc(rows::versions::Column::Id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let mut valid = minted.clone();
    valid.medication_take_id = second.id;
    valid.take_portable_id = second.portable_id.clone();
    valid.client_uuid = second.client_uuid;
    valid.original_version_id = original.id;
    valid.taken_at = second.taken_at.unwrap();
    valid.dose_amount = second.dose_amount.unwrap();
    valid.dose_unit = second.dose_unit;
    valid.taken_from_medication_id = second.taken_from_medication_id;
    valid.taken_from_location_id = second.taken_from_location_id;
    valid.take_created_at = second.created_at;
    valid.take_updated_at = second.updated_at;
    rehash(&app, &mut valid).await;
    for change in 0..9 {
        let mut forged = valid.clone();
        match change {
            0 => forged.person_schedule_id = Some(uuid::Uuid::new_v4().to_string()),
            1 => forged.person_id = app.fixture.minor.id,
            2 => forged.household_id = app.fixture.household.id + 1,
            3 => forged.source_schedule_id += 1,
            4 => forged.captured_by_account_id += 1,
            5 => forged.guardian_declaration_id = Some(1),
            6 => forged.dose_amount += Decimal::ONE,
            7 => forged.original_version_id += 1,
            _ => forged.fact_hash = vec![0; 32],
        }
        if change != 8 {
            rehash(&app, &mut forged).await;
        }
        let scope = restoring(&app, second.id).await;
        assert!(
            forged
                .into_active_model()
                .insert(scope.transaction())
                .await
                .is_err(),
            "forged restore receipt variant {change} must fail even with a recomputed hash"
        );
        scope.rollback().await.unwrap();
    }
    let scope = runtime(&app).await;
    assert!(
        valid
            .clone()
            .into_active_model()
            .insert(scope.transaction())
            .await
            .is_err(),
        "a correct receipt bound to the actual current link must not mint without the restore marker"
    );
    scope.rollback().await.unwrap();
    let scope = restoring(&app, second.id).await;
    let control = valid
        .clone()
        .into_active_model()
        .insert(scope.transaction())
        .await;
    assert!(
        control.is_ok(),
        "a correct receipt bound to the actual current link mints under the restore marker: {control:?}"
    );
    scope.rollback().await.unwrap();
    let retargeted = administrations::ActiveModel {
        person_schedule_id: Set(uuid::Uuid::new_v4().to_string()),
        household_id: Set(app.fixture.household.id),
        medication_take_id: Set(take.id),
        taken_at: Set(take.taken_at.unwrap()),
        occurrence_starts_on: Set(None),
        occurrence_position: Set(None),
        ..Default::default()
    };
    let scope = runtime(&app).await;
    assert!(
        retargeted.insert(scope.transaction()).await.is_err(),
        "a real receipt must not retarget a different plan"
    );
    scope.rollback().await.unwrap();
    let replayed = administrations::ActiveModel {
        person_schedule_id: Set(plan),
        household_id: Set(app.fixture.household.id),
        medication_take_id: Set(take.id),
        taken_at: Set(take.taken_at.unwrap()),
        occurrence_starts_on: Set(None),
        occurrence_position: Set(None),
        ..Default::default()
    };
    let scope = runtime(&app).await;
    assert!(
        replayed.insert(scope.transaction()).await.is_err(),
        "a second index row for the same take must not replay"
    );
    scope.rollback().await.unwrap();
    app.close().await;
}
