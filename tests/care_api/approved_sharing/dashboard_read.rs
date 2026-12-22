use super::*;
use crate::signed_in_page::{change_after_query, page_html};
use axum::http::StatusCode;
use loco_rs::TestServer;
use std::sync::atomic::{AtomicBool, Ordering};

async fn receiving_dashboard(app: &Application) -> (SharedCare, String, String) {
    let today = chrono::Utc::now().date_naive();
    let start = (today - chrono::Duration::days(7)).to_string();
    let end = (today + chrono::Duration::days(7)).to_string();
    let care = shared_for_dates(app, None, None, "prn", json!({}), (&start, &end)).await;
    let path = format!(
        "/households/{}/dashboard?dashboard_person_id={}",
        care.invitation.target_slug, app.fixture.adult.id
    );
    let cookie = platform::fixture_session(app, care.invitation.inviter_account.id).await;
    (care, path, cookie)
}

async fn receiving_source(app: &Application, care: &SharedCare) -> schedules::Model {
    schedules::Entity::find_by_id(care.source_b)
        .filter(schedules::Column::HouseholdId.eq(care.invitation.target_household.id))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap()
}

async fn assert_projection(app: &Application, care: &SharedCare, committed: bool) {
    let source = receiving_source(app, care).await;
    let versions = versions::Entity::find()
        .filter(versions::Column::HouseholdId.eq(source.household_id))
        .filter(versions::Column::ItemType.eq("SharedScheduleProjection"))
        .filter(versions::Column::ItemId.eq(source.id))
        .all(&app.fixture.admin)
        .await
        .unwrap();
    let events = api_change_events::Entity::find()
        .filter(api_change_events::Column::HouseholdId.eq(source.household_id))
        .filter(api_change_events::Column::RecordType.eq("Schedule"))
        .filter(api_change_events::Column::RecordId.eq(source.id))
        .filter(api_change_events::Column::Action.eq("update"))
        .all(&app.fixture.admin)
        .await
        .unwrap();
    if committed {
        assert_eq!(source.clinical_revision, Some(2));
        assert_eq!(source.dose_amount, Some(Decimal::new(3, 0)));
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].event, "project");
        assert_eq!(
            versions[0].audit_context["actor_account_id"],
            care.invitation.inviter_account.id
        );
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].metadata["projection"], true);
        assert_eq!(events[0].metadata["clinical_revision"], 2);
        assert_eq!(
            events[0].account_id,
            Some(care.invitation.inviter_account.id)
        );
        assert_eq!(
            events[0].household_membership_id,
            Some(care.invitation.inviter_membership.id)
        );
        assert!(versions[0].request_id.is_some());
        assert_eq!(events[0].request_id, versions[0].request_id);
    } else {
        assert_eq!(source.clinical_revision, Some(1));
        assert_eq!(source.dose_amount, Some(Decimal::TWO));
        assert!(versions.is_empty());
        assert!(events.is_empty());
    }
}

