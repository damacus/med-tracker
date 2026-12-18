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

fn trends(
    app: &Application,
    token: &str,
    person: &str,
    period: &str,
    display: &str,
) -> reqwest::RequestBuilder {
    let query = serde_urlencoded::to_string([
        ("person_id", person),
        ("kind", "body_weight"),
        ("from", "2020-10-26"),
        ("until", "2020-11-03"),
        ("period", period),
        ("display", display),
    ])
    .unwrap();
    app.client
        .get(format!(
            "{}/api/v1/households/{}/measurement_trends?{query}",
            app.origin, app.fixture.household.id
        ))
        .bearer_auth(token)
}

async fn record_trend_reading(
    app: &Application,
    token: &str,
    observed_at: &str,
    value: &str,
    unit: &str,
) -> (String, reqwest::header::HeaderValue) {
    let mut input = reading(app);
    input["observed_at"] = json!(observed_at);
    input["components"][0]["value"] = json!(value);
    input["components"][0]["unit"] = json!(unit);
    input["note"] = json!("synthetic private note");
    let base = endpoint(app);
    let url = format!("{base}/{}", input["portable_id"].as_str().unwrap());
    let created = app
        .client
        .post(base)
        .bearer_auth(token)
        .json(&json!({"measurement": input}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status().as_u16(), 201);
    (url, created.headers()["etag"].clone())
}

#[tokio::test]
async fn measurement_trends_use_stored_days_and_rolling_lookback() {
    let app = Application::new().await;
    let token = app.token().await;
    record_trend_reading(&app, &token, "2020-10-25T00:30:00+01:00", "200", "[lb_av]").await;
    record_trend_reading(&app, &token, "2020-10-25T01:30:00+00:00", "80", "kg").await;
    let (reading, etag) =
        record_trend_reading(&app, &token, "2020-10-26T08:00:00Z", "100", "kg").await;

    let person = &app.fixture.minor.portable_id;
    let rolling = || trends(&app, &token, person, "rolling_7d", "readings_and_average").send();
    let result = rolling().await.unwrap();
    assert_eq!(result.status().as_u16(), 200);
    let body: Value = result.json().await.unwrap();
    let data = &body["data"];
    assert_eq!(data["unit"], "kg");
    assert_eq!(data["readings"].as_array().unwrap().len(), 1);
    assert_eq!(data["points"][0]["start_date"], "2020-10-20");
    assert_eq!(data["points"][0]["end_date"], "2020-10-26");
    assert_eq!(data["points"][0]["recorded_days"], 2);
    assert_eq!(data["points"][0]["possible_days"], 7);
    let average = data["points"][0]["average"]
        .as_str()
        .unwrap()
        .parse::<sea_orm::prelude::Decimal>()
        .unwrap();
    assert_eq!(average, sea_orm::prelude::Decimal::new(926_796_185, 7));
    assert_eq!(data["points"][6]["recorded_days"], 1);
    assert_eq!(data["points"][7]["recorded_days"], 0);
    assert!(data["points"][7]["average"].is_null());

    let deleted = app
        .client
        .delete(reading)
        .bearer_auth(&token)
        .header("if-match", etag)
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status().as_u16(), 204);
    let updated: Value = rolling().await.unwrap().json().await.unwrap();
    assert_eq!(updated["data"]["points"][0]["recorded_days"], 1);
    assert!(updated["data"]["points"][6]["average"].is_null());
    let hidden = trends(&app, &token, person, "rolling_7d", "direction_only")
        .send()
        .await
        .unwrap();
    let hidden = Application::assert_status(hidden, 200).await;
    for point in hidden["data"]["points"].as_array().unwrap() {
        assert_eq!(point.get("direction"), Some(&Value::Null));
        assert_eq!(point.get("position"), Some(&Value::Null));
    }
    app.close().await;
}

