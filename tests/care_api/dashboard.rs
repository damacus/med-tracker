use super::*;
use chrono::Timelike;
use med_tracker::models::_entities::{medication_takes, schedules};
use med_tracker::models::{
    access::{self, Actor, HouseholdScope},
    care::dashboard,
};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, Set,
    prelude::Decimal,
};

pub(super) fn schedule(app: &Application, kind: i32, config: Value) -> schedules::ActiveModel {
    let now = chrono::Utc::now().naive_utc();
    schedules::ActiveModel {
        household_id: Set(app.fixture.household.id),
        person_id: Set(app.fixture.adult.id),
        medication_id: Set(app.fixture.medication.id),
        active: Set(true),
        start_date: Set(Some(chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap())),
        end_date: Set(Some(chrono::NaiveDate::from_ymd_opt(2099, 12, 31).unwrap())),
        dose_amount: Set(Some(Decimal::new(2, 0))),
        dose_unit: Set(Some("tablet".into())),
        schedule_type: Set(kind),
        schedule_config: Set(config),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
}

fn take(
    app: &Application,
    assignment: Option<i64>,
    schedule: Option<i64>,
    amount: i64,
    taken_at: chrono::NaiveDateTime,
) -> medication_takes::ActiveModel {
    let now = chrono::Utc::now().naive_utc();
    medication_takes::ActiveModel {
        household_id: Set(app.fixture.household.id),
        person_medication_id: Set(assignment),
        schedule_id: Set(schedule),
        dose_amount: Set(Some(Decimal::new(amount, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(taken_at)),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
}

#[tokio::test]
async fn dashboard_next_action_selects_exact_due_slot_without_completed_or_prn_rows() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let mut app = Application::new().await;
    let source = schedule(&app, 0, json!({"times":["00:00","00:00"]}))
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let before = snapshot(&app).await;
    let first = before["timeline_rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["source_type"] == "schedule" && row["source_id"] == source.id)
        .unwrap();
    assert_eq!(&before["next_action"], first);
    assert_eq!(before["next_action"]["can_record"], true);
    assert_eq!(before["next_action"]["as_needed"], false);
    take(
        &app,
        None,
        Some(source.id),
        2,
        chrono::Utc::now().naive_utc(),
    )
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let after = snapshot(&app).await;
    let second = after["timeline_rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["source_type"] == "schedule"
                && row["source_id"] == source.id
                && row["outcome"] == "open"
        })
        .unwrap();
    assert_eq!(&after["next_action"], second);
    assert_ne!(
        after["next_action"]["occurrence_key"],
        before["next_action"]["occurrence_key"]
    );
    assert_eq!(after["next_action"]["record_url"], second["record_url"]);
    let source_reads = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&source_reads);
    app.context.db.set_metric_callback(move |info| {
        let sql = &info.statement.sql;
        if sql.starts_with("SELECT ")
            && (sql.contains("FROM \"medication_takes\"") || sql.contains("FROM \"medications\""))
        {
            observed.fetch_add(1, Ordering::Relaxed);
        }
    });
    let tenant = access::begin(
        &app.context.db,
        &HouseholdScope {
            actor: Actor {
                account_id: app.fixture.account.id,
            },
            household_id: app.fixture.household.id,
            request_id: "next-action-person-filter".into(),
        },
        app.context.config.settings.as_ref(),
    )
    .await
    .unwrap();
    let selected = read_dashboard(
        &tenant,
        chrono_tz::UTC,
        Some(app.fixture.minor.id),
        &app.fixture.household.slug,
        &json!({}),
    )
    .await
    .unwrap();
    assert!(selected["next_action"].is_null());
    assert!(selected["timeline_rows"].as_array().unwrap().is_empty());
    assert_eq!(
        source_reads.load(Ordering::Relaxed),
        0,
        "a dashboard without dose sources should skip medication and take queries"
    );
    tenant.commit().await.unwrap();
    app.close().await;
}

#[tokio::test]
async fn dashboard_next_action_uses_upcoming_fallback_and_is_null_when_blocked_or_complete() {
    let app = Application::new().await;
    let zone = if chrono::Utc::now().time() < chrono::NaiveTime::from_hms_opt(12, 0, 0).unwrap() {
        chrono_tz::UTC
    } else {
        "Etc/GMT+12".parse().unwrap()
    };
    let source = schedule(&app, 0, json!({"times":["23:59"]}))
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let upcoming = snapshot_in_zone(&app, zone).await;
    let row = upcoming["timeline_rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["source_type"] == "schedule" && row["source_id"] == source.id)
        .unwrap();
    assert_eq!(&upcoming["next_action"], row);
    assert_eq!(upcoming["next_action"]["status"], "upcoming");
    assert_eq!(upcoming["next_action"]["can_record"], false);
    let mut medicine = app.fixture.medication.clone().into_active_model();
    medicine.current_supply = Set(Some(Decimal::ZERO));
    medicine.update(&app.fixture.admin).await.unwrap();
    let blocked = snapshot_in_zone(&app, zone).await;
    assert!(blocked["next_action"].is_null());
    let mut medicine = app.fixture.medication.clone().into_active_model();
    medicine.current_supply = Set(app.fixture.medication.current_supply);
    medicine.update(&app.fixture.admin).await.unwrap();
    take(
        &app,
        None,
        Some(source.id),
        2,
        chrono::Utc::now().naive_utc(),
    )
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let complete = snapshot_in_zone(&app, zone).await;
    assert!(
        complete["timeline_rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["source_type"] == "schedule" && row["source_id"] == source.id)
            .all(|row| row["outcome"] == "taken")
    );
    assert!(
        complete["as_needed_rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["can_record"] == true)
    );
    assert!(complete["next_action"].is_null());
    app.close().await;
}

#[tokio::test]
async fn dashboard_complete_timeline_keeps_every_slot_and_its_actual_dose_once() {
    let app = Application::new().await;
    let scheduled = schedule(&app, 0, json!({"times":["00:00","12:00","23:59"]}))
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let actual = chrono::Utc::now().naive_utc().with_nanosecond(0).unwrap();
    take(&app, None, Some(scheduled.id), 3, actual)
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let data = snapshot(&app).await;
    let rows: Vec<_> = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["source_type"] == "schedule" && row["source_id"] == scheduled.id)
        .collect();
    assert_eq!(
        rows.len(),
        3,
        "every scheduled slot must appear once: {rows:?}"
    );
    assert_eq!(
        rows.iter()
            .map(|row| row["period"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["morning", "afternoon", "evening"],
    );
    let lane = &data["lanes"][0];
    assert_eq!(data["lanes"].as_array().unwrap().len(), 1);
    assert_eq!(lane["id"], app.fixture.adult.id);
    assert_eq!(lane["rows"], data["rows"]);
    assert_eq!(lane["has_as_needed"], true);
    assert!(
        data["timeline_rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| { row["as_needed"] == false || row["outcome"] != "open" })
    );
    assert!(
        data["as_needed_rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| {
                row["source_type"] == "person_medication"
                    && row["source_id"] == app.fixture.assignment.id
            })
    );
    let keys: std::collections::HashSet<_> = rows
        .iter()
        .map(|row| row["occurrence_key"].as_str().unwrap())
        .collect();
    assert_eq!(keys.len(), 3);
    let taken: Vec<_> = rows
        .iter()
        .filter(|row| row["outcome"] == "taken")
        .collect();
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0]["dose"], "3 tablets");
    assert_eq!(taken[0]["actual_taken_at"], actual.and_utc().to_rfc3339());
    for row in rows {
        assert!(row["scheduled_at"].is_string());
        assert!(
            row["record_url"]
                .as_str()
                .unwrap()
                .contains("record_occurrence_key=")
        );
    }
    assert!(data["now_at"].is_string());
    app.close().await;
}

#[tokio::test]
async fn dashboard_complete_timeline_uses_viewer_day_and_source_calendar() {
    let app = Application::new().await;
    let zone = chrono_tz::Pacific::Kiritimati;
    let mut source = schedule(&app, 0, json!({"times":["00:00","12:00","23:59"]}));
    source.origin_time_zone = Set(Some("UTC".into()));
    let source = source.insert(&app.fixture.admin).await.unwrap();
    let data = snapshot_in_zone(&app, zone).await;
    let today = chrono::Utc::now().with_timezone(&zone).date_naive();
    let rows: Vec<_> = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["source_type"] == "schedule" && row["source_id"] == source.id)
        .collect();
    assert_eq!(rows.len(), 3);
    for row in rows {
        let instant =
            chrono::DateTime::parse_from_rfc3339(row["scheduled_at"].as_str().unwrap()).unwrap();
        assert_eq!(instant.with_timezone(&zone).date_naive(), today, "{row}");
    }
    app.close().await;
}

#[tokio::test]
async fn dashboard_complete_timeline_batches_queries_as_slot_count_grows() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let mut app = Application::new().await;
    let source = schedule(&app, 0, json!({"times":["00:00"]}))
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let reads = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&reads);
    app.context.db.set_metric_callback(move |info| {
        if info.statement.sql.starts_with("SELECT ") {
            observed.fetch_add(1, Ordering::Relaxed);
        }
    });
    let before = snapshot(&app).await;
    let one_slot_reads = reads.swap(0, Ordering::Relaxed);
    let mut changed = source.into_active_model();
    changed.schedule_config =
        Set(json!({"times":["00:00","04:00","08:00","12:00","16:00","20:00"]}));
    let source = changed.update(&app.fixture.admin).await.unwrap();
    let after = snapshot(&app).await;
    let six_slot_reads = reads.load(Ordering::Relaxed);
    assert_eq!(
        one_slot_reads, six_slot_reads,
        "slot count must not add queries"
    );
    let source_rows = |data: &Value| {
        data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["source_type"] == "schedule" && row["source_id"] == source.id)
            .count()
    };
    assert_eq!(source_rows(&before), 1);
    assert_eq!(source_rows(&after), 6);
    app.close().await;
}

