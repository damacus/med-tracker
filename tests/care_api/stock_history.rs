use super::*;
use med_tracker::models::{care::medications::stock_removals, errors::OperationError};
use tracing::instrument::WithSubscriber;

fn endpoint(app: &Application, household: i64, medication: i64) -> String {
    format!(
        "{}/api/v1/households/{household}/medications/{medication}/stock_removals",
        app.origin
    )
}

fn stored(id: &str) -> Value {
    json!({
        "quantity": "2", "reason": "dropped", "note": "", "submission_id": id,
        "previous_quantity": "2.00", "remaining_quantity": "0", "unit": "tablet"
    })
}

fn event(app: &Application, object: Option<String>) -> versions::ActiveModel {
    versions::ActiveModel {
        item_type: Set("MedicationStockRemoval".into()),
        item_id: Set(app.fixture.medication.id),
        household_id: Set(Some(app.fixture.household.id)),
        event: Set("stock_removal".into()),
        object: Set(object),
        actor_membership_id: Set(None),
        audit_context: Set(json!({})),
        created_at: Set(Some(chrono::Utc::now().naive_utc())),
        ..Default::default()
    }
}

async fn unavailable(response: reqwest::Response, id: &str) {
    assert_eq!(response.status().as_u16(), 503);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"]["code"], "service_unavailable");
    assert!(body.get("data").is_none());
    assert!(!body.to_string().contains(id));
    assert!(!body.to_string().contains("PRIVATE"));
}

#[tokio::test]
async fn stock_removal_rejects_positional_arrays_in_history_and_replay() {
    let app = Application::new().await;
    let token = app.token().await;
    let url = endpoint(&app, app.fixture.household.id, app.fixture.medication.id);
    let id = uuid::Uuid::new_v4().to_string();
    let array = json!(["2", "dropped", "", id, null, "10", "8", "tablet"]);
    let saved = event(&app, Some(array.to_string()))
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let list = app
        .client
        .get(&url)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let mut damaged = saved.into_active_model();
    damaged.object = Set(Some(json!([uuid::Uuid::new_v4()]).to_string()));
    damaged.update(&app.fixture.admin).await.unwrap();
    let request = json!({"stock_removal":{"quantity":"2","reason":"dropped","submission_id":id}});
    let replay = app
        .client
        .post(&url)
        .bearer_auth(&token)
        .json(&request)
        .send()
        .await
        .unwrap();
    let supply = app.fixture.effect().await.1;
    app.close().await;
    assert_eq!(
        (
            list.status().as_u16(),
            replay.status().as_u16(),
            supply.as_str()
        ),
        (503, 503, "10.00")
    );
}

