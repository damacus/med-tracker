use super::*;
use crate::fixtures::browser::GUARDIAN_SESSION_TOKEN;
use med_tracker::models::_entities::{locations, medications, person_medications, versions};
use sea_orm::PaginatorTrait;

async fn create_prn_sources(journey: &Journey) -> (i64, i64) {
    let now = chrono::Utc::now().naive_utc();
    let location = locations::ActiveModel {
        household_id: Set(72001),
        name: Set("Synthetic travel cabinet".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&journey.admin)
    .await
    .unwrap();
    let selected = medications::ActiveModel {
        household_id: Set(72001),
        location_id: Set(location.id),
        name: Set(Some("Synthetic equivalent tablets".into())),
        friendly_name: Set(Some("Original travel stock".into())),
        dmd_system: Set(Some("https://dmd.nhs.uk".into())),
        dmd_concept_class: Set(Some("VMP".into())),
        dmd_code: Set(Some("synthetic-sharing-product".into())),
        dose_amount: Set(Some(2.0)),
        dose_unit: Set(Some("tablet".into())),
        current_supply: Set(Some(Decimal::new(10, 0))),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&journey.admin)
    .await
    .unwrap();
    let mut source = None;
    for (position, medication_id) in [(1, 80001), (2, selected.id)] {
        let assignment = person_medications::ActiveModel {
            household_id: Set(72001),
            person_id: Set(73003),
            medication_id: Set(medication_id),
            administration_kind: Set(1),
            dose_amount: Set(Some(Decimal::new(2, 0))),
            dose_unit: Set(Some("tablet".into())),
            position: Set(position),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(&journey.admin)
        .await
        .unwrap();
        if medication_id == 80001 {
            source = Some(assignment.id);
        }
    }
    (source.unwrap(), selected.id)
}

async fn rename(journey: &Journey, stock: i64, label: &str) {
    medications::ActiveModel {
        id: Set(stock),
        friendly_name: Set(Some(label.into())),
        name: Set(Some(format!("Generic {label}"))),
        updated_at: Set(chrono::Utc::now().naive_utc()),
        ..Default::default()
    }
    .update(&journey.admin)
    .await
    .unwrap();
}

async fn post(client: &reqwest::Client, url: &str, body: Value) -> reqwest::Response {
    let response = client
        .post(url)
        .bearer_auth(GUARDIAN_SESSION_TOKEN)
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::CREATED);
    response
}

async fn episode(client: &reqwest::Client, base: &str) -> String {
    let event = post(
        client,
        &format!("{base}/health_events"),
        json!({"health_event":{
            "person_id":"73003", "event_kind":"illness",
            "title":"Synthetic dose history", "started_on":"2026-01-07"
        }}),
    )
    .await
    .json::<Value>()
    .await
    .unwrap();
    let id = event["data"]["id"].as_i64().unwrap();
    format!("{base}/health_events/{id}/dose_links")
}

async fn link(client: &reqwest::Client, url: &str, take: i64) -> reqwest::Response {
    post(
        client,
        url,
        json!({"health_event_dose_link":{"medication_take_id":take.to_string()}}),
    )
    .await
}

async fn assert_preserved(journey: &Journey, take: &medication_takes::Model, stock: i64) {
    let current = medication_takes::Entity::find_by_id(take.id)
        .filter(medication_takes::Column::HouseholdId.eq(72001))
        .one(&journey.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&current, take);
    for (id, expected) in [(stock, 825), (80001, 1000)] {
        let medicine = medications::Entity::find_by_id(id)
            .filter(medications::Column::HouseholdId.eq(72001))
            .one(&journey.admin)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(medicine.current_supply, Some(Decimal::new(expected, 2)));
    }
    let writes = versions::Entity::find()
        .filter(versions::Column::HouseholdId.eq(72001))
        .filter(versions::Column::ItemType.eq("MedicationTake"))
        .filter(versions::Column::ItemId.eq(take.id))
        .count(&journey.admin)
        .await
        .unwrap();
    assert_eq!(writes, 1);
}

async fn report_doses(client: &reqwest::Client, base: &str) -> Value {
    let response = client
        .get(format!(
            "{base}/reports/health_history?person_id=73003&start_date={START}&end_date={END}"
        ))
        .bearer_auth(GUARDIAN_SESSION_TOKEN)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    response["data"]["chronology"][0]["linked_doses"].clone()
}

async fn chronology(journey: &Journey) -> String {
    let text = download_history_text(journey).await;
    assert!(!text.contains("medicationadministrationsappendix"));
    text.split_once("syntheticdosehistory")
        .unwrap()
        .1
        .split_once("disclaimer")
        .unwrap()
        .0
        .to_owned()
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn gp_linked_dose_preserves_fulfilled_stock_after_rename_and_relink() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                seed_history(journey).await;
                let (assignment, stock) = create_prn_sources(journey).await;
                let base = format!("{}/api/v1/households/72001", journey.origin);
                let client = reqwest::Client::builder().no_proxy().build().unwrap();
                let uuid = uuid::Uuid::new_v4().to_string();
                post(&client, &format!("{base}/medication_takes"), json!({"medication_take":{
                "client_uuid":uuid, "source_type":"person_medication",
                "source_id":assignment.to_string(), "taken_from_medication_id":stock,
                "dose_amount":"1.75", "dose_unit":"tablet", "taken_at":"2026-01-06T10:25:47Z"
            }})).await;
                let take = medication_takes::Entity::find()
                    .filter(medication_takes::Column::HouseholdId.eq(72001))
                    .filter(medication_takes::Column::ClientUuid.eq(uuid))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(take.person_medication_id, Some(assignment));
                assert_eq!(take.taken_from_medication_id, Some(stock));
                assert_eq!(take.dose_amount, Some(Decimal::new(175, 2)));
                assert_eq!(take.dose_unit.as_deref(), Some("tablet"));
                assert_preserved(journey, &take, stock).await;
                rename(journey, stock, "First rename").await;
                let links = episode(&client, &base).await;
                let response = link(&client, &links, take.id).await;
                let tag = response.headers()["etag"].clone();
                let id = response.json::<Value>().await.unwrap()["data"]["id"]
                    .as_i64()
                    .unwrap();
                assert_preserved(journey, &take, stock).await;
                let first = chronology(journey).await;
                let removed = client
                    .delete(format!("{links}/{id}"))
                    .bearer_auth(GUARDIAN_SESSION_TOKEN)
                    .header("if-match", tag)
                    .send()
                    .await
                    .unwrap();
                assert_eq!(removed.status(), reqwest::StatusCode::OK);
                assert_eq!(report_doses(&client, &base).await, json!([]));
                let unlinked = chronology(journey).await;
                for fact in [
                    "linkedas-neededdoses",
                    "originaltravelstock",
                    "1.75tablet",
                    "10:25:47",
                ] {
                    assert!(!unlinked.contains(fact));
                }
                assert_preserved(journey, &take, stock).await;
                rename(journey, stock, "Second rename").await;
                link(&client, &links, take.id).await;
                let second = chronology(journey).await;
                assert_preserved(journey, &take, stock).await;
                assert_eq!(
                    report_doses(&client, &base).await,
                    json!([{
                        "medication_name":"Second rename", "dose_amount":"1.75",
                        "dose_unit":"tablet", "taken_at":"2026-01-06T10:25:47+00:00", "reason":null
                    }])
                );
                for text in [first, second] {
                    for fact in [
                        "originaltravelstock",
                        "1.75tablet",
                        "2026-01-06",
                        "10:25:47",
                    ] {
                        assert!(text.contains(fact), "missing {fact}");
                    }
                    assert_eq!(text.matches("originaltravelstock").count(), 1);
                    for excluded in ["firstrename", "secondrename", "synthetictablets"] {
                        assert!(!text.contains(excluded), "misattributed {excluded}");
                    }
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn gp_legacy_linked_dose_does_not_invent_a_recorded_stock_label() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                seed_history(journey).await;
                let (assignment, stock) = create_prn_sources(journey).await;
                let now = chrono::Utc::now().naive_utc();
                let legacy = medication_takes::ActiveModel {
                    household_id: Set(72001),
                    person_medication_id: Set(Some(assignment)),
                    taken_from_medication_id: Set(Some(stock)),
                    dose_amount: Set(Some(Decimal::new(125, 2))),
                    dose_unit: Set(Some("tablet".into())),
                    taken_at: Set(Some("2026-01-06T08:17:13".parse().unwrap())),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                rename(journey, stock, "Present label").await;
                let base = format!("{}/api/v1/households/72001", journey.origin);
                let client = reqwest::Client::builder().no_proxy().build().unwrap();
                let links = episode(&client, &base).await;
                link(&client, &links, legacy.id).await;
                let raw = report_doses(&client, &base).await;
                assert_eq!(raw[0]["medication_name"], "Present label");
                let text = chronology(journey).await;
                assert!(text.contains("notrecorded"));
                assert!(text.contains("1.25tablet"));
                assert!(text.contains("08:17:13"));
                assert!(!text.contains("presentlabel"));
                assert!(!text.contains("originaltravelstock"));
            })
        },
    )
    .await;
}