#[tokio::test]
async fn dashboard_complete_timeline_keeps_linked_take_at_its_scheduled_slot() {
    use med_tracker::models::entities::dose_occurrence;
    let app = Application::new().await;
    let source = schedule(&app, 0, json!({"times":["00:00","12:00","23:59"]}))
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let actual = chrono::Utc::now().naive_utc().with_nanosecond(0).unwrap();
    let taken = take(&app, None, Some(source.id), 3, actual)
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let day = actual.date();
    let scheduled_at = day.and_hms_opt(12, 0, 0).unwrap();
    dose_occurrence::ActiveModel {
        household_id: Set(app.fixture.household.id),
        schedule_id: Set(Some(source.id)),
        medication_take_id: Set(Some(taken.id)),
        window_starts_on: Set(day),
        window_ends_on: Set(Some(day)),
        position: Set(2),
        scheduled_at: Set(Some(scheduled_at)),
        outcome: Set("taken".into()),
        resolved_at: Set(Some(actual)),
        resolved_by_membership_id: Set(Some(app.fixture.membership.id)),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        created_at: Set(actual),
        updated_at: Set(actual),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let data = snapshot(&app).await;
    let rows: Vec<_> = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["source_type"] == "schedule" && row["source_id"] == source.id)
        .collect();
    assert_eq!(rows.len(), 3);
    let taken: Vec<_> = rows
        .iter()
        .filter(|row| row["outcome"] == "taken")
        .collect();
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0]["time"], "12:00");
    assert_eq!(
        taken[0]["scheduled_at"],
        scheduled_at.and_utc().to_rfc3339()
    );
    assert_eq!(taken[0]["actual_taken_at"], actual.and_utc().to_rfc3339());
    assert_eq!(taken[0]["dose"], "3 tablets");
    assert!(taken[0]["occurrence_etag"].is_string());
    app.close().await;
}