#[tokio::test]
async fn stock_removal_corrupt_history_rejects_reads_and_replays_without_writes() {
    let app = Application::new().await;
    let token = app.token().await;
    let household = app.fixture.household.id;
    let medication = app.fixture.medication.id;
    let url = endpoint(&app, household, medication);
    let id = uuid::Uuid::new_v4().to_string();
    let request = json!({"stock_removal":{"quantity":"2","reason":"dropped","submission_id":id}});
    let saved = event(&app, None).insert(&app.fixture.admin).await.unwrap();
    let mut cases = vec![
        None,
        Some(r#"{"note":"PRIVATE malformed""#.into()),
        Some(format!(
            r#"{{"submission_id":"{id}","submission_id":"{}"}}"#,
            uuid::Uuid::new_v4()
        )),
    ];
    for (field, value) in [
        ("quantity", json!(2)),
        ("quantity", json!("0")),
        ("quantity", json!("2e0")),
        ("reason", json!("PRIVATE reason")),
        ("previous_quantity", json!("-1")),
        ("remaining_quantity", json!("1")),
        ("unit", json!(null)),
        ("unit", json!("PRIVATE unsupported unit")),
        ("note", json!({"PRIVATE":"credentials"})),
        ("dosage_id", json!("invalid")),
        ("submission_id", json!("PRIVATE id")),
    ] {
        let mut object = stored(&id);
        object[field] = value;
        cases.push(Some(object.to_string()));
    }
    for field in [
        "quantity",
        "submission_id",
        "remaining_quantity",
        "unit",
        "reason",
    ] {
        let mut object = stored(&id);
        object.as_object_mut().unwrap().remove(field);
        cases.push(Some(object.to_string()));
    }
    for object in cases {
        let mut update = saved.clone().into_active_model();
        update.object = Set(object);
        let expected = update.update(&app.fixture.admin).await.unwrap();
        unavailable(
            app.client
                .get(&url)
                .bearer_auth(&token)
                .send()
                .await
                .unwrap(),
            &id,
        )
        .await;
        unavailable(
            app.client
                .post(&url)
                .bearer_auth(&token)
                .json(&request)
                .send()
                .await
                .unwrap(),
            &id,
        )
        .await;
        assert_eq!(app.fixture.effect().await.1, "10.00");
        let actual = versions::Entity::find()
            .filter(versions::Column::HouseholdId.eq(household))
            .filter(versions::Column::ItemId.eq(medication))
            .filter(versions::Column::ItemType.eq("MedicationStockRemoval"))
            .all(&app.fixture.admin)
            .await
            .unwrap();
        assert_eq!(actual, [expected]);
    }
    app.close().await;
}

#[tokio::test]
async fn stock_removal_history_corruption_is_scoped_and_logs_only_the_failure() {
    let app = Application::new().await;
    let token = app.token().await;
    let medication = app.fixture.medication.id;
    let household = app.fixture.household.id;
    let foreign = app.fixture.seed_foreign_household(0).await;
    let id = uuid::Uuid::new_v4().to_string();
    let mut object = stored(&id);
    object["note"] = json!("PRIVATE clinical note");
    object["credential"] = json!("PRIVATE secret");
    object["remaining_quantity"] = json!("PRIVATE quantity");
    event(&app, Some(object.to_string()))
        .insert(&app.fixture.admin)
        .await
        .unwrap();

    let scope = forecast_scope(&app);
    let tenant = begin(&app.fixture.runtime, &scope, None).await.unwrap();
    let capture = crate::request_trace_capture::Captured::default();
    let result = stock_removals::history(&tenant, &medication.to_string(), 1, 20)
        .with_subscriber(capture.clone())
        .await;
    tenant.rollback().await.unwrap();
    assert!(matches!(result, Err(OperationError::Unavailable)));
    let logs = capture.events().join("\n");
    assert!(logs.contains("corrupt_stock_removal"));
    for secret in ["PRIVATE", "dropped", "tablet", &id, &token] {
        assert!(!logs.contains(secret));
    }

    let denied = app
        .client
        .get(endpoint(&app, foreign.id, medication))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status().as_u16(), 403);
    let url = endpoint(&app, household, medication);
    let request = json!({"stock_removal":{"quantity":"2","reason":"dropped","submission_id":uuid::Uuid::new_v4()}});
    let fresh = app
        .client
        .post(&url)
        .bearer_auth(&token)
        .json(&request)
        .send()
        .await
        .unwrap();
    Application::assert_status(fresh, 201).await;
    let page = app
        .client
        .get(format!("{url}?per_page=1"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let body = Application::assert_status(page, 200).await;
    assert_eq!(body["meta"]["total_count"], 2);
    unavailable(
        app.client
            .get(&url)
            .bearer_auth(&token)
            .send()
            .await
            .unwrap(),
        &id,
    )
    .await;
    app.close().await;
}

#[tokio::test]
async fn stock_removal_replay_finds_older_identity_past_unreadable_events() {
    let app = Application::new().await;
    let token = app.token().await;
    let household = app.fixture.household.id;
    let url = endpoint(&app, household, app.fixture.medication.id);
    let id = uuid::Uuid::new_v4().to_string();
    let legacy = event(&app, Some(stored(&id).to_string()))
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let list = app
        .client
        .get(&url)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let history = Application::assert_status(list, 200).await;
    let row = &history["data"][0];
    assert_eq!(row["id"], legacy.id.to_string());
    assert_eq!(row["remaining_quantity"], "0");
    assert_eq!(row["previous_quantity"], "2.00");
    assert_eq!(row["note"], "");
    assert_eq!(row["dosage_id"], Value::Null);
    assert_eq!(row["actor_membership_id"], Value::Null);

    versions::Entity::insert_many((0..101).map(|_| event(&app, Some("{".into()))))
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    let mut request =
        json!({"stock_removal":{"quantity":"2","reason":"dropped","submission_id":id}});
    let replay = app
        .client
        .post(&url)
        .bearer_auth(&token)
        .json(&request)
        .send()
        .await
        .unwrap();
    assert_eq!(Application::assert_status(replay, 201).await["data"], *row);
    request["stock_removal"]["submission_id"] = json!(uuid::Uuid::new_v4());
    unavailable(
        app.client
            .post(&url)
            .bearer_auth(&token)
            .json(&request)
            .send()
            .await
            .unwrap(),
        &id,
    )
    .await;
    assert_eq!(app.fixture.effect().await.1, "10.00");
    let other = app
        .fixture
        .medication("Other", sea_orm::prelude::Decimal::TEN)
        .await;
    let fresh = app
        .client
        .post(endpoint(&app, household, other.id))
        .bearer_auth(&token)
        .json(&request)
        .send()
        .await
        .unwrap();
    Application::assert_status(fresh, 201).await;
    app.close().await;
}
