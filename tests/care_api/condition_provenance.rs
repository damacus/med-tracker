use super::*;

#[tokio::test]
async fn condition_provenance_is_independent_of_certainty_and_activity() {
    let app = Application::new().await;
    let token = app.token().await;
    let household = app.fixture.household.id;
    let url = format!("{}/api/v1/households/{household}/conditions", app.origin);
    for certainty in ["suspected", "reported", "confirmed"] {
        for status in ["active", "in_remission", "resolved", "ruled_out"] {
            let created = app
                .client
                .post(&url)
                .bearer_auth(&token)
                .json(&json!({"condition": {
                    "person_id": app.fixture.adult.id.to_string(),
                    "title": format!("Synthetic condition {certainty} {status}"),
                    "activity_status": status,
                    "certainty": certainty,
                    "provenance": "carer_reported",
                    "diagnostic_source": "unknown"
                }}))
                .send()
                .await
                .unwrap();
            let created = Application::assert_status(created, 201).await;
            let id = created["data"]["id"].as_i64().unwrap();
            let read = app
                .client
                .get(format!("{url}/{id}"))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap();
            let read = Application::assert_status(read, 200).await;
            for data in [&created["data"], &read["data"]] {
                assert_eq!(data["id"], id);
                assert_eq!(data["certainty"], certainty);
                assert_eq!(data["activity_status"], status);
                assert_eq!(data["provenance"], "carer_reported");
                assert_eq!(data["diagnostic_source"], "unknown");
            }
        }
    }
    app.close().await;
}

#[tokio::test]
async fn condition_provenance_distinguishes_unknown_diagnosis_source_from_unrecorded_details() {
    let app = Application::new().await;
    let token = app.token().await;
    let household = app.fixture.household.id;
    let url = format!("{}/api/v1/households/{household}/conditions", app.origin);
    let mut condition = json!({
        "person_id": app.fixture.adult.id.to_string(),
        "title": "Migraine",
        "activity_status": "active",
        "certainty": "confirmed",
        "provenance": "carer_reported"
    });
    let legacy = app
        .client
        .post(&url)
        .bearer_auth(&token)
        .json(&json!({"condition": condition}))
        .send()
        .await
        .unwrap();
    let legacy = Application::assert_status(legacy, 201).await;
    for field in ["diagnostic_source", "consulted_on", "service_type"] {
        assert!(legacy["data"].get(field).is_none(), "{field}");
    }

    condition["title"] = json!("Asthma");
    condition["diagnostic_source"] = json!("unknown");
    let created = app
        .client
        .post(&url)
        .bearer_auth(&token)
        .json(&json!({"condition": condition}))
        .send()
        .await
        .unwrap();
    let created = Application::assert_status(created, 201).await;
    let id = created["data"]["id"].as_i64().unwrap();
    let read = app
        .client
        .get(format!("{url}/{id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let tag = read.headers()["etag"].clone();
    let read = Application::assert_status(read, 200).await;
    for data in [&created["data"], &read["data"]] {
        assert_eq!(data["certainty"], "confirmed");
        assert_eq!(data["provenance"], "carer_reported");
        assert_eq!(data["diagnostic_source"], "unknown");
        for field in [
            "consulted_on",
            "service_type",
            "started_on",
            "ended_on",
            "clinician_name",
            "practice_name",
        ] {
            assert!(data[field].is_null(), "{field}");
        }
    }

    let audit = versions::Entity::find()
        .filter(versions::Column::HouseholdId.eq(household))
        .filter(versions::Column::ItemType.eq("Condition"))
        .filter(versions::Column::ItemId.eq(id))
        .filter(versions::Column::Event.eq("create"))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(audit.actor_membership_id, Some(app.fixture.membership.id));
    assert_eq!(audit.whodunnit, Some(app.fixture.account.id.to_string()));
    let changes: Value = serde_json::from_str(&audit.object_changes.unwrap()).unwrap();
    assert_eq!(changes["diagnostic_source"], json!([null, "unknown"]));
    let foreign = app.fixture.seed_foreign_household(0).await;
    let denied = app
        .client
        .patch(format!(
            "{}/api/v1/households/{}/conditions/{id}",
            app.origin, foreign.id
        ))
        .bearer_auth(&token)
        .header("if-match", tag.clone())
        .json(&json!({"condition": {"service_type": "Forbidden"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status().as_u16(), 403);
    let removed = app
        .client
        .delete(format!("{url}/{id}"))
        .bearer_auth(&token)
        .header("if-match", tag)
        .send()
        .await
        .unwrap();
    assert_eq!(removed.status().as_u16(), 204);
    let missing = app
        .client
        .get(format!("{url}/{id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status().as_u16(), 404);
    app.close().await;
}

#[tokio::test]
async fn condition_provenance_correction_preserves_dates_and_rejects_stale_edits() {
    let app = Application::new().await;
    let token = app.token().await;
    let household = app.fixture.household.id;
    let url = format!("{}/api/v1/households/{household}/conditions", app.origin);
    let created = app
        .client
        .post(&url)
        .bearer_auth(&token)
        .json(&json!({
            "condition": {
                "person_id": app.fixture.adult.id.to_string(),
                "title": "Migraine",
                "activity_status": "resolved",
                "certainty": "confirmed",
                "provenance": "patient_reported",
                "started_on": "2024-01-01",
                "ended_on": "2024-01-09",
                "diagnostic_source": "consultation",
                "consulted_on": "2024-02-01",
                "service_type": "Neurology",
                "practice_name": "Harbour Clinic",
                "clinician_name": "Dr Patel"
            }
        }))
        .send()
        .await
        .unwrap();
    let original = created.headers().get("etag").cloned();
    let created = Application::assert_status(created, 201).await;
    let original = original.unwrap();
    let id = created["data"]["id"].as_i64().unwrap();
    let patch = |tag: &reqwest::header::HeaderValue, fields: Value| {
        app.client
            .patch(format!("{url}/{id}"))
            .bearer_auth(&token)
            .header("if-match", tag)
            .json(&json!({"condition": fields}))
            .send()
    };
    let changed = patch(&original, json!({"consulted_on": "2024-02-02"}))
        .await
        .unwrap();
    let revision = changed.headers()["etag"].clone();
    assert_ne!(original, revision);
    let changed = Application::assert_status(changed, 200).await;
    assert_eq!(changed["data"]["consulted_on"], "2024-02-02");
    assert_eq!(changed["data"]["service_type"], "Neurology");
    let stale = patch(&original, json!({"service_type": "Stale"}))
        .await
        .unwrap();
    Application::assert_status(stale, 409).await;
    let cleared = patch(&revision, json!({"service_type": null}))
        .await
        .unwrap();
    let cleared = Application::assert_status(cleared, 200).await;
    let data = &cleared["data"];
    assert!(data["service_type"].is_null());
    assert_eq!(data["consulted_on"], "2024-02-02");
    assert_eq!(data["started_on"], "2024-01-01");
    assert_eq!(data["ended_on"], "2024-01-09");
    assert_eq!(data["clinician_name"], "Dr Patel");
    assert_eq!(data["practice_name"], "Harbour Clinic");
    assert_eq!(data["provenance"], "patient_reported");
    assert_eq!(data["diagnostic_source"], "consultation");
    let versions = versions::Entity::find()
        .filter(versions::Column::HouseholdId.eq(household))
        .filter(versions::Column::ItemType.eq("Condition"))
        .filter(versions::Column::ItemId.eq(id))
        .all(&app.fixture.admin)
        .await
        .unwrap();
    assert_eq!(versions.len(), 3);
    app.close().await;
}