#[tokio::test]
async fn dashboard_complete_timeline_keeps_not_taken_and_untimed_windows_once() {
    use med_tracker::models::entities::dose_occurrence;
    let app = Application::new().await;
    let source = schedule(&app, 0, json!({"times":["00:00","12:00","23:59"]}))
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let now = chrono::Utc::now().naive_utc();
    let day = now.date();
    dose_occurrence::ActiveModel {
        household_id: Set(app.fixture.household.id),
        schedule_id: Set(Some(source.id)),
        window_starts_on: Set(day),
        window_ends_on: Set(Some(day)),
        position: Set(2),
        scheduled_at: Set(Some(day.and_hms_opt(12, 0, 0).unwrap())),
        outcome: Set("not_taken".into()),
        resolved_at: Set(Some(now)),
        resolved_by_membership_id: Set(Some(app.fixture.membership.id)),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let mut assignment = app.fixture.assignment.clone().into_active_model();
    assignment.administration_kind = Set(0);
    assignment.max_daily_doses = Set(Some(1));
    assignment.dose_cycle = Set(Some(2));
    assignment.created_at = Set(now - chrono::Duration::days(60));
    assignment.update(&app.fixture.admin).await.unwrap();
    let data = snapshot(&app).await;
    let rows = data["rows"].as_array().unwrap();
    let scheduled: Vec<_> = rows
        .iter()
        .filter(|row| row["source_type"] == "schedule" && row["source_id"] == source.id)
        .collect();
    assert_eq!(scheduled.len(), 3);
    assert_eq!(
        scheduled
            .iter()
            .filter(|row| row["outcome"] == "not_taken")
            .count(),
        1
    );
    assert_eq!(
        rows.iter()
            .filter(|row| row["source_type"] == "person_medication"
                && row["source_id"] == app.fixture.assignment.id)
            .count(),
        1
    );
    app.close().await;
}

#[tokio::test]
async fn dashboard_complete_timeline_keeps_today_take_from_another_occurrence_window_once() {
    use med_tracker::models::entities::dose_occurrence;
    let app = Application::new().await;
    let source = schedule(&app, 0, json!({"times":["00:00","12:00","23:59"]}))
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let actual = chrono::Utc::now().naive_utc();
    let taken = take(&app, None, Some(source.id), 3, actual)
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let day = actual.date() - chrono::Duration::days(1);
    dose_occurrence::ActiveModel {
        household_id: Set(app.fixture.household.id),
        schedule_id: Set(Some(source.id)),
        medication_take_id: Set(Some(taken.id)),
        window_starts_on: Set(day),
        window_ends_on: Set(Some(day)),
        position: Set(2),
        scheduled_at: Set(Some(day.and_hms_opt(12, 0, 0).unwrap())),
        outcome: Set("taken".into()),
        resolved_at: Set(Some(actual)),
        resolved_by_membership_id: Set(Some(app.fixture.membership.id)),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        created_at: Set(actual),
        updated_at: Set(actual),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let data = snapshot(&app).await;
    let rows: Vec<_> = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["source_type"] == "schedule" && row["source_id"] == source.id)
        .collect();
    assert_eq!(rows.len(), 4);
    let recorded: Vec<_> = rows
        .iter()
        .filter(|row| row["outcome"] == "taken")
        .collect();
    assert_eq!(recorded.len(), 1);
    assert!(recorded[0]["scheduled_at"].is_null());
    assert_eq!(recorded[0]["dose"], "3 tablets");
    assert_eq!(data["completed"].as_array().unwrap().len(), 1);
    app.close().await;
}

#[tokio::test]
async fn dashboard_complete_timeline_disables_obsolete_open_occurrences() {
    use med_tracker::models::entities::dose_occurrence;
    let app = Application::new().await;
    let source = schedule(&app, 0, json!({"times":["00:00"]}))
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let now = chrono::Utc::now().naive_utc();
    let day = now.date();
    dose_occurrence::ActiveModel {
        household_id: Set(app.fixture.household.id),
        schedule_id: Set(Some(source.id)),
        window_starts_on: Set(day),
        window_ends_on: Set(Some(day)),
        position: Set(2),
        scheduled_at: Set(Some(day.and_hms_opt(0, 0, 0).unwrap())),
        outcome: Set("open".into()),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let data = snapshot(&app).await;
    let row = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["source_type"] == "schedule"
                && row["source_id"] == source.id
                && row["position"] == 2
        })
        .unwrap();
    assert_eq!(row["status"], "unavailable");
    assert_eq!(row["can_record"], false);
    assert_eq!(row["can_record_outcome"], false);
    app.close().await;
}

#[tokio::test]
async fn dashboard_reads_timing_history_only_when_effective_rules_need_it() {
    use med_tracker::models::entities::{medication_take, person_medication};
    use sea_orm::{ActiveModelTrait, Set, prelude::Decimal};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let mut app = Application::new().await;
    let now = chrono::Utc::now().naive_utc();
    for days_ago in [60, 0] {
        let taken_at = now - chrono::Duration::days(days_ago);
        medication_take::ActiveModel {
            household_id: Set(app.fixture.household.id),
            person_medication_id: Set(Some(app.fixture.assignment.id)),
            dose_amount: Set(Some(Decimal::ONE)),
            dose_unit: Set(Some("tablet".into())),
            taken_at: Set(Some(taken_at)),
            portable_id: Set(uuid::Uuid::new_v4().to_string()),
            created_at: Set(taken_at),
            updated_at: Set(taken_at),
            ..Default::default()
        }
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    }
    let history_reads = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&history_reads);
    app.context.db.set_metric_callback(move |info| {
        let sql = &info.statement.sql;
        if sql.starts_with("SELECT ")
            && sql.contains("FROM \"medication_takes\"")
            && sql
                .split_once(" WHERE ")
                .is_some_and(|(_, condition)| !condition.contains("\"taken_at\""))
        {
            observed.fetch_add(1, Ordering::Relaxed);
        }
    });
    let before = snapshot(&app).await;
    assert!(!before["rows"].as_array().unwrap().is_empty());
    assert_eq!(before["completed"].as_array().unwrap().len(), 1);
    assert_eq!(history_reads.load(Ordering::Relaxed), 0);

    person_medication::ActiveModel {
        id: Set(app.fixture.assignment.id),
        max_daily_doses: Set(Some(0)),
        ..Default::default()
    }
    .update(&app.fixture.admin)
    .await
    .unwrap();
    let after = snapshot(&app).await;
    assert_eq!(
        history_reads.load(Ordering::Relaxed),
        0,
        "dashboard timing must restrict the take history by date"
    );
    assert!(after["rows"].as_array().unwrap().iter().any(|row| {
        row["source_type"] == "person_medication"
            && row["source_id"] == app.fixture.assignment.id
            && row["status"] == "max_reached"
            && row["can_record"] == false
    }));
    assert_eq!(before["completed"], after["completed"]);
    app.close().await;
}