async fn assert_disclosure_denied(
    server: &TestServer,
    path: &str,
    cookie: &str,
    armed: &AtomicBool,
) {
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(path).add_header("cookie", cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().as_str().contains("Synthetic tablets"));
    assert!(!denied.text().as_str().contains("data-medication-take-id"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dashboard_rolls_back_shared_schedule_refresh_on_permission_drift_then_commits_once() {
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_dashboard(&app).await;
    let admin = app.fixture.admin.clone();
    let viewer = care.invitation.inviter_membership.clone();
    let (server, armed) =
        change_after_query(&app, "INSERT INTO \"api_change_events\"", async move || {
            let mut changed = viewer.clone().into_active_model();
            changed.permissions_version = Set(viewer.permissions_version + 1);
            changed.update(&admin).await.unwrap();
        })
        .await;
    let initial = page_html(&server, &path, &cookie).await;
    assert!(initial.contains("2 tablets"));
    let plan = json!({"id": care.plan, "etag": format!("\"person-schedule:{}:1\"", care.plan)});
    Application::assert_status(
        crate::person_owned_schedules::personal_change(
            &app,
            &care.token_a,
            &plan,
            json!({"schedule": {"dose_amount": "3"}}),
        )
        .await,
        200,
    )
    .await;
    assert_projection(&app, &care, false).await;
    assert_disclosure_denied(&server, &path, &cookie, &armed).await;
    assert_projection(&app, &care, false).await;

    for _ in 0..2 {
        let authorised = page_html(&server, &path, &cookie).await;
        assert!(authorised.contains("3 tablets"));
        assert!(!authorised.contains("Synthetic private origin clinical note"));
        assert_projection(&app, &care, true).await;
    }
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dashboard_denies_shared_revision_drift_before_rendering_then_refreshes_on_retry() {
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_dashboard(&app).await;
    let client = app.client.clone();
    let url = format!("{}/api/v1/auth/schedules/{}", app.origin, care.plan);
    let etag = format!("\"person-schedule:{}:1\"", care.plan);
    let token = care.token_a.clone();
    let (server, armed) =
        change_after_query(&app, "FROM \"person_medications\"", async move || {
            let response = client
                .patch(&url)
                .bearer_auth(&token)
                .header("if-match", &etag)
                .json(&json!({"schedule": {"dose_amount": "3"}}))
                .send()
                .await
                .unwrap();
            Application::assert_status(response, 200).await;
        })
        .await;
    let initial = page_html(&server, &path, &cookie).await;
    assert!(initial.contains("2 tablets"));
    assert_disclosure_denied(&server, &path, &cookie, &armed).await;
    assert_projection(&app, &care, false).await;
    let updated = page_html(&server, &path, &cookie).await;
    assert!(updated.contains("3 tablets"));
    assert_projection(&app, &care, true).await;
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dashboard_denies_mid_read_withdrawal_then_keeps_local_history_without_recording() {
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_dashboard(&app).await;
    Application::assert_status(
        take(
            &app,
            care.invitation.target_household.id,
            &care.token_b,
            care.source_b,
            care.stock_b.id,
            &chrono::Utc::now().to_rfc3339(),
            &uuid::Uuid::new_v4().to_string(),
        )
        .await,
        201,
    )
    .await;
    let taken = medication_takes::Entity::find()
        .filter(medication_takes::Column::HouseholdId.eq(care.invitation.target_household.id))
        .filter(medication_takes::Column::ScheduleId.eq(care.source_b))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let approval = receiving_source(&app, &care)
        .await
        .sharing_approval_id
        .unwrap();
    let client = app.client.clone();
    let url = format!("{}/api/v1/auth/care-sharing/{approval}", app.origin);
    let token = care.token_a.clone();
    let (server, armed) =
        change_after_query(&app, "FROM \"person_medications\"", async move || {
            let response = client
                .delete(&url)
                .bearer_auth(&token)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status().as_u16(), 204);
        })
        .await;
    let initial = page_html(&server, &path, &cookie).await;
    let history = format!("data-medication-take-id=\"{}\"", taken.id);
    let action = format!("record_source_id={}&", care.source_b);
    assert!(initial.as_str().contains(&history));
    assert!(initial.as_str().contains(&action));
    assert_disclosure_denied(&server, &path, &cookie, &armed).await;
    let ended = receiving_source(&app, &care).await;
    assert!(ended.execution_ended_at.is_some());
    assert!(!ended.active);
    let retained = page_html(&server, &path, &cookie).await;
    assert_eq!(retained.matches(history.as_str()).count(), 1);
    assert!(!retained.as_str().contains(&action));
    assert!(!retained.contains("Synthetic private origin clinical note"));
    assert_eq!(receiving_source(&app, &care).await, ended);
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dashboard_rolls_back_pause_closure_when_the_viewer_loses_access() {
    use med_tracker::models::_entities::medication_pause_periods;
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_dashboard(&app).await;
    let (_, period) = resume_receiving_pause(&app, &care).await;
    assert!(period.ended_at.is_none());
    let admin = app.fixture.admin.clone();
    let viewer = care.invitation.inviter_membership.clone();
    let (server, armed) =
        change_after_query(&app, "INSERT INTO \"api_change_events\"", async move || {
            let mut changed = viewer.clone().into_active_model();
            changed.permissions_version = Set(viewer.permissions_version + 1);
            changed.update(&admin).await.unwrap();
        })
        .await;
    assert_disclosure_denied(&server, &path, &cookie, &armed).await;
    let stored = async || {
        medication_pause_periods::Entity::find_by_id(period.id)
            .one(&app.fixture.admin)
            .await
            .unwrap()
            .unwrap()
    };
    assert_eq!(stored().await, period);
    let html = page_html(&server, &path, &cookie).await;
    assert!(!html.contains("Synthetic receiving-only pause narrative"));
    let closed = stored().await;
    assert!(closed.ended_at.is_some());
    assert_eq!(closed.note, period.note);
    drop(server);
    app.close().await;
}