#[tokio::test]
async fn measurement_trends_hide_quantities_and_reject_another_households_person() {
    use med_tracker::models::{
        _entities::{household_memberships, people},
        identity::better_auth::IdentityService,
    };
    use sea_orm::sea_query::Expr;

    let app = Application::new().await;
    let token = app.token().await;
    let person = &app.fixture.minor.portable_id;
    let (first, _) =
        record_trend_reading(&app, &token, "2020-10-26T08:00:00Z", "82.413768", "kg").await;
    let (second, second_tag) =
        record_trend_reading(&app, &token, "2020-11-02T08:00:00Z", "81.720294", "kg").await;
    let mut other_reading = reading(&app);
    other_reading["person_id"] = json!(app.fixture.adult.portable_id);
    other_reading["observed_at"] = json!("2020-10-26T08:00:00Z");
    other_reading["components"][0]["value"] = json!("312.76354");
    let other = app
        .client
        .post(endpoint(&app))
        .bearer_auth(&token)
        .json(&json!({"measurement": other_reading}))
        .send()
        .await
        .unwrap();
    assert_eq!(other.status().as_u16(), 201);

    let averages = trends(&app, &token, person, "calendar_week", "average_only")
        .send()
        .await
        .unwrap();
    assert_eq!(averages.status().as_u16(), 200);
    let body: Value = averages.json().await.unwrap();
    assert!(body["data"].get("readings").is_none());
    let points = body["data"]["points"].as_array().unwrap();
    assert_eq!(points.len(), 2);
    assert_eq!(points[0]["start_date"], "2020-10-26");
    assert_eq!(points[0]["end_date"], "2020-11-01");
    assert_eq!(points[0]["average"], "82.413768");
    assert_eq!(points[1]["start_date"], "2020-11-02");
    assert_eq!(points[1]["recorded_days"], 1);

    let service = app.context.shared_store.get::<IdentityService>().unwrap();
    let reader = service
        .api_keys()
        .unwrap()
        .create(
            &app.fixture.account.id.to_string(),
            better_auth::server_api::CreateKeyOptions {
                config_id: Some("medtracker-personal".into()),
                name: Some("Synthetic trend reader".into()),
                expires_in: Some(86_400.0),
                metadata: Some(json!({"households": [app.fixture.household.id]})),
                permissions: Some(std::collections::HashMap::from([(
                    "medtracker".into(),
                    vec!["care:read".into()],
                )])),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let direction =
        |person: &str| trends(&app, &reader.key, person, "calendar_week", "direction_only");
    let hidden = direction(person).send().await.unwrap();
    assert_eq!(hidden.status().as_u16(), 200);
    assert_eq!(hidden.headers()["cache-control"], "no-store");
    let payload = hidden.text().await.unwrap();
    for hidden_value in [
        "82.413768",
        "81.720294",
        "\"kg\"",
        "synthetic private note",
        first.rsplit('/').next().unwrap(),
        second.rsplit('/').next().unwrap(),
    ] {
        assert!(!payload.contains(hidden_value));
    }
    let body: Value = serde_json::from_str(&payload).unwrap();
    let data = &body["data"];
    let contract = contract::contract();
    contract::assert_value(
        contract,
        &contract["components"]["schemas"]["MeasurementTrendDirectionOnly"],
        data,
        "direction-only trend",
    );
    assert_eq!(data["points"][1]["direction"], "down");

    let corrected = app
        .client
        .patch(second)
        .bearer_auth(&token)
        .header("if-match", second_tag)
        .json(&json!({"measurement": {
            "observed_at": "2020-11-02T08:00:00Z",
            "time_zone": "Europe/London",
            "kind": "body_weight",
            "components": [{"code": "mass", "value": "11.222222", "unit": "kg"}]
        }}))
        .send()
        .await
        .unwrap();
    assert_eq!(corrected.status().as_u16(), 200);
    let changed = Application::assert_status(direction(person).send().await.unwrap(), 200).await;
    assert_eq!(body, changed);

    let foreign = super::scenario::Scenario::new().await;
    let foreign_person = people::Entity::find_by_id(foreign.account.person_id)
        .one(&foreign.admin)
        .await
        .unwrap()
        .unwrap();
    let rejected = direction(&foreign_person.portable_id).send().await.unwrap();
    let error = Application::assert_status(rejected, 404).await;
    assert!(error.get("data").is_none());
    foreign.close().await;

    household_memberships::Entity::update_many()
        .col_expr(
            household_memberships::Column::RevokedAt,
            Expr::val(Some(chrono::Utc::now().naive_utc())),
        )
        .filter(household_memberships::Column::Id.eq(app.fixture.minor_membership.id))
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    let withdrawn = direction(person).send().await.unwrap();
    let error = Application::assert_status(withdrawn, 404).await;
    assert!(error.get("data").is_none());
    app.close().await;
}

#[tokio::test]
async fn measurement_trends_update_the_reference_average_after_correction() {
    use sea_orm::prelude::Decimal;

    let app = Application::new().await;
    let token = app.token().await;
    let person = &app.fixture.minor.portable_id;
    let (first, first_tag) =
        record_trend_reading(&app, &token, "2020-10-26T09:00:00Z", "82.6", "kg").await;
    for (day, value) in [
        ("27", "82.3"),
        ("28", "82.8"),
        ("29", "82.4"),
        ("30", "82.5"),
        ("31", "82.2"),
    ] {
        record_trend_reading(
            &app,
            &token,
            &format!("2020-10-{day}T09:00:00Z"),
            value,
            "kg",
        )
        .await;
    }
    record_trend_reading(&app, &token, "2020-11-01T09:00:00Z", "82.7", "kg").await;
    record_trend_reading(&app, &token, "2020-11-02T09:00:00Z", "82.4", "kg").await;
    let projection = || trends(&app, &token, person, "rolling_7d", "average_only").send();
    let average = |body: &Value, point: usize| {
        body["data"]["points"][point]["average"]
            .as_str()
            .unwrap()
            .parse::<Decimal>()
            .unwrap()
            .round_dp(2)
    };
    let body = Application::assert_status(projection().await.unwrap(), 200).await;
    assert_eq!(average(&body, 6), Decimal::new(8250, 2));
    assert_eq!(average(&body, 7), Decimal::new(8247, 2));
    let corrected = app
        .client
        .patch(first)
        .bearer_auth(&token)
        .header("if-match", first_tag)
        .json(&json!({"measurement": {
            "observed_at": "2020-10-26T09:00:00Z",
            "time_zone": "Europe/London",
            "kind": "body_weight",
            "components": [{"code": "mass", "value": "82.4", "unit": "kg"}]
        }}))
        .send()
        .await
        .unwrap();
    assert_eq!(corrected.status().as_u16(), 200);
    let body = Application::assert_status(projection().await.unwrap(), 200).await;
    assert_eq!(average(&body, 6), Decimal::new(8247, 2));
    app.close().await;
}

#[tokio::test]
async fn measurement_trends_reject_invalid_ranges_and_projections() {
    let app = Application::new().await;
    let token = app.token().await;
    for (from, until, display) in [
        ("2020-11-03", "2020-11-03", "average_only"),
        ("2020-11-04", "2020-11-03", "average_only"),
        ("2018-01-01", "2020-11-03", "average_only"),
        ("2020-11-02", "2020-11-03", "invalid"),
    ] {
        let query = serde_urlencoded::to_string([
            ("person_id", app.fixture.minor.portable_id.as_str()),
            ("kind", "body_weight"),
            ("from", from),
            ("until", until),
            ("period", "rolling_7d"),
            ("display", display),
        ])
        .unwrap();
        let rejected = app
            .client
            .get(format!(
                "{}/api/v1/households/{}/measurement_trends?{query}",
                app.origin, app.fixture.household.id
            ))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        let error = Application::assert_status(rejected, 422).await;
        assert!(error.get("data").is_none());
    }
    app.close().await;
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

#[tokio::test]
async fn measurements_record_standalone_temperature() {
    let app = Application::new().await;
    let token = app.token().await;
    let base = endpoint(&app);
    let mut observation = reading(&app);
    observation["kind"] = json!("temperature");
    observation["components"] = json!([{"code":"temperature","value":"37.2","unit":"Cel"}]);
    let response = app
        .client
        .post(&base)
        .bearer_auth(&token)
        .json(&json!({"measurement":observation}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 201);
    let saved = response.json::<Value>().await.unwrap();
    assert_eq!(saved["data"]["kind"], observation["kind"]);
    assert_eq!(saved["data"]["components"], observation["components"]);
    assert_eq!(saved["data"]["time_zone"], observation["time_zone"]);
    assert_eq!(saved["data"]["local_date"], "2026-10-25");
    app.close().await;
}
#[tokio::test]
async fn measurements_correct_blood_pressure_as_one_reading() {
    let app = Application::new().await;
    let token = app.token().await;
    let base = endpoint(&app);
    let mut observation = reading(&app);
    observation["kind"] = json!("blood_pressure");
    observation["context"] = json!({"arm":"left","posture":"seated"});
    observation["components"] = json!([
        {"code":"systolic","value":"118","unit":"mm[Hg]"}
    ]);
    let post = |measurement: &Value| {
        app.client
            .post(&base)
            .bearer_auth(&token)
            .json(&json!({"measurement":measurement}))
            .send()
    };
    assert_eq!(post(&observation).await.unwrap().status().as_u16(), 422);

    observation["components"] = json!([
        {"code":"systolic","value":"118","unit":"mm[Hg]"},
        {"code":"diastolic","value":"76","unit":"mm[Hg]"},
        {"code":"pulse","value":"63","unit":"/min"}
    ]);
    let created = post(&observation).await.unwrap();
    let tag = created.headers().get("etag").cloned();
    let saved = Application::assert_status(created, 201).await;
    let tag = tag.unwrap();
    let id = observation["portable_id"].as_str().unwrap();
    assert_eq!(saved["data"]["portable_id"], id);
    assert_eq!(saved["data"]["components"], observation["components"]);
    assert_eq!(saved["data"]["context"], observation["context"]);

    let edit = |measurement: &Value, etag: &reqwest::header::HeaderValue| {
        app.client
            .patch(format!("{base}/{id}"))
            .bearer_auth(&token)
            .header("if-match", etag)
            .json(&json!({"measurement":measurement}))
            .send()
    };
    let mut corrected = observation.clone();
    corrected.as_object_mut().unwrap().remove("portable_id");
    corrected.as_object_mut().unwrap().remove("person_id");
    corrected.as_object_mut().unwrap().remove("context");
    corrected["components"] = json!([
        {"code":"systolic","value":"119","unit":"mm[Hg]"},
        {"code":"diastolic","value":"78","unit":"mm[Hg]"}
    ]);
    let response = edit(&corrected, &tag).await.unwrap();
    let updated_tag = response.headers()["etag"].clone();
    let updated = Application::assert_status(response, 200).await;
    assert_eq!(updated["data"]["portable_id"], id);
    assert_eq!(updated["data"]["components"], corrected["components"]);
    assert_eq!(updated["data"]["context"], json!({}));
    assert_eq!(updated["data"]["created_by"], saved["data"]["created_by"]);
    assert_eq!(updated["data"]["version"], 2);
    assert_eq!(edit(&corrected, &tag).await.unwrap().status().as_u16(), 412);

    let mut temperature = corrected.clone();
    temperature["kind"] = json!("temperature");
    temperature["components"] = json!([{"code":"temperature","value":"37.2","unit":"Cel"}]);
    let refused = edit(&temperature, &updated_tag).await.unwrap();
    assert_eq!(refused.status().as_u16(), 422);
    let current = app
        .client
        .get(format!("{base}/{id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(current.headers()["etag"], updated_tag);
    let current = Application::assert_status(current, 200).await;
    assert_eq!(current["data"], updated["data"]);

    let person = &app.fixture.minor.portable_id;
    let list = |kind: &str| {
        app.client
            .get(format!("{base}?person_id={person}{kind}"))
            .bearer_auth(&token)
            .send()
    };
    let weights = Application::assert_status(list("").await.unwrap(), 200).await;
    assert_eq!(weights["data"], json!([]));
    let readings =
        Application::assert_status(list("&kind=blood_pressure").await.unwrap(), 200).await;
    assert_eq!(readings["data"], json!([updated["data"]]));

    let deleted = app
        .client
        .delete(format!("{base}/{id}"))
        .bearer_auth(&token)
        .header("if-match", updated["data"]["etag"].as_str().unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status().as_u16(), 204);
    assert_eq!(post(&observation).await.unwrap().status().as_u16(), 200);
    let readings =
        Application::assert_status(list("&kind=blood_pressure").await.unwrap(), 200).await;
    assert_eq!(readings["data"], json!([]));
    app.close().await;
}
#[tokio::test]
async fn measurements_vitals_are_absent_from_the_personal_weight_timeline() {
    let app = Application::new().await;
    let token = app.token().await;
    let base = endpoint(&app);
    let person = &app.fixture.adult;
    let cookie = super::platform::fixture_session(&app, app.fixture.account.id).await;
    let mut weight = reading(&app);
    weight["person_id"] = json!(person.portable_id);
    let mut temperature = weight.clone();
    temperature["portable_id"] = json!(Uuid::new_v4());
    temperature["kind"] = json!("temperature");
    temperature["components"] = json!([{"code":"temperature","value":"36.9","unit":"Cel"}]);

    for data in [&weight, &temperature] {
        let response = app
            .client
            .post(&base)
            .bearer_auth(&token)
            .json(&json!({"measurement":data}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 201);
    }
    let profile = format!("{}/profile/care-history/{}", app.origin, person.id);
    let timeline = app
        .client
        .get(format!(
            "{profile}/timeline?from=2026-10-25&to=2026-10-25&kind=measurements"
        ))
        .header(reqwest::header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(timeline.status().as_u16(), 200);
    let page = timeline.text().await.unwrap();
    assert!(page.contains(weight["portable_id"].as_str().unwrap()));
    assert!(!page.contains(temperature["portable_id"].as_str().unwrap()));

    let history = app
        .client
        .get(format!("{profile}/measurements?kind=temperature"))
        .header(reqwest::header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    let history = Application::assert_status(history, 200).await;
    assert_eq!(
        history["data"][0]["portable_id"],
        temperature["portable_id"]
    );
    app.close().await;
}
#[tokio::test]
async fn measurements_sync_vitals_requires_client_opt_in() {
    let app = Application::new().await;
    let token = app.token().await;
    let base = endpoint(&app);
    let sync = format!(
        "{}/api/v1/households/{}/sync",
        app.origin, app.fixture.household.id
    );
    let get = |path: &str| {
        app.client
            .get(format!("{sync}/{path}"))
            .bearer_auth(&token)
            .send()
    };

    let before = Application::assert_status(
        get("snapshot?measurements=true&measurement_catalogue=true")
            .await
            .unwrap(),
        200,
    )
    .await;
    let cursor = before["data"]["cursor"].as_str().unwrap();

    let mut observed = reading(&app);
    observed["kind"] = json!("temperature");
    observed["components"] = json!([{"code":"temperature","value":"99.1","unit":"[degF]"}]);
    observed["note"] = json!("fictional note");
    let id = observed["portable_id"].as_str().unwrap();
    let request = app
        .client
        .post(&base)
        .bearer_auth(&token)
        .json(&json!({"measurement":observed}))
        .send()
        .await
        .unwrap();
    let created = Application::assert_status(request, 201).await;
    assert_eq!(
        created["data"]["normalised_components"][0]["value"],
        "37.27777778"
    );

    let old =
        Application::assert_status(get("snapshot?measurements=true").await.unwrap(), 200).await;
    assert_eq!(old["data"]["records"]["measurements"], json!([]));

    let current = Application::assert_status(
        get("snapshot?measurements=true&measurement_catalogue=true")
            .await
            .unwrap(),
        200,
    )
    .await;
    assert_eq!(
        current["data"]["records"]["measurements"],
        json!([created["data"]])
    );

    let changes = |measurement_catalogue: bool| {
        let query = serde_urlencoded::to_string([
            ("cursor", cursor),
            ("measurements", "true"),
            (
                "measurement_catalogue",
                if measurement_catalogue {
                    "true"
                } else {
                    "false"
                },
            ),
        ])
        .unwrap();
        app.client
            .get(format!("{sync}/changes?{query}"))
            .bearer_auth(&token)
            .send()
    };
    let old = Application::assert_status(changes(false).await.unwrap(), 200).await;
    assert!(
        old["data"]["changes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["record_portable_id"] != id)
    );
    let current = Application::assert_status(changes(true).await.unwrap(), 200).await;
    let row = current["data"]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["record_portable_id"] == id)
        .unwrap();
    assert_eq!(row["record_type"], "Measurement");
    assert_eq!(
        row["metadata"],
        json!({"person_portable_id":app.fixture.minor.portable_id})
    );
    assert!(row.get("record").is_none_or(Value::is_null));

    let deleted = app
        .client
        .delete(format!("{base}/{id}"))
        .bearer_auth(&token)
        .header("if-match", created["data"]["etag"].as_str().unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status().as_u16(), 204);
    let old = Application::assert_status(changes(false).await.unwrap(), 200).await;
    assert!(
        old["data"]["tombstones"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["record_portable_id"] != id)
    );
    let current = Application::assert_status(changes(true).await.unwrap(), 200).await;
    let tombstone = current["data"]["tombstones"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["record_portable_id"] == id)
        .unwrap();
    assert_eq!(tombstone["record_type"], "Measurement");
    assert_eq!(
        tombstone["metadata"],
        json!({"person_portable_id":app.fixture.minor.portable_id})
    );
    app.close().await;
}
#[tokio::test]
async fn measurements_validate_the_observation_date_in_its_named_zone() {
    use chrono::{Days, TimeZone, Utc};

    let app = Application::new().await;
    let token = app.token().await;
    let base = endpoint(&app);
    let now = Utc::now();
    for zone in [chrono_tz::Pacific::Kiritimati, chrono_tz::Etc::GMTPlus12] {
        let today = now.with_timezone(&zone).date_naive();
        for (days, status) in [(0, 201), (1, 422)] {
            let day = today.checked_add_days(Days::new(days)).unwrap();
            let observed_at = zone
                .from_local_datetime(&day.and_hms_opt(23, 59, 59).unwrap())
                .single()
                .unwrap();
            let mut input = reading(&app);
            input["kind"] = json!("temperature");
            input["components"] = json!([{"code":"temperature","value":"37.3","unit":"Cel"}]);
            input["observed_at"] = json!(observed_at.to_rfc3339());
            input["time_zone"] = json!(zone.name());
            let response = app
                .client
                .post(&base)
                .bearer_auth(&token)
                .json(&json!({"measurement":input}))
                .send()
                .await
                .unwrap();
            assert_eq!(response.status().as_u16(), status);
            if status == 201 {
                let saved = response.json::<Value>().await.unwrap();
                assert_eq!(saved["data"]["local_date"], day.to_string());
                assert_eq!(saved["data"]["observed_at"], observed_at.to_rfc3339());
                assert_eq!(saved["data"]["time_zone"], zone.name());
            }
        }
    }
    app.close().await;
}

#[tokio::test]
async fn measurements_record_complete_manual_catalogue() {
    let app = Application::new().await;
    let token = app.token().await;
    let base = endpoint(&app);
    let cases = [
        (
            "height",
            json!([{"code":"height","value":"5","unit":"[ft_i]"},{"code":"inches","value":"9.5","unit":"[in_i]"}]),
            Value::Null,
            json!({"code":"height","value":"176.53","unit":"cm"}),
        ),
        (
            "body_weight",
            json!([{"code":"mass","value":"10","unit":"[stone_av]"},{"code":"pounds","value":"2.5","unit":"[lb_av]"}]),
            Value::Null,
            json!({"code":"mass","value":"64.636912725","unit":"kg"}),
        ),
        (
            "pulse",
            json!([{"code":"pulse","value":"67","unit":"/min"}]),
            json!({"activity":"resting"}),
            json!({"code":"pulse","value":"67","unit":"/min"}),
        ),
        (
            "oxygen_saturation",
            json!([{"code":"oxygen_saturation","value":"98","unit":"%"}]),
            Value::Null,
            json!({"code":"oxygen_saturation","value":"98","unit":"%"}),
        ),
        (
            "blood_glucose",
            json!([{"code":"blood_glucose","value":"90.078","unit":"mg/dL"}]),
            json!({"meal_context":"before_meal"}),
            json!({"code":"blood_glucose","value":"5","unit":"mmol/L"}),
        ),
        (
            "pain",
            json!([{"code":"pain","value":"0","unit":"1"}]),
            json!({"body_location":"Lower back"}),
            json!({"code":"pain","value":"0","unit":"1"}),
        ),
        (
            "body_measurement",
            json!([{"code":"circumference","value":"12.5","unit":"[in_i]"}]),
            json!({"body_location":"upper_arm","side":"left"}),
            json!({"code":"circumference","value":"31.75","unit":"cm"}),
        ),
    ];
    for (kind, components, context, normalised) in cases {
        let mut input = reading(&app);
        input["kind"] = json!(kind);
        input["components"] = components.clone();
        input["context"] = context.clone();
        let response = app
            .client
            .post(&base)
            .bearer_auth(&token)
            .json(&json!({"measurement":input}))
            .send()
            .await
            .unwrap();
        let created = Application::assert_status(response, 201).await;
        assert_eq!(created["data"]["components"], components);
        assert_eq!(
            created["data"]["normalised_components"],
            json!([normalised])
        );
        if !context.is_null() {
            assert_eq!(created["data"]["context"], context);
        }
        let id = input["portable_id"].as_str().unwrap();
        let url = format!("{base}/{id}");
        let full = app
            .client
            .get(format!("{url}?measurement_catalogue=true"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(
            Application::assert_status(full, 200).await["data"],
            created["data"]
        );
        if kind == "body_weight" {
            let legacy = app
                .client
                .get(&url)
                .bearer_auth(&token)
                .send()
                .await
                .unwrap();
            let legacy = Application::assert_status(legacy, 200).await;
            assert_eq!(
                legacy["data"]["components"],
                json!([{"code":"mass","value":"142.5","unit":"[lb_av]"}])
            );
            assert_eq!(legacy["data"]["etag"], created["data"]["etag"]);
        }
    }
    app.close().await;
}

#[tokio::test]
async fn measurements_reject_invalid_catalogue_components_and_context() {
    let app = Application::new().await;
    let token = app.token().await;
    let base = endpoint(&app);
    let cases = [
        (
            "height",
            json!([{"code":"height","value":"5","unit":"[ft_i]"},{"code":"inches","value":"12","unit":"[in_i]"}]),
            Value::Null,
        ),
        (
            "body_weight",
            json!([{"code":"mass","value":"2.5","unit":"[stone_av]"},{"code":"pounds","value":"3","unit":"[lb_av]"}]),
            Value::Null,
        ),
        (
            "pulse",
            json!([{"code":"pulse","value":"65","unit":"/min"}]),
            json!({"meal_context":"fasting"}),
        ),
        (
            "oxygen_saturation",
            json!([{"code":"oxygen_saturation","value":"100.1","unit":"%"}]),
            Value::Null,
        ),
        (
            "blood_glucose",
            json!([{"code":"blood_glucose","value":"5.8","unit":"cm"}]),
            Value::Null,
        ),
        (
            "pain",
            json!([{"code":"pain","value":"-1","unit":"1"}]),
            Value::Null,
        ),
        (
            "pain",
            json!([{"code":"pain","value":"11","unit":"1"}]),
            Value::Null,
        ),
        (
            "body_measurement",
            json!([{"code":"circumference","value":"61","unit":"cm"}]),
            json!({"side":"right"}),
        ),
        (
            "temperature",
            json!([{"code":"temperature","value":"37","unit":"Cel"}]),
            json!({"site":"ear","body_location":"arm"}),
        ),
    ];
    for (kind, components, context) in cases {
        let mut input = reading(&app);
        input["kind"] = json!(kind);
        input["components"] = components;
        input["context"] = context;
        let response = app
            .client
            .post(&base)
            .bearer_auth(&token)
            .json(&json!({"measurement":input}))
            .send()
            .await
            .unwrap();
        Application::assert_status(response, 422).await;
    }
    app.close().await;
}

#[tokio::test]
async fn measurements_snapshot_keeps_legacy_compound_weight_compatible() {
    let app = Application::new().await;
    let token = app.token().await;
    let base = endpoint(&app);
    let sync = format!(
        "{}/api/v1/households/{}/sync/snapshot?measurements=true",
        app.origin, app.fixture.household.id
    );
    let query = |catalogue: bool| {
        app.client
            .get(format!("{sync}&measurement_catalogue={catalogue}"))
            .bearer_auth(&token)
            .send()
    };
    let mut input = reading(&app);
    input["components"] = json!([
        {"code":"mass","value":"10","unit":"[stone_av]"},
        {"code":"pounds","value":"2.5","unit":"[lb_av]"}
    ]);
    let response = app
        .client
        .post(&base)
        .bearer_auth(&token)
        .json(&json!({"measurement":input}))
        .send()
        .await
        .unwrap();
    let created = Application::assert_status(response, 201).await;
    let current = Application::assert_status(query(true).await.unwrap(), 200).await;
    assert_eq!(
        current["data"]["capabilities"]["time_zone"],
        app.fixture.household.timezone
    );
    assert_eq!(
        current["data"]["records"]["measurements"],
        json!([created["data"]])
    );

    let legacy = Application::assert_status(query(false).await.unwrap(), 200).await;
    let mut projected = created["data"].clone();
    projected["components"] = json!([{"code":"mass","value":"142.5","unit":"[lb_av]"}]);
    assert_eq!(
        legacy["data"]["records"]["measurements"],
        json!([projected])
    );
    app.close().await;
}