#[tokio::test]
async fn dashboard_timing_keeps_unrelated_history_windows_separate() {
    use chrono::Duration;
    use std::sync::{Arc, Mutex};

    let mut app = Application::new().await;
    let now = chrono::Utc::now().naive_utc();
    let mut assignment = app.fixture.assignment.clone().into_active_model();
    assignment.dose_cycle = Set(Some(2));
    assignment.max_daily_doses = Set(Some(5));
    assignment.min_hours_between_doses = Set(Some(168));
    assignment.update(&app.fixture.admin).await.unwrap();

    let medicine = app
        .fixture
        .medication("Narrow timing window", Decimal::TEN)
        .await;
    let mut narrow = schedule(&app, 0, json!({}));
    narrow.medication_id = Set(medicine.id);
    narrow.origin_time_zone = Set(Some("America/New_York".into()));
    narrow.max_daily_doses = Set(Some(1));
    let narrow = narrow.insert(&app.fixture.admin).await.unwrap();

    let old = now - Duration::days(3);
    take(&app, Some(app.fixture.assignment.id), None, 1, old)
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    take(&app, None, Some(narrow.id), 1, old)
        .insert(&app.fixture.admin)
        .await
        .unwrap();

    let queries = Arc::new(Mutex::new(Vec::new()));
    let observed = Arc::clone(&queries);
    app.context.db.set_metric_callback(move |info| {
        let sql = &info.statement.sql;
        if sql.starts_with("SELECT ")
            && sql.contains("FROM \"medication_takes\"")
            && sql.contains("\"taken_at\" >=")
            && !sql.contains("ORDER BY")
        {
            observed.lock().unwrap().push(info.statement.clone());
        }
    });
    let data = snapshot_in_zone(&app, chrono_tz::Europe::London).await;
    let rows = data["rows"].as_array().unwrap();
    assert!(rows.iter().any(|row| {
        row["source_type"] == "person_medication"
            && row["source_id"] == app.fixture.assignment.id
            && row["status"] == "cooldown"
    }));
    assert!(rows.iter().any(|row| {
        row["source_type"] == "schedule"
            && row["source_id"] == narrow.id
            && row["can_record"] == true
    }));
    assert!(data["completed"].as_array().unwrap().is_empty());
    let queries = queries.lock().unwrap().clone();
    assert_eq!(
        queries.len(),
        2,
        "display read and one batched timing read: {queries:?}"
    );
    let parameters = &queries[1].values.as_ref().unwrap().0;
    let zone = chrono_tz::America::New_York;
    assert!(
        [now.and_utc(), chrono::Utc::now()]
            .into_iter()
            .any(|instant| {
                let date = instant.with_timezone(&zone).date_naive();
                [date, date.succ_opt().unwrap()].into_iter().all(|date| {
                    let midnight = date
                        .and_hms_opt(0, 0, 0)
                        .unwrap()
                        .and_local_timezone(zone)
                        .unwrap()
                        .naive_utc();
                    parameters.contains(&sea_orm::Value::from(midnight))
                })
            }),
        "the daily source must retain its origin-zone bounds alongside the wide rules: {:?}",
        queries[1],
    );
    app.close().await;
}

#[tokio::test]
async fn dashboard_respects_taper_limit_in_the_schedule_origin_zone() {
    let app = Application::new().await;
    let now = chrono::Utc::now();
    let east = chrono_tz::Pacific::Kiritimati;
    let west = "Etc/GMT+12".parse::<chrono_tz::Tz>().unwrap();
    let (origin, viewer) = if now.with_timezone(&east).hour() == 23 {
        (west, east)
    } else {
        (east, west)
    };
    let origin_date = now.with_timezone(&origin).date_naive();
    assert_ne!(origin_date, now.with_timezone(&viewer).date_naive());

    let mut taper = schedule(
        &app,
        5,
        json!({"taper_steps":[{"start_date":origin_date,"end_date":origin_date,"max_daily_doses":1}]}),
    );
    taper.max_daily_doses = Set(None);
    taper.origin_time_zone = Set(Some(origin.name().to_owned()));
    let taper = taper.insert(&app.fixture.admin).await.unwrap();
    take(
        &app,
        Some(app.fixture.assignment.id),
        None,
        2,
        now.naive_utc(),
    )
    .insert(&app.fixture.admin)
    .await
    .unwrap();

    for zone in [origin, viewer] {
        let data = snapshot_in_zone(&app, zone).await;
        let row = data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["source_type"] == "schedule" && row["source_id"] == taper.id)
            .expect("the open taper dose appears in the viewer's timeline");
        assert_eq!(row["outcome"], "open");
        assert_eq!(row["status"], "max_reached", "viewer time zone {zone}");
        assert_eq!(row["can_record"], false);
    }
    app.close().await;
}

