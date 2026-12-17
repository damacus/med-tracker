use super::*;
use med_tracker::models::_entities::{notification_deliveries, notification_events};
use sea_orm::PaginatorTrait;

#[tokio::test]
async fn private_referral_records_evidence_without_inventing_a_date() {
    let app = Application::new().await;
    let token = app.token().await;
    let events = notification_events::Entity::find()
        .filter(notification_events::Column::PersonId.eq(app.fixture.account.person_id));
    let deliveries = notification_deliveries::Entity::find()
        .filter(notification_deliveries::Column::AccountId.eq(app.fixture.account.id));
    let event_count = events.clone().count(&app.fixture.admin).await.unwrap();
    let delivery_count = deliveries.clone().count(&app.fixture.admin).await.unwrap();
    let endpoint = format!("{}/api/v1/auth/referrals", app.origin);
    let response = app
        .client
        .post(&endpoint)
        .bearer_auth(&token)
        .json(&json!({
            "title": "Fictional MRI",
            "evidence": {
                "status": "planned",
                "source": "Personal recollection",
                "event_date": "2020-03",
                "expected_window": "About twelve weeks",
                "private_notes": "Ask for a copy at my next visit"
            }
        }))
        .send()
        .await
        .unwrap();
    let created = Application::assert_status(response, 201).await;
    let data = &created["data"];
    let id = data["id"].as_str().unwrap();
    assert_eq!(data["status"], "planned");
    assert_eq!(data["evidence"].as_array().unwrap().len(), 1);
    let entry = &data["evidence"][0];
    assert_eq!(entry["event_date"], "2020-03");
    assert_eq!(entry["expected_window"], "About twelve weeks");
    assert_eq!(
        entry["recorded_by"]["name"],
        json!(app.fixture.account.name)
    );
    assert!(entry["recorded_at"].as_str().is_some());

    let response = app
        .client
        .get(format!("{endpoint}/{id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert_eq!(Application::assert_status(response, 200).await, created);
    assert_eq!(events.count(&app.fixture.admin).await.unwrap(), event_count);
    assert_eq!(
        deliveries.count(&app.fixture.admin).await.unwrap(),
        delivery_count
    );
    app.close().await;
}

#[tokio::test]
async fn private_referral_history_keeps_backdated_and_corrected_evidence() {
    let app = Application::new().await;
    let token = app.token().await;
    let collection = format!("{}/api/v1/auth/referrals", app.origin);
    let create = |event_date| {
        app.client
            .post(&collection)
            .bearer_auth(&token)
            .json(&json!({
                "title": "Fictional physiotherapy",
                "evidence": {"status": "sent", "source": "Phone call", "event_date": event_date}
            }))
    };
    let invalid = Application::assert_status(create("2026").send().await.unwrap(), 422).await;
    assert!(invalid["error"]["details"]["event_date"].is_array());
    let created = Application::assert_status(create("2026-09-15").send().await.unwrap(), 201).await;
    let id = created["data"]["id"].as_str().unwrap();
    let detail = format!("{collection}/{id}");
    let update = |kind, evidence: Value| {
        app.client
            .post(format!("{detail}/evidence"))
            .bearer_auth(&token)
            .json(&json!({"kind": kind, "evidence": evidence}))
    };
    let historical = Application::assert_status(
        update(
            "historical",
            json!({"status": "discussed", "source": "Personal recollection", "event_date": "2026-08"}),
        )
        .send()
        .await
        .unwrap(),
        201,
    )
    .await;
    assert_eq!(historical["data"]["status"], "sent");
    assert_eq!(historical["data"]["evidence"][0]["status"], "discussed");
    let corrected = Application::assert_status(
        update(
            "correction",
            json!({"status": "planned", "source": "Fictional practice confirmed it was still pending"}),
        )
        .send()
        .await
        .unwrap(),
        201,
    )
    .await;
    assert_eq!(corrected["data"]["status"], "planned");
    assert_eq!(corrected["data"]["evidence"][1]["status"], "sent");
    assert_eq!(corrected["data"]["evidence"][2]["event_date"], Value::Null);

    let closed = Application::assert_status(
        update(
            "current",
            json!({"status": "closed", "source": "Letter", "closure_reason": "other", "closure_wording": "Pathway replaced"}),
        )
        .send()
        .await
        .unwrap(),
        201,
    )
    .await;
    assert_eq!(closed["data"]["status"], "closed");
    assert_eq!(
        closed["data"]["evidence"][3]["closure_wording"],
        "Pathway replaced"
    );
    for (section, count) in [("waiting", 0), ("history", 1)] {
        let response = app
            .client
            .get(format!("{collection}?section={section}"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        let list = Application::assert_status(response, 200).await;
        assert_eq!(list["data"].as_array().unwrap().len(), count);
    }
    Application::assert_status(app.client.get(detail).send().await.unwrap(), 401).await;
    app.close().await;
}
