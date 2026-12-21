use super::*;
use med_tracker::models::_entities::{api_change_events, api_tombstones, audit_ledger_entries};
use sea_orm::QueryOrder;

async fn history(app: &Application, kind: &str, id: i64) -> Vec<versions::Model> {
    versions::Entity::find()
        .filter(versions::Column::HouseholdId.eq(app.fixture.household.id))
        .filter(versions::Column::ItemType.eq(kind))
        .filter(versions::Column::ItemId.eq(id))
        .order_by_asc(versions::Column::Id)
        .all(&app.fixture.admin)
        .await
        .unwrap()
}

async fn take_changes(app: &Application, id: i64) -> Vec<api_change_events::Model> {
    api_change_events::Entity::find()
        .filter(api_change_events::Column::HouseholdId.eq(app.fixture.household.id))
        .filter(api_change_events::Column::RecordType.eq("MedicationTake"))
        .filter(api_change_events::Column::RecordId.eq(id))
        .all(&app.fixture.admin)
        .await
        .unwrap()
}

async fn assert_unchanged(
    app: &Application,
    take: &medication_takes::Model,
    audit: &[versions::Model],
    changes: &[api_change_events::Model],
) {
    let current = medication_takes::Entity::find_by_id(take.id)
        .filter(medication_takes::Column::HouseholdId.eq(app.fixture.household.id))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&current, take);
    assert_eq!(history(app, "MedicationTake", take.id).await, audit);
    assert_eq!(take_changes(app, take.id).await, changes);
    assert_eq!(app.fixture.effect().await, (1, "8.00".to_owned(), 1, 1));
}

#[tokio::test]
async fn episode_dose_links_preserve_the_original_recorders_audit() {
    let app = Application::new().await;
    let recorder = Application::new().await;
    let household = app.fixture.household.id;
    let now = chrono::Utc::now().naive_utc();
    let member = household_memberships::ActiveModel {
        household_id: Set(household),
        person_id: Set(recorder.fixture.account.person_id),
        role: Set("member".into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    assert_ne!(member.id, app.fixture.membership.id);
    assert_ne!(recorder.fixture.account.id, app.fixture.account.id);
    assert_eq!(app.fixture.assignment.administration_kind, 1);
    let base = format!("{}/api/v1/households/{household}", app.origin);
    let recorded = app
        .client
        .post(format!("{base}/medication_takes"))
        .bearer_auth(recorder.token().await)
        .json(&shared_take_body(&app.fixture))
        .send()
        .await
        .unwrap();
    Application::assert_status(recorded, 201).await;
    let take = medication_takes::Entity::find()
        .filter(medication_takes::Column::HouseholdId.eq(household))
        .filter(medication_takes::Column::ClientUuid.eq(app.fixture.client_uuid.to_string()))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let original = history(&app, "MedicationTake", take.id).await;
    assert_eq!(original.len(), 1);
    assert_eq!(original[0].event, "create");
    assert_eq!(
        original[0].whodunnit,
        Some(recorder.fixture.account.id.to_string())
    );
    assert_eq!(original[0].actor_membership_id, Some(member.id));
    let changes = take_changes(&app, take.id).await;
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].action, "create");
    assert_eq!(changes[0].account_id, Some(recorder.fixture.account.id));
    assert_eq!(changes[0].household_membership_id, Some(member.id));
    assert_unchanged(&app, &take, &original, &changes).await;

    let token = app.token().await;
    let event = app
        .client
        .post(format!("{base}/health_events"))
        .bearer_auth(&token)
        .json(&json!({"health_event": {
            "person_id": app.fixture.adult.id.to_string(),
            "event_kind": "illness", "title": "Synthetic episode", "started_on": "2026-10-06"
        }}))
        .send()
        .await
        .unwrap();
    let event_id = Application::assert_status(event, 201).await["data"]["id"]
        .as_i64()
        .unwrap();
    let links = format!("{base}/health_events/{event_id}/dose_links");
    let linked = app
        .client
        .post(&links)
        .bearer_auth(&token)
        .json(&json!({"health_event_dose_link":{"medication_take_id":take.id.to_string()}}))
        .send()
        .await
        .unwrap();
    let tag = linked.headers().get("etag").cloned();
    let link_id = Application::assert_status(linked, 201).await["data"]["id"]
        .as_i64()
        .unwrap();
    assert_unchanged(&app, &take, &original, &changes).await;
    let removed = app
        .client
        .delete(format!("{links}/{link_id}"))
        .bearer_auth(&token)
        .header("if-match", tag.unwrap())
        .send()
        .await
        .unwrap();
    Application::assert_status(removed, 200).await;
    assert_unchanged(&app, &take, &original, &changes).await;

    let events = history(&app, "HealthEventDoseLink", link_id).await;
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].event, "create");
    assert_eq!(events[1].event, "destroy");
    for event in &events {
        assert_eq!(event.whodunnit, Some(app.fixture.account.id.to_string()));
        assert_eq!(event.actor_membership_id, Some(app.fixture.membership.id));
    }
    let snapshot: Value = serde_json::from_str(events[1].object.as_deref().unwrap()).unwrap();
    assert_eq!(snapshot["medication_take_id"], take.id);
    assert_eq!(snapshot["health_event_id"], event_id);
    let ids = [original[0].id, events[0].id, events[1].id];
    let count = audit_ledger_entries::Entity::find()
        .filter(audit_ledger_entries::Column::HouseholdId.eq(household))
        .filter(audit_ledger_entries::Column::SourceTable.eq("versions"))
        .filter(audit_ledger_entries::Column::SourceId.is_in(ids))
        .count(&app.fixture.admin)
        .await
        .unwrap();
    assert_eq!(count, 3);
    let tombstone = api_tombstones::Entity::find()
        .filter(api_tombstones::Column::HouseholdId.eq(household))
        .filter(api_tombstones::Column::RecordType.eq("HealthEventDoseLink"))
        .filter(api_tombstones::Column::RecordPortableId.eq(link_id.to_string()))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(tombstone.account_id, Some(app.fixture.account.id));
    assert_eq!(
        tombstone.household_membership_id,
        Some(app.fixture.membership.id)
    );
    recorder.close().await;
    app.close().await;
}