#[tokio::test]
async fn dashboard_respects_shared_dose_limits_and_person_access() {
    let app = Application::new().await;
    let foreign = app.fixture.foreign_household().await;
    let scope = HouseholdScope {
        actor: Actor {
            account_id: app.fixture.account.id,
        },
        household_id: app.fixture.household.id,
        request_id: "synthetic-dashboard".into(),
    };
    let mut assignment = app.fixture.assignment.clone().into_active_model();
    assignment.max_daily_doses = Set(Some(0));
    assignment.update(&app.fixture.admin).await.unwrap();
    let tenant = access::begin(
        &app.context.db,
        &scope,
        app.context.config.settings.as_ref(),
    )
    .await
    .unwrap();
    let labels = json!({"dashboard":{"statuses":{"max_reached":"Daily max reached"}}});
    let data = read_dashboard(
        &tenant,
        chrono_tz::UTC,
        None,
        &app.fixture.household.slug,
        &labels,
    )
    .await
    .unwrap();
    let row = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["source_type"] == "person_medication"
                && row["source_id"] == app.fixture.assignment.id
        })
        .unwrap();
    assert_eq!(row["can_record"], false);
    assert_eq!(row["status"], "max_reached");
    assert_eq!(row["status_label"], "Daily max reached");
    let participant = read_dashboard(
        &tenant,
        chrono_tz::UTC,
        Some(app.fixture.minor.id),
        &app.fixture.household.slug,
        &labels,
    )
    .await
    .unwrap();
    assert_eq!(participant["selected"], app.fixture.minor.id);
    assert!(participant["rows"].as_array().unwrap().is_empty());
    assert!(
        read_dashboard(
            &tenant,
            chrono_tz::UTC,
            Some(i64::MAX),
            &app.fixture.household.slug,
            &labels
        )
        .await
        .is_err()
    );
    assert!(
        read_dashboard(
            &tenant,
            chrono_tz::UTC,
            Some(foreign.account.person_id),
            &app.fixture.household.slug,
            &labels
        )
        .await
        .is_err()
    );
    tenant.commit().await.unwrap();
    let mut membership = app.fixture.minor_membership.clone().into_active_model();
    membership.status = Set("revoked".into());
    membership.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
    membership.permissions_version = Set(app.fixture.minor_membership.permissions_version + 1);
    membership.update(&app.fixture.admin).await.unwrap();
    let tenant = access::begin(
        &app.context.db,
        &scope,
        app.context.config.settings.as_ref(),
    )
    .await
    .unwrap();
    assert!(
        read_dashboard(
            &tenant,
            chrono_tz::UTC,
            Some(app.fixture.minor.id),
            &app.fixture.household.slug,
            &labels
        )
        .await
        .is_err()
    );
    tenant.rollback().await.unwrap();
    let mut assignment = app.fixture.assignment.clone().into_active_model();
    assignment.max_daily_doses = Set(None);
    assignment.min_hours_between_doses = Set(Some(4));
    assignment.update(&app.fixture.admin).await.unwrap();
    take(
        &app,
        Some(app.fixture.assignment.id),
        None,
        1,
        chrono::Utc::now().naive_utc(),
    )
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let tenant = access::begin(
        &app.context.db,
        &scope,
        app.context.config.settings.as_ref(),
    )
    .await
    .unwrap();
    let data = read_dashboard(
        &tenant,
        chrono_tz::UTC,
        None,
        &app.fixture.household.slug,
        &labels,
    )
    .await
    .unwrap();
    assert!(
        data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["status"] == "cooldown" && row["can_record"] == false)
    );
    assert_eq!(data["completed"].as_array().unwrap().len(), 1);
    assert_eq!(data["completed"][0]["dose"], "1 tablet");
    tenant.commit().await.unwrap();
    foreign.close().await;
    app.close().await;
}

async fn snapshot(app: &Application) -> serde_json::Value {
    snapshot_in_zone(app, chrono_tz::UTC).await
}

#[tokio::test]
async fn dashboard_future_assignment_take_blocks_cooldown_without_a_dose_cap() {
    let app = Application::new().await;
    let mut assignment = app.fixture.assignment.clone().into_active_model();
    assignment.max_daily_doses = Set(None);
    assignment.min_hours_between_doses = Set(Some(4));
    let assignment = assignment.update(&app.fixture.admin).await.unwrap();
    take(
        &app,
        Some(assignment.id),
        None,
        1,
        (chrono::Utc::now() + chrono::Duration::minutes(30)).naive_utc(),
    )
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let data = snapshot(&app).await;
    let row = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["source_type"] == "person_medication"
                && row["source_id"] == assignment.id
                && row["outcome"] == "open"
        })
        .unwrap();
    app.close().await;
    assert_eq!(row["status"], "cooldown");
    assert_eq!(row["can_record"], false);
}

#[tokio::test]
async fn dashboard_earlier_take_from_previous_schedule_blocks_assignment() {
    let app = Application::new().await;
    let mut assignment = app.fixture.assignment.clone().into_active_model();
    assignment.max_daily_doses = Set(None);
    assignment.min_hours_between_doses = Set(Some(48));
    let assignment = assignment.update(&app.fixture.admin).await.unwrap();
    let yesterday = (chrono::Utc::now() - chrono::Duration::days(1)).naive_utc();
    let mut previous = schedule(&app, 0, json!({"times": ["09:00"]}));
    previous.person_id = Set(assignment.person_id);
    previous.medication_id = Set(assignment.medication_id);
    previous.start_date = Set(Some(yesterday.date()));
    previous.end_date = Set(Some(yesterday.date()));
    let previous = previous.insert(&app.fixture.admin).await.unwrap();
    take(&app, None, Some(previous.id), 1, yesterday)
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let data = snapshot(&app).await;
    let row = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["source_type"] == "person_medication"
                && row["source_id"] == assignment.id
                && row["outcome"] == "open"
        })
        .unwrap();
    assert_eq!(row["status"], "cooldown");
    assert_eq!(row["can_record"], false);
    app.close().await;
}

async fn snapshot_in_zone(app: &Application, zone: chrono_tz::Tz) -> serde_json::Value {
    let tenant = access::begin(
        &app.context.db,
        &HouseholdScope {
            actor: Actor {
                account_id: app.fixture.account.id,
            },
            household_id: app.fixture.household.id,
            request_id: "dashboard-regression".into(),
        },
        app.context.config.settings.as_ref(),
    )
    .await
    .unwrap();
    let data = read_dashboard(
        &tenant,
        zone,
        Some(app.fixture.adult.id),
        &app.fixture.household.slug,
        &json!({}),
    )
    .await
    .unwrap();
    tenant.commit().await.unwrap();
    data
}

