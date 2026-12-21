use super::*;
use med_tracker::models::{_entities::api_tombstones, care::portable_crypto};

#[tokio::test]
async fn care_action_snapshot_rejects_spoofing_and_preserves_original_on_correction() {
    let app = Application::new().await;
    let token = app.token().await;
    let path = journal_episode(&app, app.fixture.adult.id, &token).await;
    let event_id = path.rsplit('/').next().unwrap();
    let collection = format!(
        "{}/api/v1/households/{}/health_events/{event_id}/entries",
        app.origin, app.fixture.household.id
    );
    let post = |kind: &str, choice: Value| {
        app.client
            .post(&collection)
            .bearer_auth(&token)
            .json(&json!({
                "health_event_entry": {
                    "entry_kind": kind, "occurred_on": "2026-06-19",
                    "care_action": choice, "body": "Initial words"
                }
            }))
            .send()
    };
    for (kind, choice) in [
        ("care_contact", json!(["self_care", "neutral.en.v1"])),
        (
            "note",
            json!({"code": "pharmacy_advice", "catalogue": "neutral.en.v1"}),
        ),
        (
            "care_contact",
            json!({"code": "nhs_111", "catalogue": "uk.en.v1"}),
        ),
        (
            "care_contact",
            json!({"code": "self_care", "catalogue": "neutral.en.v1", "display": "Forged"}),
        ),
    ] {
        Application::assert_status(post(kind, choice).await.unwrap(), 422).await;
    }
    let created = post(
        "care_contact",
        json!({"code": "self_care", "catalogue": "neutral.en.v1"}),
    )
    .await
    .unwrap();
    let original = created.headers().get("etag").cloned();
    let created = Application::assert_status(created, 201).await;
    let id = created["data"]["id"].as_i64().unwrap();
    let portable_id = created["data"]["portable_id"].as_str().unwrap();
    let original = original.unwrap();
    let patch = |tag: &reqwest::header::HeaderValue, fields: Value| {
        app.client
            .patch(format!("{collection}/{id}"))
            .bearer_auth(&token)
            .header("if-match", tag)
            .json(&json!({"health_event_entry": fields}))
            .send()
    };
    let corrected = patch(&original, json!({"body":"Corrected words"}))
        .await
        .unwrap();
    let revision = corrected.headers()["etag"].clone();
    let correction = Application::assert_status(corrected, 200).await;
    assert!(correction["data"].get("care_action").is_none());
    Application::assert_status(
        patch(&original, json!({"care_action":null})).await.unwrap(),
        409,
    )
    .await;
    Application::assert_status(
        patch(&revision, json!({"entry_kind":"note"}))
            .await
            .unwrap(),
        422,
    )
    .await;
    let replaced = patch(
        &revision,
        json!({"care_action":{"code":"pharmacy_advice","catalogue":"neutral.en.v1"}}),
    )
    .await
    .unwrap();
    let latest = replaced.headers()["etag"].clone();
    Application::assert_status(replaced, 200).await;
    assert_ne!(revision, latest);
    let base = format!(
        "{}/api/v1/households/{}",
        app.origin, app.fixture.household.id
    );
    let snapshot = || {
        app.client
            .get(format!(
                "{base}/sync/snapshot?include_details=true&include_care_actions=true"
            ))
            .bearer_auth(&token)
            .send()
    };
    let active = Application::assert_status(snapshot().await.unwrap(), 200).await;
    let records = &active["data"]["records"]["health_event_entries"];
    assert!(!records.to_string().contains("Self-care"));
    assert!(!records.to_string().contains("Initial words"));
    assert_eq!(records[0]["care_action"]["display"], "Pharmacy advice");
    let deleted = app
        .client
        .delete(format!("{collection}/{id}"))
        .bearer_auth(&token)
        .header("if-match", latest)
        .send()
        .await
        .unwrap();
    Application::assert_status(deleted, 200).await;
    let removed = Application::assert_status(snapshot().await.unwrap(), 200).await;
    assert_eq!(
        removed["data"]["records"]["health_event_entries"],
        json!([])
    );
    let tombstone = api_tombstones::Entity::find()
        .filter(api_tombstones::Column::HouseholdId.eq(app.fixture.household.id))
        .filter(api_tombstones::Column::RecordPortableId.eq(portable_id))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        tombstone.metadata,
        json!({"record_type":"HealthEventEntry","record_id":id,"portable_id":portable_id,"person_portable_id":created["data"]["person_portable_id"]})
    );
    let passphrase = "Synthetic care action test passphrase";
    let submitted = app
        .client
        .post(format!("{base}/portable_export?version=5"))
        .bearer_auth(&token)
        .header("x-medtracker-portable-passphrase", passphrase)
        .send()
        .await
        .unwrap();
    let download = portable_export::complete_export(&app, &token, submitted).await;
    let envelope = Application::assert_status(download, 200).await;
    let payload = portable_crypto::decrypt(&envelope["data"], passphrase).unwrap();
    assert_eq!(payload["records"]["health_event_entries"], json!([]));
    assert!(!payload.to_string().contains("Pharmacy advice"));
    let audit = versions::Entity::find()
        .filter(versions::Column::HouseholdId.eq(app.fixture.household.id))
        .filter(versions::Column::ItemType.eq("HealthEventEntry"))
        .filter(versions::Column::ItemId.eq(id))
        .all(&app.fixture.admin)
        .await
        .unwrap();
    assert_eq!(audit.len(), 4);
    for row in audit.iter().filter(|row| row.event != "create") {
        let before: Value = serde_json::from_str(row.object.as_deref().unwrap()).unwrap();
        let code = if row.event == "destroy" {
            "pharmacy_advice"
        } else {
            "self_care"
        };
        assert_eq!(before["care_action"]["code"], code);
        assert_eq!(row.actor_membership_id, Some(app.fixture.membership.id));
    }
    app.close().await;
}

