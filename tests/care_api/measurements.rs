use super::*;
use uuid::Uuid;

fn reading(app: &Application) -> Value {
    json!({"portable_id":Uuid::new_v4(),"person_id":app.fixture.minor.portable_id,
        "kind":"body_weight","observed_at":"2026-10-25T01:30:00+01:00","time_zone":"Europe/London",
        "components":[{"code":"mass","value":"100.50","unit":"[lb_av]"}]})
}
fn endpoint(app: &Application) -> String {
    format!(
        "{}/api/v1/households/{}/measurements",
        app.origin, app.fixture.household.id
    )
}
#[tokio::test]
async fn measurements_identity_versions_and_tombstones() {
    let app = Application::new().await;
    let token = app.token().await;
    let base = endpoint(&app);
    let original = reading(&app);
    let url = format!("{base}/{}", original["portable_id"].as_str().unwrap());
    let post = || {
        app.client
            .post(&base)
            .bearer_auth(&token)
            .json(&json!({"measurement":original}))
            .send()
    };
    let created = post().await.unwrap();
    assert_eq!(created.status().as_u16(), 201);
    let tag = created.headers()["etag"].to_str().unwrap().to_owned();
    let body = created.json::<Value>().await.unwrap();
    assert_eq!(body["data"]["components"], original["components"]);
    let contract = contract::contract();
    contract::assert_value(
        contract,
        &contract["components"]["schemas"]["MeasurementResponse"],
        &body,
        "weight",
    );
    assert_eq!(
        body["data"]["normalised_components"][0]["value"],
        "45.586033185"
    );
    assert_eq!(body["data"]["local_date"], "2026-10-25");
    let mut correction = original.clone();
    let fields = correction.as_object_mut().unwrap();
    fields.remove("portable_id");
    fields.remove("person_id");
    correction["observed_at"] = json!("2026-10-25T01:30:00+00:00");
    correction["components"][0]["value"] = json!("102");
    let edit = || {
        app.client
            .patch(&url)
            .bearer_auth(&token)
            .header("if-match", &tag)
            .json(&json!({"measurement":correction}))
            .send()
    };
    let (left, right) = tokio::join!(edit(), edit());
    let mut responses = [left.unwrap(), right.unwrap()];
    responses.sort_by_key(|r| r.status().as_u16());
    assert_eq!(
        responses.each_ref().map(|r| r.status().as_u16()),
        [200, 412]
    );
    let current = &responses[0].headers()["etag"];
    assert_eq!(post().await.unwrap().status().as_u16(), 200);
    let saved = app
        .client
        .get(&url)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(saved["data"]["components"], correction["components"]);
    let deleted = app
        .client
        .delete(&url)
        .bearer_auth(&token)
        .header("if-match", current)
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status().as_u16(), 204);
    let receipt = post().await.unwrap().json::<Value>().await.unwrap();
    assert_eq!(
        receipt,
        json!({"data":{"portable_id":original["portable_id"]}})
    );
    assert_eq!(
        app.client
            .get(&url)
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        404
    );
    app.close().await;
}