#[tokio::test]
async fn dashboard_uses_local_date_for_routine_and_as_needed_schedules() {
    let app = Application::new().await;
    for zone in [
        chrono_tz::Pacific::Kiritimati,
        "Etc/GMT+12".parse().unwrap(),
    ] {
        let today = chrono::Utc::now().with_timezone(&zone).date_naive();
        let mut local_schedules = Vec::new();
        for (kind, config, frequency) in [
            (4, json!({}), "As needed"),
            (0, json!({"times":["00:00"]}), "daily"),
        ] {
            let mut local = schedule(&app, kind, config);
            local.start_date = Set(Some(today));
            local.end_date = Set(Some(today));
            local.frequency = Set(Some(frequency.into()));
            local_schedules.push(local.insert(&app.fixture.admin).await.unwrap());
        }

        let data = snapshot_in_zone(&app, zone).await;
        for scheduled in &local_schedules {
            let id = scheduled.id;
            let row = data["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["source_type"] == "schedule" && row["source_id"] == id)
                .unwrap_or_else(|| panic!("schedule {id} missing in {zone}: {data}"));
            assert_eq!(row["status"], "available", "{zone}: {row}");
            assert_eq!(row["can_record"], true);
        }
        for scheduled in local_schedules {
            schedules::Entity::delete_by_id(scheduled.id)
                .exec(&app.fixture.admin)
                .await
                .unwrap();
        }
    }
    app.close().await;
}

#[tokio::test]
async fn named_dose_slots_drive_medication_forecast_without_explicit_limit() {
    let app = Application::new().await;
    let token = app.token().await;
    let mut named = schedule(
        &app,
        0,
        json!({"times": ["08:00"], "dose_slots": ["breakfast"]}),
    );
    named.max_daily_doses = Set(None);
    let named = named.insert(&app.fixture.admin).await.unwrap();
    let before = super::medication_reads::medication_forecast(&app, &token)
        .await
        .1;
    let mut edit = named.into_active_model();
    edit.schedule_type = Set(1);
    edit.schedule_config = Set(json!({
        "times": ["08:00", "12:00"], "dose_slots": ["breakfast", "lunch"]
    }));
    edit.update(&app.fixture.admin).await.unwrap();
    let after = super::medication_reads::medication_forecast(&app, &token)
        .await
        .1;
    app.close().await;
    assert_eq!(before.as_u64(), Some(5));
    assert_eq!(after.as_u64(), Some(3));
}

#[tokio::test]
async fn taper_gap_has_no_dashboard_dose_but_forecasts_schedule_defaults() {
    let app = Application::new().await;
    let token = app.token().await;
    let today = chrono::Utc::now().date_naive();
    let before = today - chrono::Days::new(2);
    let after = today + chrono::Days::new(2);
    let mut taper = schedule(
        &app,
        5,
        json!({"amount": "2", "taper_steps": [
            {"start_date": before, "end_date": before, "amount": "1"},
            {"start_date": after, "end_date": after, "amount": "3"},
        ]}),
    );
    taper.max_daily_doses = Set(Some(2));
    let taper = taper.insert(&app.fixture.admin).await.unwrap();

    let data = snapshot(&app).await;
    assert!(
        !data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| { row["source_type"] == "schedule" && row["source_id"] == taper.id })
    );
    assert_eq!(
        super::medication_reads::medication_forecast(&app, &token)
            .await
            .1,
        json!(3)
    );
    app.close().await;
}

#[tokio::test]
async fn dashboard_taper_dose_matches_preview_and_preserves_recorded_doses() {
    let app = Application::new().await;
    let today = chrono::Utc::now().date_naive();
    let config = json!({"taper_steps": [
        {"start_date": "invalid", "end_date": today, "amount": "99"},
        {"start_date": today, "end_date": today, "amount": "1.5", "unit": "ml", "times": ["00:00", "23:59"]},
        {"start_date": today, "end_date": today, "amount": "8", "unit": "ml", "times": ["00:00", "23:59"]},
    ]});
    let mut taper = schedule(&app, 5, config);
    taper.start_date = Set(Some(today));
    taper.end_date = Set(Some(today));
    let taper = taper.insert(&app.fixture.admin).await.unwrap();

    let data = snapshot(&app).await;
    let row = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["source_type"] == "schedule"
                && row["source_id"] == taper.id
                && row["outcome"] == "open"
        })
        .unwrap();
    assert_eq!(row["dose"], "1.5 ml");
    let tenant = access::begin(
        &app.context.db,
        &HouseholdScope {
            actor: Actor {
                account_id: app.fixture.account.id,
            },
            household_id: app.fixture.household.id,
            request_id: "dashboard-taper-preview".into(),
        },
        None,
    )
    .await
    .unwrap();
    let midnight = today
        .and_time(chrono::NaiveTime::MIN)
        .and_utc()
        .with_timezone(&chrono_tz::UTC);
    let preview = med_tracker::models::care::doses::browser_preview(
        &tenant,
        app.fixture.medication.id,
        "schedule",
        &taper.id.to_string(),
        midnight,
    )
    .await
    .unwrap();
    assert!(preview.available);
    assert_eq!(
        row["dose"],
        format!("{} {}", preview.amount.unwrap(), preview.unit.unwrap())
    );
    assert!(matches!(
        med_tracker::models::care::doses::browser_preview(
            &tenant,
            app.fixture.medication.id,
            "schedule",
            "../invalid",
            midnight,
        )
        .await,
        Err(med_tracker::models::errors::OperationError::NotFound)
    ));
    tenant.commit().await.unwrap();
    take(
        &app,
        None,
        Some(taper.id),
        3,
        chrono::Utc::now().naive_utc(),
    )
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let data = snapshot(&app).await;
    let taken = data["completed"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["source_type"] == "schedule" && row["source_id"] == taper.id)
        .unwrap();
    assert_eq!(taken["dose"], "3 tablets");
    app.close().await;
}

#[tokio::test]
async fn dashboard_preserves_legacy_as_needed_sources_and_excludes_them_from_metrics() {
    let app = Application::new().await;
    let mut legacy = schedule(&app, 0, json!({}));
    legacy.frequency = Set(Some("As needed".into()));
    let legacy = legacy.insert(&app.fixture.admin).await.unwrap();
    let data = snapshot(&app).await;
    assert!(
        data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["source_id"] == legacy.id && row["as_needed"] == true)
    );
    assert_eq!(data["due_now"], 0);
    assert_eq!(data["tasks_left"], 0);
    let mut updated = legacy.clone().into_active_model();
    updated.frequency = Set(Some("daily".into()));
    updated.schedule_config = Set(json!({"as_needed": true}));
    updated.update(&app.fixture.admin).await.unwrap();
    let data = snapshot(&app).await;
    assert!(
        data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["source_id"] == legacy.id && row["as_needed"] == true)
    );
    app.close().await;
}

