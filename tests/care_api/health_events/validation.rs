use super::*;

#[tokio::test]
async fn journal_entries_validate_the_selected_kind_on_create_and_correction() {
    let app = Application::new().await;
    let token = app.token().await;
    let path = journal_episode(&app, app.fixture.adult.id, &token).await;
    let event_id = path.rsplit('/').next().unwrap();
    let collection = format!(
        "{}/api/v1/households/{}/health_events/{event_id}/entries",
        app.origin, app.fixture.household.id
    );

    for entry in [
        json!({"entry_kind":"note","occurred_on":"2026-06-19","body":"Note","contact_kind":"gp_visit"}),
        json!({"entry_kind":"observation","occurred_on":"2026-06-19","body":"Observed","measurement_kind":"Temperature"}),
        json!({"entry_kind":"care_contact","occurred_on":"2026-06-19","body":"Called","contact_kind":"email"}),
    ] {
        let response = app
            .client
            .post(&collection)
            .bearer_auth(&token)
            .json(&json!({"health_event_entry":entry}))
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status().as_u16(),
            422,
            "{}",
            response.text().await.unwrap()
        );
    }

    let response = app.client.post(&collection).bearer_auth(&token)
        .json(&json!({"health_event_entry":{"entry_kind":"care_contact","occurred_on":"2026-06-19","clinician_name":"Dr Patel"}}))
        .send().await.unwrap();
    assert_eq!(response.status().as_u16(), 201);
    let etag = response.headers()["etag"].clone();
    let entry: Value = response.json().await.unwrap();
    assert_eq!(entry["data"]["contact_kind"], Value::Null);
    let entry_url = format!("{collection}/{}", entry["data"]["id"].as_i64().unwrap());
    let invalid = app
        .client
        .patch(&entry_url)
        .bearer_auth(&token)
        .header("if-match", &etag)
        .json(&json!({"health_event_entry":{"entry_kind":"note","body":"Now a note"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status().as_u16(), 422);
    let valid = app.client.patch(&entry_url).bearer_auth(&token).header("if-match", &etag)
        .json(&json!({"health_event_entry":{"entry_kind":"note","body":"Now a note","clinician_name":null}}))
        .send().await.unwrap();
    assert_eq!(valid.status().as_u16(), 200);
    let parent_url = collection.strip_suffix("/entries").unwrap();
    let parent_etag = app
        .client
        .get(parent_url)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .headers()["etag"]
        .clone();
    for date in ["2026-06-16", "2099-01-01"] {
        let rejected = app.client.post(&collection).bearer_auth(&token)
            .json(&json!({"health_event_entry":{"entry_kind":"note","occurred_on":date,"body":"Outside episode"}}))
            .send().await.unwrap();
        assert_eq!(rejected.status().as_u16(), 422);
    }
    let correction_etag = valid.headers()["etag"].clone();
    let closed = app
        .client
        .post(format!("{parent_url}/close"))
        .bearer_auth(&token)
        .header("if-match", parent_etag)
        .json(&json!({"health_event":{"ended_on":"2026-06-20"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(closed.status().as_u16(), 200);
    let rejected = app.client.post(&collection).bearer_auth(&token)
        .json(&json!({"health_event_entry":{"entry_kind":"note","occurred_on":"2026-06-20","body":"New entry after closure"}}))
        .send().await.unwrap();
    assert_eq!(rejected.status().as_u16(), 409);
    for (date, status) in [
        ("2026-06-16", 422),
        ("2026-06-21", 422),
        ("2026-06-20", 200),
    ] {
        let corrected = app
            .client
            .patch(&entry_url)
            .bearer_auth(&token)
            .header("if-match", &correction_etag)
            .json(&json!({"health_event_entry":{"occurred_on":date}}))
            .send()
            .await
            .unwrap();
        assert_eq!(corrected.status().as_u16(), status);
    }
    app.close().await;
}

#[tokio::test]
async fn health_episode_search_folds_greek_sigma_in_journal_entries() {
    let app = Application::new().await;
    let token = app.token().await;
    let path = journal_episode(&app, app.fixture.adult.id, &token).await;
    let event_id = path.rsplit('/').next().unwrap();
    let collection = format!(
        "{}/api/v1/households/{}/health_events",
        app.origin, app.fixture.household.id
    );
    let body = "Επικοινωνία με τον γιατρό. Τελικός.";
    let entry = app.client.post(format!("{collection}/{event_id}/entries"))
        .bearer_auth(&token)
        .json(&json!({"health_event_entry":{"entry_kind":"note","occurred_on":"2026-06-20","body":body}}))
        .send().await.unwrap();
    assert_eq!(entry.status().as_u16(), 201);
    let reply = app
        .client
        .get(&collection)
        .bearer_auth(&token)
        .query(&[("q", "ΤΕΛΙΚΌΣ"), ("include_entries", "true")])
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let events = reply["data"].as_array().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["entries"][0]["body"], body);
    app.close().await;
}