#[tokio::test]
async fn measurements_invalid_input_has_no_effect() {
    let app = Application::new().await;
    let token = app.token().await;
    let base = endpoint(&app);
    for (path, bad) in [
        ("/components/0/value", json!("1e3")),
        ("/components/0/unit", json!("stone")),
        ("/observed_at", json!("2026-07-08T08:32:00Z")),
        (
            "/components",
            json!([{"code":"mass","value":"2","unit":"kg"},{"code":"mass","value":"1","unit":"kg"}]),
        ),
    ] {
        let mut input = reading(&app);
        *input.pointer_mut(path).unwrap() = bad;
        let response = app
            .client
            .post(&base)
            .bearer_auth(&token)
            .json(&json!({"measurement":input}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 422);
    }
    let result = app
        .client
        .get(format!(
            "{base}?person_id={}",
            app.fixture.minor.portable_id
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(result["data"], json!([]));
    app.close().await;
}

#[tokio::test]
async fn measurements_concurrent_transports_and_scoped_cursor() {
    let app = Application::new().await;
    let token = app.token().await;
    let base = endpoint(&app);
    let original = reading(&app);
    let mut attrs = original.clone();
    let id = attrs
        .as_object_mut()
        .unwrap()
        .remove("portable_id")
        .unwrap();
    let post = |value: &Value| {
        app.client
            .post(&base)
            .bearer_auth(&token)
            .json(&json!({"measurement":value}))
            .send()
    };
    let batch=app.client.post(format!("{}/api/v1/households/{}/sync/batches",app.origin,app.fixture.household.id)).bearer_auth(&token)
        .header("idempotency-key","weight-race").json(&json!({"batch":{"operations":[{"resource_type":"measurement","action":"create","id":id,"attributes":attrs}]}})).send();
    let (direct, sync) = tokio::join!(post(&original), batch);
    assert!(matches!(direct.unwrap().status().as_u16(), 200 | 201));
    assert_eq!(sync.unwrap().status().as_u16(), 201);
    let mut changed = original.clone();
    changed["components"][0]["value"] = json!("88");
    assert_eq!(post(&changed).await.unwrap().status().as_u16(), 409);
    let other = reading(&app);
    assert_eq!(post(&other).await.unwrap().status().as_u16(), 201);
    let list = |person: &str, cursor: &str| {
        let query = serde_urlencoded::to_string([
            ("person_id", person),
            ("limit", "1"),
            ("cursor", cursor),
        ])
        .unwrap();
        app.client
            .get(format!("{base}?{query}"))
            .bearer_auth(&token)
            .send()
    };
    let person = &app.fixture.minor.portable_id;
    let first = list(person, "")
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let cursor = first["next_cursor"].as_str().unwrap();
    let second = list(person, cursor)
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_ne!(
        first["data"][0]["portable_id"],
        second["data"][0]["portable_id"]
    );
    assert!(second["next_cursor"].is_null());
    assert_eq!(
        list(&app.fixture.adult.portable_id, cursor)
            .await
            .unwrap()
            .status()
            .as_u16(),
        422
    );
    app.close().await;
}

#[tokio::test]
async fn measurements_read_only_access_and_edit_delete_race() {
    use med_tracker::models::identity::better_auth::IdentityService;
    let app = Application::new().await;
    let token = app.token().await;
    let base = endpoint(&app);
    let mut input = reading(&app);
    let created = app
        .client
        .post(&base)
        .bearer_auth(&token)
        .json(&json!({"measurement":input}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status().as_u16(), 201);
    let etag = &created.headers()["etag"];
    let url = format!("{base}/{}", input["portable_id"].as_str().unwrap());
    let service = app.context.shared_store.get::<IdentityService>().unwrap();
    let reader = service
        .api_keys()
        .unwrap()
        .create(
            &app.fixture.account.id.to_string(),
            better_auth::server_api::CreateKeyOptions {
                config_id: Some("medtracker-personal".into()),
                name: Some("Weight history reader".into()),
                expires_in: Some(86400.0),
                metadata: Some(json!({"households":[app.fixture.household.id]})),
                permissions: Some(std::collections::HashMap::from([(
                    "medtracker".into(),
                    vec!["care:read".into()],
                )])),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        app.client
            .get(&url)
            .bearer_auth(&reader.key)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        200
    );
    input.as_object_mut().unwrap().remove("portable_id");
    input.as_object_mut().unwrap().remove("person_id");
    input["components"][0]["value"] = json!("101.25");
    let update = |key: &str| {
        app.client
            .patch(&url)
            .bearer_auth(key)
            .header("if-match", etag)
            .json(&json!({"measurement":input}))
            .send()
    };
    let delete = |key: &str| {
        app.client
            .delete(&url)
            .bearer_auth(key)
            .header("if-match", etag)
            .send()
    };
    assert_eq!(update(&reader.key).await.unwrap().status().as_u16(), 403);
    assert_eq!(delete(&reader.key).await.unwrap().status().as_u16(), 403);
    let (edited, deleted) = tokio::join!(update(&token), delete(&token));
    let pair = (
        edited.unwrap().status().as_u16(),
        deleted.unwrap().status().as_u16(),
    );
    assert!(matches!(pair, (200, 412) | (404 | 412, 204)), "{pair:?}");
    app.close().await;
}