#[tokio::test]
async fn dashboard_stock_uses_the_selected_dosage_without_exposing_recording_options() {
    use med_tracker::models::{
        care::treatments,
        entities::{dosage, medication},
    };

    let app = Application::new().await;
    let now = chrono::Utc::now().naive_utc();
    let option = dosage::ActiveModel {
        household_id: Set(app.fixture.household.id),
        medication_id: Set(app.fixture.medication.id),
        amount: Set(Decimal::new(2, 0)),
        unit: Set("tablet".into()),
        current_supply: Set(Some(Decimal::TEN)),
        frequency: Set("daily".into()),
        default_dose_cycle: Set(0),
        default_max_daily_doses: Set(4),
        default_min_hours_between_doses: Set(Decimal::ZERO),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let mut source = schedule(&app, 0, json!({"times":["00:00"]}));
    source.source_dosage_option_id = Set(Some(option.id));
    let source = source.insert(&app.fixture.admin).await.unwrap();
    let mut sibling = option.clone().into_active_model();
    sibling.id = sea_orm::ActiveValue::NotSet;
    sibling.description = Set(Some("Second option".into()));
    sibling.portable_id = Set(uuid::Uuid::new_v4().to_string());
    let sibling = sibling.insert(&app.fixture.admin).await.unwrap();
    let token = app.token().await;
    let base = format!(
        "{}/api/v1/households/{}",
        app.origin, app.fixture.household.id
    );
    let reservation = app
        .client
        .post(format!(
            "{base}/medications/{}/stock_allocations",
            app.fixture.medication.id
        ))
        .bearer_auth(&token)
        .json(&json!({"stock_allocation": {
            "submission_id": uuid::Uuid::new_v4(),
            "person_id": app.fixture.account.person_id,
            "dosage_id": sibling.id,
            "stock_unit": "tablet",
            "quantity": "1"
        }}))
        .send()
        .await
        .unwrap();
    Application::assert_status(reservation, 201).await;
    for (supply, expected) in [(Decimal::TEN, true), (Decimal::ZERO, false)] {
        let mut selected = option.clone().into_active_model();
        selected.current_supply = Set(Some(supply));
        selected.update(&app.fixture.admin).await.unwrap();
        let response = app
            .client
            .get(format!("{base}/schedules/{}", source.id))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        let schedule = Application::assert_status(response, 200).await;
        assert!(schedule["data"].get("source_dosage_option_id").is_none());
        assert_eq!(schedule["data"]["has_source_dosage_option"], true);
        let choices = &schedule["data"]["eligible_stock_medication_ids"];
        assert_eq!(
            choices,
            &if expected {
                json!([app.fixture.medication.id])
            } else {
                json!([])
            }
        );
        let tenant = access::begin(
            &app.context.db,
            &HouseholdScope {
                actor: Actor {
                    account_id: app.fixture.account.id,
                },
                household_id: app.fixture.household.id,
                request_id: "dashboard-visible-stock".into(),
            },
            app.context.config.settings.as_ref(),
        )
        .await
        .unwrap();
        let (projected, _) = treatments::lifecycle::read(&tenant, &source.id.to_string())
            .await
            .unwrap();
        let mut visible = projected.data;
        assert!(visible.source.can_record);
        visible.source.can_record = false;
        visible.source.eligible_stock_medication_ids.clear();
        let schedules = [visible];
        let medication = access::medication_scope(&tenant)
            .filter(medication::Column::Id.eq(app.fixture.medication.id))
            .one(tenant.transaction())
            .await
            .unwrap()
            .unwrap();
        let medicines = std::collections::HashMap::from([(medication.id, &medication)]);
        let stock = treatments::dashboard_stock(&tenant, &schedules, &[], &medicines)
            .await
            .unwrap();
        assert_eq!(stock.schedules.get(&source.id), Some(&expected));
        assert!(!schedules[0].source.can_record);
        assert!(schedules[0].source.eligible_stock_medication_ids.is_empty());
        tenant.commit().await.unwrap();
    }
    app.close().await;
}

#[tokio::test]
async fn dashboard_participant_recordability_does_not_mean_stock_availability() {
    let app = Application::new().await;
    let mut membership = app.fixture.membership.clone().into_active_model();
    membership.role = Set("member".into());
    membership.update(&app.fixture.admin).await.unwrap();
    let mut grant = app.fixture.grant.clone().into_active_model();
    grant.access_level = Set("view".into());
    grant.update(&app.fixture.admin).await.unwrap();
    let data = snapshot(&app).await;
    let row = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["source_id"] == app.fixture.assignment.id)
        .unwrap();
    assert_eq!(row["status"], "available");
    assert_eq!(row["can_record"], true);
    assert_eq!(row["stock_ids"], json!([app.fixture.medication.id]));
    assert_eq!(data["people"].as_array().unwrap().len(), 3);
    let mut medication = app.fixture.medication.clone().into_active_model();
    medication.current_supply = Set(Some(Decimal::ZERO));
    medication.update(&app.fixture.admin).await.unwrap();
    let data = snapshot(&app).await;
    let row = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["source_id"] == app.fixture.assignment.id)
        .unwrap();
    assert_eq!(row["status"], "out_of_stock");
    assert_eq!(row["can_record"], false);
    assert_eq!(row["stock_ids"], json!([]));
    let takes = medication_takes::Entity::find()
        .filter(medication_takes::Column::HouseholdId.eq(app.fixture.household.id))
        .count(&app.fixture.admin)
        .await
        .unwrap();
    assert_eq!(takes, 0);

    let mut membership = app.fixture.membership.clone().into_active_model();
    membership.status = Set("revoked".into());
    membership.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
    membership.permissions_version = Set(app.fixture.membership.permissions_version + 1);
    membership.update(&app.fixture.admin).await.unwrap();
    assert!(
        access::begin(
            &app.context.db,
            &HouseholdScope {
                actor: Actor {
                    account_id: app.fixture.account.id
                },
                household_id: app.fixture.household.id,
                request_id: "synthetic-dashboard-departed".into()
            },
            None
        )
        .await
        .is_err()
    );
    app.close().await;
}