#[tokio::test]
async fn care_action_snapshot_preserves_patient_words_and_legacy_entry_shape() {
    let app = Application::new().await;
    let token = app.token().await;
    let events = format!(
        "{}/api/v1/households/{}/health_events",
        app.origin, app.fixture.household.id
    );
    let episode = app
        .client
        .post(&events)
        .bearer_auth(&token)
        .json(&json!({"health_event": {
            "person_id": app.fixture.adult.id.to_string(),
            "event_kind": "illness",
            "title": "Synthetic episode",
            "started_on": "2026-06-19"
        }}))
        .send()
        .await
        .unwrap();
    assert_eq!(episode.status().as_u16(), 201);
    let id = episode.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();
    let event = format!("{events}/{id}");
    let created = app
        .client
        .post(format!("{event}/entries"))
        .bearer_auth(&token)
        .json(&json!({"health_event_entry": {
            "entry_kind": "care_contact",
            "occurred_on": "2026-06-19",
            "care_action": {"code": "self_care", "catalogue": "neutral.en.v1"},
            "action_taken": "Rested at home",
            "body": "Felt better later",
            "tags": ["evening"]
        }}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        created.status().as_u16(),
        201,
        "{}",
        created.text().await.unwrap()
    );
    let read = |suffix: &str| {
        app.client
            .get(format!("{event}?include_entries=true{suffix}"))
            .bearer_auth(&token)
            .send()
    };
    let direct = app
        .client
        .get(format!("{event}/entries"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let direct = Application::assert_status(direct, 200).await;
    assert_eq!(direct["data"][0]["action_taken"], "Rested at home");
    assert!(direct["data"][0].get("care_action").is_none());
    let notes = read("").await.unwrap().error_for_status().unwrap();
    assert!(
        notes.json::<Value>().await.unwrap()["data"]
            .get("entries")
            .is_none()
    );
    let legacy = read("&include_details=true")
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let revision = legacy.headers()["etag"].clone();
    let legacy = legacy.json::<Value>().await.unwrap();
    let entry = &legacy["data"]["entries"][0];
    let fields = [
        "action_taken",
        "body",
        "clinician_name",
        "contact_kind",
        "created_at",
        "entry_kind",
        "health_event_id",
        "health_event_portable_id",
        "id",
        "measurement_kind",
        "measurement_source",
        "measurement_unit",
        "measurement_value",
        "occurred_on",
        "occurred_time",
        "person_id",
        "person_portable_id",
        "portable_id",
        "practice_name",
        "recorded_by_membership_id",
        "severity",
        "source",
        "tags",
        "time_zone",
        "title",
        "updated_at",
    ];
    assert_eq!(
        entry
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>(),
        fields.into_iter().collect(),
    );
    assert_eq!(entry["action_taken"], "Rested at home");
    assert_eq!(entry["body"], "Felt better later");
    assert_eq!(entry["tags"], json!(["evening"]));
    assert_eq!(entry.get("occurred_time"), Some(&Value::Null));
    assert_eq!(legacy["data"].get("ended_on"), Some(&Value::Null));

    let current = read("&include_details=true&include_care_actions=true")
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(current.headers()["etag"], revision);
    let mut current = current.json::<Value>().await.unwrap();
    let action = current["data"]["entries"][0]
        .as_object_mut()
        .unwrap()
        .remove("care_action");
    assert_eq!(
        action,
        Some(json!({"jurisdiction": "neutral", "code": "self_care", "display": "Self-care"}))
    );
    assert_eq!(current["data"], legacy["data"]);
    let closed = app
        .client
        .post(format!("{event}/close"))
        .bearer_auth(&token)
        .header("if-match", revision)
        .json(&json!({"health_event":{"ended_on":"2026-06-20"}}))
        .send()
        .await
        .unwrap();
    let closed = Application::assert_status(closed, 200).await;
    assert_eq!(
        closed["data"]["entries"][0]["action_taken"],
        "Rested at home"
    );
    assert!(closed["data"]["entries"][0].get("care_action").is_none());
    app.close().await;
}
