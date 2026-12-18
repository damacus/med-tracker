//! Run against a disposable test database with the repository integration task.
//!
//! `rtk task test:integration TARGET=care_api FILTER=dashboard_occurrence_benchmark -- --run-ignored ignored-only --no-capture`
//!
//! Each size has its own synthetic household and 56 historical administrations
//! per source. A monthly limit and a seven-day cooldown on one assignment
//! exercise timing history alongside daily limits on other sources. The viewer
//! uses Europe/London, and schedules use America/New_York.
//!
//! Wall time covers the restricted tenant transaction, including scope setup,
//! the full dashboard read and commit or refusal. Fixture writes, boot, HTTP,
//! and rendering are outside the timed interval. Query telemetry comes from a
//! separate warmed runtime connection. Counts describe SQLx statement events,
//! including transaction and authority statements. Take rows are the result
//! rows returned by statements reading medication_takes, across the whole read.
//! Compare sequential runs using the same task, build profile and database setup.

use super::scenario::Scenario;
use super::*;
use chrono::{Duration, Utc};
use med_tracker::models::{
    _entities::{person_access_grants, person_medications, schedules},
    access::{self, Actor, HouseholdScope},
    care::dashboard,
    errors::OperationError,
};
use sea_orm::{ConnectOptions, Database, DatabaseConnection, TransactionTrait, prelude::Decimal};
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
    time::Instant,
};
use tracing::{
    Event, Subscriber,
    field::{Field, Visit},
    instrument::WithSubscriber,
};
use tracing_subscriber::{Layer, layer::Context, prelude::*};

const WARMUPS: usize = 8;
const SAMPLES: usize = 30;
const HISTORY_PER_SOURCE: i64 = 56;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Source {
    Assignment(i64),
    Schedule(i64),
}

#[derive(Clone, Copy, Default)]
struct Queries {
    statements: usize,
    take_selects: usize,
    take_rows: u64,
}

#[derive(Default)]
struct QueryFields {
    takes: bool,
    returned: u64,
}

impl Visit for QueryFields {
    fn record_str(&mut self, field: &Field, value: &str) {
        if matches!(field.name(), "db.statement" | "summary") {
            self.takes |= value.contains("FROM \"medication_takes\"");
        }
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        if field.name() == "rows_returned" {
            self.returned = value;
        }
    }

    fn record_debug(&mut self, _: &Field, _: &dyn std::fmt::Debug) {}
}

struct QueryCounter(Arc<Mutex<Queries>>);

impl<S: Subscriber> Layer<S> for QueryCounter {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        if event.metadata().target() != "sqlx::query" {
            return;
        }
        let mut fields = QueryFields::default();
        event.record(&mut fields);
        let mut totals = self.0.lock().unwrap();
        totals.statements += 1;
        if fields.takes {
            totals.take_selects += 1;
            totals.take_rows += fields.returned;
        }
    }
}

async fn read(
    app: &Application,
    db: &DatabaseConnection,
    scope: &HouseholdScope,
) -> Result<dashboard::Snapshot, OperationError> {
    let tenant = access::begin(db, scope, app.context.config.settings.as_ref()).await?;
    let snapshot = dashboard::read(
        &tenant,
        chrono_tz::Europe::London,
        None,
        &app.fixture.household.slug,
    )
    .await?;
    tenant.commit().await?;
    Ok(snapshot)
}