#[tokio::test]
async fn dashboard_history_is_actual_today_takes_and_interval_work_remains() {
    let app = Application::new().await;
    let now = chrono::Utc::now().naive_utc();
    let mut assignment = app.fixture.assignment.clone().into_active_model();
    assignment.administration_kind = Set(0);
    assignment.max_daily_doses = Set(Some(1));
    assignment.dose_cycle = Set(Some(2));
    assignment.created_at = Set(now.checked_sub_months(chrono::Months::new(2)).unwrap());
    let assignment = assignment.update(&app.fixture.admin).await.unwrap();
    take(
        &app,
        Some(assignment.id),
        None,
        1,
        now - chrono::Duration::days(1),
    )
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    assert_eq!(
        snapshot(&app).await["completed"].as_array().unwrap().len(),
        0
    );
    take(
        &app,
        Some(assignment.id),
        None,
        3,
        chrono::Utc::now().naive_utc(),
    )
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let mut assignment = assignment.into_active_model();
    assignment.max_daily_doses = Set(None);
    assignment.update(&app.fixture.admin).await.unwrap();
    let mut interval = schedule(&app, 0, json!({}));
    interval.frequency = Set(Some("Every 2 hours".into()));
    interval.min_hours_between_doses = Set(Some(2));
    interval.max_daily_doses = Set(Some(4));
    let interval = interval.insert(&app.fixture.admin).await.unwrap();
    take(
        &app,
        None,
        Some(interval.id),
        1,
        chrono::Utc::now().naive_utc(),
    )
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let data = snapshot(&app).await;
    assert_eq!(data["completed"].as_array().unwrap().len(), 2);
    assert!(
        data["completed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["dose"] == "3 tablets")
    );
    assert!(
        data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["source_id"] == interval.id
                && row["outcome"] == "open"
                && row["status"] == "cooldown")
    );
    assert_eq!(data["tasks_left"], 3);
    app.close().await;
}

#[tokio::test]
async fn dashboard_focus_prioritises_available_work_over_future_routine_doses() {
    let app = Application::new().await;
    // Keep the routine dose in the future even when this runs at 23:59 UTC.
    let zone = if chrono::Utc::now().time() < chrono::NaiveTime::from_hms_opt(12, 0, 0).unwrap() {
        chrono_tz::UTC
    } else {
        "Etc/GMT+12".parse().unwrap()
    };
    let routine = schedule(&app, 0, json!({"times":["23:59"]}))
        .insert(&app.fixture.admin)
        .await
        .unwrap();

    let data = snapshot_in_zone(&app, zone).await;
    assert!(
        data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| { row["source_type"] == "schedule" && row["source_id"] == routine.id })
    );
    assert_eq!(data["next"]["source_type"], "person_medication");
    assert_eq!(data["next"]["source_id"], app.fixture.assignment.id);
    app.close().await;
}

#[tokio::test]
async fn dashboard_weekday_strings_agree_with_preview_and_recording() {
    let app = Application::new().await;
    let now = chrono::Utc::now();
    let weekday = now.format("%w").to_string();
    let config = json!({"weekdays":[format!(" {weekday} ")],"times":["00:00"]});
    let weekday_schedule = schedule(&app, 2, config)
        .insert(&app.fixture.admin)
        .await
        .unwrap();

    let data = snapshot(&app).await;
    assert!(
        data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["source_id"] == weekday_schedule.id && row["status"] == "available")
    );
    let tenant = access::begin(
        &app.context.db,
        &HouseholdScope {
            actor: Actor {
                account_id: app.fixture.account.id,
            },
            household_id: app.fixture.household.id,
            request_id: "dashboard-weekday-preview".into(),
        },
        None,
    )
    .await
    .unwrap();
    let preview = med_tracker::models::care::doses::browser_preview(
        &tenant,
        app.fixture.medication.id,
        "schedule",
        &weekday_schedule.id.to_string(),
        now.with_timezone(&chrono_tz::UTC),
    )
    .await
    .unwrap();
    assert!(preview.available);
    tenant.commit().await.unwrap();
    let mut body = shared_take_body(&app.fixture);
    body["medication_take"]["source_type"] = json!("schedule");
    body["medication_take"]["source_id"] = json!(weekday_schedule.id.to_string());
    body["medication_take"]["taken_at"] = json!(now.to_rfc3339());
    let response = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/medication_takes",
            app.origin, app.fixture.household.id
        ))
        .bearer_auth(app.token().await)
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status().as_u16(),
        201,
        "{}",
        response.text().await.unwrap()
    );
    assert_eq!(app.fixture.effect().await.0, 1);
    app.close().await;
}

async fn read_dashboard(
    tenant: &access::TenantTransaction,
    zone: chrono_tz::Tz,
    selected: Option<i64>,
    slug: &str,
    labels: &Value,
) -> Result<Value, med_tracker::models::errors::OperationError> {
    dashboard::read(tenant, zone, selected, slug)
        .await
        .map(|snapshot| snapshot.render(labels))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dashboard_keeps_the_actual_dose_when_history_changes_during_projection() {
    use crate::signed_in_page::{change_after_query, page_html};
    use med_tracker::models::entities::dose_occurrence;
    use sea_orm::TransactionTrait;
    use std::sync::atomic::Ordering;

    let app = Application::new().await;
    let source = schedule(&app, 0, json!({"times":["00:00","12:00","23:59"]}))
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let now = chrono::Utc::now().naive_utc();
    let day = now.date();
    let occurrence = dose_occurrence::ActiveModel {
        household_id: Set(app.fixture.household.id),
        schedule_id: Set(Some(source.id)),
        window_starts_on: Set(day),
        window_ends_on: Set(Some(day)),
        position: Set(2),
        scheduled_at: Set(Some(day.and_hms_opt(12, 0, 0).unwrap())),
        outcome: Set("not_taken".into()),
        resolved_at: Set(Some(now)),
        resolved_by_membership_id: Set(Some(app.fixture.membership.id)),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let actual = now.with_nanosecond(0).unwrap();
    let dose = take(&app, None, Some(source.id), 3, actual);
    let admin = app.fixture.admin.clone();
    let path = format!("/households/{}/dashboard", app.fixture.household.slug);
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (server, armed) = change_after_query(&app, "AS \"has_history\"", async move || {
        let tx = admin.begin().await.unwrap();
        let recorded = dose.clone().insert(&tx).await.unwrap();
        let mut changed = occurrence.clone().into_active_model();
        changed.outcome = Set("taken".into());
        changed.medication_take_id = Set(Some(recorded.id));
        changed.update(&tx).await.unwrap();
        tx.commit().await.unwrap();
    })
    .await;
    let initial = page_html(&server, &path, &cookie).await;
    assert!(initial.contains("2 tablets"));
    armed.store(true, Ordering::SeqCst);
    let html = page_html(&server, &path, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(html.contains("3 tablets"));
    assert!(html.contains(&actual.and_utc().to_rfc3339()));
    drop(server);
    app.close().await;
}