async fn seed(app: &Application, count: usize) -> BTreeSet<Source> {
    let fixture = &app.fixture;
    let now = Utc::now().naive_utc();
    let start = (now - Duration::days(60)).date();
    let transaction = fixture.admin.begin().await.unwrap();
    person_access_grants::Entity::delete_by_id(fixture.grant.id)
        .exec(&transaction)
        .await
        .unwrap();
    let mut first = fixture.assignment.clone().into_active_model();
    first.administration_kind = Set(1);
    first.dose_cycle = Set(Some(2));
    first.max_daily_doses = Set(Some(4));
    first.min_hours_between_doses = Set(Some(168));
    first.created_at = Set(start.and_time(chrono::NaiveTime::MIN));
    let first = first.update(&transaction).await.unwrap();
    transaction.commit().await.unwrap();

    let mut sources = BTreeSet::from([Source::Assignment(first.id)]);
    for index in 1..count {
        let medicine = fixture
            .medication(
                &format!("Synthetic benchmark medication {index}"),
                Decimal::TEN,
            )
            .await;
        let person_id = if index % 3 == 0 {
            fixture.minor.id
        } else {
            fixture.dependent.id
        };
        let source = if index % 2 == 0 {
            let assignment = person_medications::ActiveModel {
                household_id: Set(fixture.household.id),
                person_id: Set(person_id),
                medication_id: Set(medicine.id),
                position: Set(i32::try_from(index).unwrap()),
                active: Set(true),
                administration_kind: Set(1),
                max_daily_doses: Set(Some(4)),
                dose_amount: Set(Some(Decimal::ONE)),
                dose_unit: Set(Some("tablet".into())),
                portable_id: Set(uuid::Uuid::new_v4().to_string()),
                created_at: Set(start.and_time(chrono::NaiveTime::MIN)),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(&fixture.admin)
            .await
            .unwrap();
            Source::Assignment(assignment.id)
        } else {
            let schedule = schedules::ActiveModel {
                household_id: Set(fixture.household.id),
                person_id: Set(person_id),
                medication_id: Set(medicine.id),
                active: Set(true),
                start_date: Set(Some(start)),
                end_date: Set(Some(start + Duration::days(120))),
                dose_amount: Set(Some(Decimal::ONE)),
                dose_unit: Set(Some("tablet".into())),
                max_daily_doses: Set(Some(4)),
                origin_time_zone: Set(Some("America/New_York".into())),
                schedule_type: Set(0),
                schedule_config: Set(json!({"times": ["08:00", "20:00"]})),
                portable_id: Set(uuid::Uuid::new_v4().to_string()),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(&fixture.admin)
            .await
            .unwrap();
            Source::Schedule(schedule.id)
        };
        assert!(sources.insert(source));
    }

    for (index, source) in sources.iter().enumerate() {
        let (assignment, schedule) = match *source {
            Source::Assignment(id) => (Some(id), None),
            Source::Schedule(id) => (None, Some(id)),
        };
        let takes = (0..HISTORY_PER_SOURCE).map(|offset| {
            let taken_at = if index % 10 == 1 && offset == 0 {
                now
            } else {
                now - Duration::days(3 + offset)
            };
            medication_takes::ActiveModel {
                household_id: Set(fixture.household.id),
                person_medication_id: Set(assignment),
                schedule_id: Set(schedule),
                historical_entry: Set(true),
                dose_amount: Set(Some(Decimal::ONE)),
                dose_unit: Set(Some("tablet".into())),
                taken_at: Set(Some(taken_at)),
                portable_id: Set(uuid::Uuid::new_v4().to_string()),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
        });

        medication_takes::Entity::insert_many(takes)
            .exec(&fixture.admin)
            .await
            .unwrap();
    }
    sources
}

fn assert_visible(snapshot: dashboard::Snapshot, expected: &BTreeSet<Source>) {
    let data = snapshot.render(&json!({}));
    let actual = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let id = row["source_id"].as_i64().unwrap();
            match row["source_type"].as_str().unwrap() {
                "schedule" => Source::Schedule(id),
                "person_medication" => Source::Assignment(id),
                kind => panic!("unexpected dashboard source type {kind}"),
            }
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(&actual, expected);
}

fn assert_result(
    result: Result<dashboard::Snapshot, OperationError>,
    expected: Option<&BTreeSet<Source>>,
) {
    match expected {
        Some(sources) => assert_visible(result.unwrap(), sources),
        None => assert!(matches!(result, Err(OperationError::Forbidden))),
    }
}

async fn measure(
    app: &Application,
    counted_db: &DatabaseConnection,
    scope: &HouseholdScope,
    authority: &str,
    count: usize,
    expected: Option<&BTreeSet<Source>>,
) {
    for _ in 0..WARMUPS {
        assert_result(read(app, &app.context.db, scope).await, expected);
    }
    let mut times = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let started = Instant::now();
        let result = read(app, &app.context.db, scope).await;
        times.push(started.elapsed().as_secs_f64() * 1000.0);
        assert_result(result, expected);
    }
    times.sort_unstable_by(f64::total_cmp);
    let median = (times[(SAMPLES - 1) / 2] + times[SAMPLES / 2]) / 2.0;
    let p95 = times[(SAMPLES * 95).div_ceil(100) - 1];

    assert_result(read(app, counted_db, scope).await, expected);
    let queries = Arc::new(Mutex::new(Queries::default()));
    let subscriber = tracing_subscriber::registry().with(QueryCounter(queries.clone()));
    let result = read(app, counted_db, scope)
        .with_subscriber(subscriber)
        .await;
    assert_result(result, expected);
    let queries = *queries.lock().unwrap();
    assert!(
        queries.statements > 0,
        "SQLx query telemetry was not captured"
    );
    if expected.is_some() {
        assert!(queries.take_selects > 0 && queries.take_rows > 0);
    } else {
        assert_eq!(queries.take_selects, 0);
    }
    println!(
        "{count},{authority},{SAMPLES},{median:.3},{p95:.3},{},{},{}",
        queries.statements, queries.take_selects, queries.take_rows
    );
}

#[tokio::test]
#[ignore = "explicit synthetic performance benchmark"]
async fn dashboard_occurrence_benchmark() {
    println!("sources,authority,samples,p50_ms,p95_ms,statements,take_selects,take_rows");
    for count in [10, 50, 100] {
        let app = Application::new().await;
        let expected = seed(&app, count).await;
        let mut options = ConnectOptions::new(&app.fixture.runtime_uri);
        let logging_level = options.get_sqlx_logging_level();
        options
            .min_connections(1)
            .max_connections(1)
            .sqlx_logging(true)
            .sqlx_slow_statements_logging_settings(
                logging_level,
                std::time::Duration::from_secs(1),
            );
        let counted_db = Database::connect(options).await.unwrap();

        let mut membership = app.fixture.membership.clone().into_active_model();
        membership.role = Set("owner".into());
        membership.update(&app.fixture.admin).await.unwrap();
        let member_identity = Scenario::new().await;
        let now = Utc::now().naive_utc();
        let member = household_memberships::ActiveModel {
            household_id: Set(app.fixture.household.id),
            person_id: Set(member_identity.account.person_id),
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
        let member_scope = HouseholdScope {
            actor: Actor {
                account_id: member_identity.account.id,
            },
            ..app.fixture.scope()
        };
        let owner_scope = app.fixture.scope();
        measure(
            &app,
            &counted_db,
            &owner_scope,
            "owner",
            count,
            Some(&expected),
        )
        .await;

        measure(
            &app,
            &counted_db,
            &member_scope,
            "member",
            count,
            Some(&expected),
        )
        .await;

        let tenant = access::begin(
            &app.context.db,
            &member_scope,
            app.context.config.settings.as_ref(),
        )
        .await
        .unwrap();
        let mut membership = member.clone().into_active_model();
        membership.status = Set("revoked".into());
        membership.revoked_at = Set(Some(Utc::now().naive_utc()));
        membership.permissions_version = Set(member.permissions_version + 1);
        membership.update(&app.fixture.admin).await.unwrap();
        assert!(matches!(
            dashboard::read(
                &tenant,
                chrono_tz::Europe::London,
                None,
                &app.fixture.household.slug,
            )
            .await,
            Err(OperationError::Forbidden),
        ));
        tenant.rollback().await.unwrap();
        measure(&app, &counted_db, &member_scope, "revoked", count, None).await;

        counted_db.close().await.unwrap();
        member_identity.close().await;
        app.close().await;
    }
}

#[tokio::test]
async fn current_linked_dashboard_reads_do_not_lock_or_scale_per_schedule() {
    use med_tracker::models::entities::household;
    use sea_orm::QuerySelect;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let mut app = Application::new().await;
    let token = app.token().await;
    let scope = app.fixture.scope();
    let cookie = platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email).await;
    let path = format!("/households/{}/dashboard", app.fixture.household.slug);
    let now = Utc::now().date_naive();
    let reads = Arc::new(AtomicUsize::new(0));
    let observed = reads.clone();
    app.context.db.set_metric_callback(move |info| {
        if info.statement.sql.starts_with("SELECT ") {
            observed.fetch_add(1, Ordering::Relaxed);
        }
    });
    let mut baseline = None;
    for index in 1..=6 {
        let medicine = app
            .fixture
            .medication(&format!("Linked benchmark {index}"), Decimal::TEN)
            .await;
        let response=app.client.post(format!("{}/api/v1/households/{}/schedules",app.origin,app.fixture.household.id))
            .bearer_auth(&token).json(&json!({"schedule":{
                "person_id":app.fixture.account.person_id.to_string(),"medication_id":medicine.id.to_string(),
                "dose_amount":"1","dose_unit":"tablet","start_date":now-Duration::days(2),"end_date":now+Duration::days(2),
                "schedule_type":"prn","schedule_config":{},"dose_cycle":"daily"
            }})).send().await.unwrap();
        let result = Application::assert_status(response, 201).await;
        let id = result["data"]["id"].as_i64().unwrap();
        assert!(
            schedules::Entity::find_by_id(id)
                .one(&app.fixture.admin)
                .await
                .unwrap()
                .unwrap()
                .person_schedule_id
                .is_some()
        );
        if index != 1 && index != 6 {
            continue;
        }
        let lock = app.fixture.admin.begin().await.unwrap();
        household::Entity::find_by_id(app.fixture.household.id)
            .lock_exclusive()
            .one(&lock)
            .await
            .unwrap()
            .unwrap();
        reads.store(0, Ordering::Relaxed);
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            read(&app, &app.context.db, &scope),
        )
        .await;
        lock.rollback().await.unwrap();
        let snapshot = result
            .expect("dashboard waited on the household write lock")
            .unwrap();
        let statements = reads.load(Ordering::Relaxed);
        assert!(statements > 0);
        assert_eq!(*baseline.get_or_insert(statements), statements);
        assert!(
            snapshot.render(&json!({}))["rows"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["source_type"] == "schedule" && row["source_id"] == id)
        );
        let started = Instant::now();
        let (_, html) = platform::form_page(&app, &cookie, &path).await;
        println!(
            "linked={index} model_selects={statements} full_http_ms={:.3}",
            started.elapsed().as_secs_f64() * 1000.0
        );
        assert!(html.contains(&format!("record_source_id={id}&")));
        assert!(!html.contains("dashboard-insights"));
    }
    app.close().await;
}
