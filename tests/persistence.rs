#[path = "support/clinical_fixture.rs"]
mod clinical_fixture;
#[path = "support/fixtures.rs"]
pub mod fixtures;
#[path = "support/scenario.rs"]
pub mod scenario;
use futures_util::FutureExt;
use loco_rs::prelude::ConnectionTrait;
use migration::MigratorTrait;

#[tokio::test]
async fn platform_bootstrap_requires_operator_and_audits_only_the_first_verified_admin() {
    use med_tracker::models::{
        entities::{account, membership, platform_admin, version},
        platform::bootstrap::appoint,
    };
    use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};
    let fixture = scenario::Scenario::new().await;
    let other = scenario::Scenario::new().await;
    let email = &fixture.account.email;
    let audit = || {
        version::Entity::find()
            .filter(version::Column::ItemId.eq(fixture.account.id))
            .filter(version::Column::Event.eq("platform/administrator/bootstrapped"))
    };
    assert!(
        appoint(&fixture.runtime, email, "owner", "Initial installation")
            .await
            .is_err()
    );
    assert!(
        appoint(&fixture.admin, email, "", "Initial installation")
            .await
            .is_err()
    );
    account::Entity::update_many()
        .col_expr(
            account::Column::Active,
            sea_orm::sea_query::Expr::value(false),
        )
        .filter(account::Column::Id.eq(fixture.account.id))
        .exec(&fixture.admin)
        .await
        .unwrap();
    assert!(
        appoint(&fixture.admin, email, "owner", "Initial installation")
            .await
            .is_err()
    );
    account::Entity::update_many()
        .col_expr(
            account::Column::Active,
            sea_orm::sea_query::Expr::value(true),
        )
        .filter(account::Column::Id.eq(fixture.account.id))
        .exec(&fixture.admin)
        .await
        .unwrap();
    account::Entity::update_many()
        .col_expr(account::Column::Status, sea_orm::sea_query::Expr::value(1))
        .filter(account::Column::Id.eq(fixture.account.id))
        .exec(&fixture.admin)
        .await
        .unwrap();
    assert!(
        appoint(&fixture.admin, email, "owner", "Initial installation")
            .await
            .is_err()
    );
    account::Entity::update_many()
        .col_expr(account::Column::Status, sea_orm::sea_query::Expr::value(2))
        .filter(account::Column::Id.eq(fixture.account.id))
        .exec(&fixture.admin)
        .await
        .unwrap();
    assert_eq!(audit().count(&fixture.admin).await.unwrap(), 0);
    let (first, second) = tokio::join!(
        appoint(&fixture.admin, email, "owner", "Initial installation"),
        appoint(&fixture.admin, email, "owner", "Initial installation")
    );
    assert_ne!(first.unwrap(), second.unwrap());
    let row = audit().one(&fixture.admin).await.unwrap().unwrap();
    assert_eq!(audit().count(&fixture.admin).await.unwrap(), 1);
    assert_eq!(row.audit_context["operator"], "owner");
    assert_eq!(row.audit_context["reason"], "Initial installation");
    assert!(row.whodunnit.is_none());
    assert!(
        appoint(
            &fixture.admin,
            &other.account.email,
            "owner",
            "Another admin"
        )
        .await
        .is_err()
    );
    assert_eq!(
        membership::Entity::find_by_id(fixture.membership.id)
            .one(&fixture.admin)
            .await
            .unwrap()
            .unwrap()
            .role,
        fixture.membership.role
    );
    platform_admin::Entity::delete_many()
        .filter(platform_admin::Column::AccountId.eq(fixture.account.id))
        .exec(&fixture.admin)
        .await
        .unwrap();
    other.close().await;
    fixture.close().await;
}

#[tokio::test]
async fn person_avatar_upgrade_preserves_assignments_and_photos() {
    use med_tracker::models::_entities::{accounts, people};
    use migration::provision::{Access, provision};
    use sea_orm::{
        Database, EntityTrait, Set,
        sea_query::{Expr, ExprTrait, Query},
    };

    schema_case(async {
        let db = restored_database().await;
        let previous_count = migration::Migrator::migrations()
            .iter()
            .position(|migration| migration.name() == "m20261212_000045_shared_named_slot_cap")
            .unwrap()
            + 1;
        migration::Migrator::up(&db, Some(u32::try_from(previous_count).unwrap()))
            .await
            .unwrap();
        fixtures::seed_persistence(&db).await;
        let photo = Query::insert()
            .into_table("account_avatars")
            .columns([
                "account_id",
                "key",
                "content_type",
                "service_name",
                "byte_size",
                "checksum",
            ])
            .values_panic([
                71001_i64.into(),
                "synthetic-retained-photo".into(),
                "image/png".into(),
                "s3".into(),
                1_i64.into(),
                "synthetic".into(),
            ])
            .to_owned();
        db.execute_raw(db.get_database_backend().build(&photo))
            .await
            .unwrap();

        let mut uri =
            url::Url::parse(&std::env::var("MEDTRACKER_TEST_SETUP_DATABASE_URL").unwrap()).unwrap();
        let update_user = format!("avatar_update_{}", uuid::Uuid::new_v4().simple());
        provision(&db, &update_user, "password", Access::Update)
            .await
            .unwrap();
        uri.set_username(&update_user).unwrap();
        uri.set_password(Some("password")).unwrap();
        let result = std::panic::AssertUnwindSafe(async {
            let update = Database::connect(uri.to_string()).await.unwrap();
            migration::Migrator::up(&update, None).await.unwrap();

            let assignments = Query::select()
                .columns(["id", "avatar_key"])
                .from("people")
                .order_by("id", sea_orm::sea_query::Order::Asc)
                .to_owned();
            let assigned = db
                .query_all_raw(db.get_database_backend().build(&assignments))
                .await
                .expect("people created before the upgrade have an avatar key");
            assert_eq!(assigned.len(), 3);
            let keys = |rows: Vec<sea_orm::QueryResult>| {
                rows.into_iter()
                    .map(|row| row.try_get::<i32>("", "avatar_key").unwrap())
                    .collect::<Vec<_>>()
            };
            let mut expected = keys(assigned);
            assert!(expected.iter().all(|key| (1..=9).contains(key)));

            let explicit = Query::update()
                .table("people")
                .value("avatar_key", 4)
                .and_where(Expr::col("id").eq(73002_i64))
                .to_owned();
            db.execute_raw(db.get_database_backend().build(&explicit))
                .await
                .unwrap();
            expected[1] = 4;
            migration::Migrator::up(&update, None).await.unwrap();
            let after_retry = db
                .query_all_raw(db.get_database_backend().build(&assignments))
                .await
                .unwrap();
            assert_eq!(keys(after_retry), expected);
            let photo = Query::select()
                .column("key")
                .from("account_avatars")
                .and_where(Expr::col("account_id").eq(71001_i64))
                .to_owned();
            let photo = db
                .query_one_raw(db.get_database_backend().build(&photo))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                photo.try_get::<String>("", "key").unwrap(),
                "synthetic-retained-photo"
            );

            let now = chrono::Utc::now();
            let new_person = people::Entity::insert(people::ActiveModel {
                name: Set("Synthetic new adult".into()),
                person_type: Set(0),
                has_capacity: Set(true),
                created_at: Set(now.naive_utc()),
                updated_at: Set(now.naive_utc()),
                ..Default::default()
            })
            .exec_with_returning(&db)
            .await
            .unwrap();
            let assigned = new_person.avatar_key;
            assert!((1..=9).contains(&assigned));
            accounts::Entity::insert(accounts::ActiveModel {
                person_id: Set(new_person.id),
                email: Set("avatar-link@example.test".into()),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            })
            .exec(&db)
            .await
            .unwrap();
            let linked = people::Entity::find_by_id(new_person.id)
                .one(&db)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(linked.avatar_key, assigned);
            update.close().await.unwrap();
        })
        .catch_unwind()
        .await;
        // SeaQuery has no DROP ROLE statement; update_user contains only a fixed prefix and a UUID.
        db.execute_unprepared(&format!("DROP ROLE {update_user}"))
            .await
            .unwrap();
        db.close().await.unwrap();
        if let Err(payload) = result {
            std::panic::resume_unwind(payload);
        }
    })
    .await;
}

#[tokio::test]
async fn health_timeline_upgrade_preserves_an_intended_day_without_a_legacy_zone() {
    use med_tracker::models::_entities::medication_dose_occurrences;
    use migration::provision::{Access, provision};
    use sea_orm::{
        ActiveModelTrait, Database, Set, TransactionTrait,
        sea_query::{Expr, ExprTrait, Func, Query},
    };

    schema_case(async {
        let db = restored_database().await;
        let timeline = migration::Migrator::migrations()
            .iter()
            .position(|migration| migration.name() == "m20261217_000054_personal_health_timeline")
            .unwrap();
        migration::Migrator::up(&db, Some(u32::try_from(timeline).unwrap()))
            .await
            .unwrap();
        let fixture = scenario::Scenario::new().await;
        let medicine = fixture
            .medication(
                "Synthetic legacy timeline medicine",
                sea_orm::prelude::Decimal::new(10, 0),
            )
            .await;
        let assignment = fixture.personal_assignment(medicine.id, 0).await;
        let due = "2026-12-11T23:30:00"
            .parse::<chrono::NaiveDateTime>()
            .unwrap();
        let intended_day = due.date().succ_opt().unwrap();
        let refusal = medication_dose_occurrences::ActiveModel {
            household_id: Set(fixture.household.id),
            person_medication_id: Set(Some(assignment.id)),
            portable_id: Set(uuid::Uuid::new_v4().to_string()),
            scheduled_at: Set(Some(due)),
            window_starts_on: Set(intended_day),
            window_ends_on: Set(Some(intended_day)),
            position: Set(1),
            outcome: Set("not_taken".into()),
            resolved_at: Set(Some(due)),
            resolved_by_membership_id: Set(Some(fixture.membership.id)),
            created_at: Set(due),
            updated_at: Set(due),
            ..Default::default()
        }
        .insert(&fixture.admin)
        .await
        .unwrap();
        let update_user = format!("timeline_update_{}", uuid::Uuid::new_v4().simple());
        provision(&db, &update_user, "password", Access::Update)
            .await
            .unwrap();
        let mut uri =
            url::Url::parse(&std::env::var("MEDTRACKER_TEST_SETUP_DATABASE_URL").unwrap()).unwrap();
        uri.set_username(&update_user).unwrap();
        uri.set_password(Some("password")).unwrap();
        let upgrade = std::panic::AssertUnwindSafe(async {
            let update = Database::connect(uri.to_string()).await.unwrap();
            migration::Migrator::up(&update, None).await.unwrap();
            update.close().await.unwrap();
            let reader = fixture.runtime.begin().await.unwrap();
            let backend = reader.get_database_backend();
            for (setting, id) in [
                ("med_tracker.current_account_id", fixture.account.id),
                (
                    "med_tracker.care_history_subject_id",
                    fixture.account.person_id,
                ),
            ] {
                let scope = Query::select()
                    .expr(Func::cust("pg_catalog.set_config").args([
                        Expr::val(setting),
                        Expr::val(id.to_string()),
                        Expr::val(true),
                    ]))
                    .to_owned();
                reader.execute_raw(backend.build(&scope)).await.unwrap();
            }
            let old_row = Query::select()
                .columns(["day", "sort_at", "zone"])
                .from("personal_timeline_rows")
                .and_where(Expr::col("id").eq(refusal.id))
                .and_where(Expr::col("kind").eq(4))
                .to_owned();
            let projected = reader
                .query_one_raw(backend.build(&old_row))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                projected.try_get::<chrono::NaiveDate>("", "day").unwrap(),
                intended_day
            );
            assert_eq!(
                projected
                    .try_get::<chrono::NaiveDateTime>("", "sort_at")
                    .unwrap(),
                due
            );
            assert_eq!(projected.try_get::<String>("", "zone").unwrap(), "UTC");
            reader.rollback().await.unwrap();
        })
        .catch_unwind()
        .await;
        db.execute_unprepared(&format!("DROP ROLE {update_user}"))
            .await
            .unwrap();
        fixture.close().await;
        db.close().await.unwrap();
        if let Err(payload) = upgrade {
            std::panic::resume_unwind(payload);
        }
    })
    .await;
}

#[tokio::test]
async fn household_ai_consent_upgrade_and_new_households_default_off() {
    schema_case(async {
        use med_tracker::models::_entities::households;
        use migration::SchemaManager;
        use sea_orm::EntityTrait;
        use sea_orm::sea_query::Table;

        let db = restored_database().await;
        let position = migration::Migrator::migrations()
            .iter()
            .position(|migration| migration.name() == "m20261111_000037_household_ai_consent")
            .unwrap();
        migration::Migrator::up(&db, Some(u32::try_from(position).unwrap()))
            .await
            .unwrap();
        let existing = scenario::Scenario::new().await;
        let manager = SchemaManager::new(&db);
        manager
            .alter_table(
                Table::alter()
                    .table("households")
                    .drop_column("ai_suggestions_enabled")
                    .to_owned(),
            )
            .await
            .unwrap();
        migration::Migrator::up(&db, None).await.unwrap();
        let row = households::Entity::find_by_id(existing.household.id)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::to_value(row).unwrap()["ai_suggestions_enabled"],
            false
        );
        let new = scenario::Scenario::new().await;
        assert_eq!(
            serde_json::to_value(&new.household).unwrap()["ai_suggestions_enabled"],
            false
        );
        new.close().await;
        existing.close().await;
        db.close().await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn medication_barcode_upgrade_preserves_rows_and_household_uniqueness() {
    schema_case(async {
        use med_tracker::models::_entities::medications;
        use migration::SchemaManager;
        use sea_orm::sea_query::{ConditionalStatement, Expr, ExprTrait, Index};
        use sea_orm::{ActiveModelTrait, EntityTrait, Set, prelude::Decimal};

        let db = restored_database().await;
        let upgrade_position = migration::Migrator::migrations()
            .iter()
            .position(|migration| {
                migration.name() == "m20261111_000036_household_medication_barcodes"
            })
            .unwrap();
        migration::Migrator::up(&db, Some(u32::try_from(upgrade_position).unwrap()))
            .await
            .unwrap();
        let manager = SchemaManager::new(&db);
        manager
            .drop_index(
                Index::drop()
                    .name("index_medications_on_barcode")
                    .table("medications")
                    .to_owned(),
            )
            .await
            .unwrap();
        manager
            .create_index(
                Index::create()
                    .name("index_medications_on_barcode")
                    .table("medications")
                    .unique()
                    .col("barcode")
                    .and_where(Expr::col("barcode").is_not_null())
                    .and_where(Expr::col("barcode").ne(""))
                    .to_owned(),
            )
            .await
            .unwrap();

        let first = scenario::Scenario::new().await;
        let second = scenario::Scenario::new().await;
        let first_medication = first
            .medication("Synthetic first tablets", Decimal::ZERO)
            .await;
        let second_medication = second
            .medication("Synthetic second tablets", Decimal::ZERO)
            .await;
        let spare = first
            .medication("Synthetic spare tablets", Decimal::ZERO)
            .await;
        let barcode = format!("2{:012}", first.household.id);
        let original = medications::ActiveModel {
            id: Set(first_medication.id),
            barcode: Set(Some(barcode.clone())),
            ..Default::default()
        }
        .update(&db)
        .await
        .unwrap();

        migration::Migrator::up(&db, None).await.unwrap();
        let preserved = medications::Entity::find_by_id(original.id)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(preserved, original);
        let shared = medications::ActiveModel {
            id: Set(second_medication.id),
            barcode: Set(Some(barcode.clone())),
            ..Default::default()
        }
        .update(&db)
        .await
        .unwrap();
        assert_eq!(shared.barcode, original.barcode);
        assert_ne!(shared.household_id, original.household_id);

        let error = medications::ActiveModel {
            id: Set(spare.id),
            barcode: Set(Some(barcode)),
            ..Default::default()
        }
        .update(&db)
        .await
        .unwrap_err();
        assert!(
            matches!(error.sql_err(), Some(sea_orm::SqlErr::UniqueConstraintViolation(name))
            if name.contains("index_medications_on_barcode"))
        );
        first.close().await;
        second.close().await;
        db.close().await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn fixture_slices_preserve_baseline_and_care_memberships() {
    schema_case(async {
        use med_tracker::models::_entities::{accounts, household_memberships, medications};
        use sea_orm::{EntityTrait, PaginatorTrait};

        let db = restored_database().await;
        migration::Migrator::up(&db, None).await.unwrap();
        fixtures::seed_persistence(&db).await;
        let account = accounts::Entity::find_by_id(71001)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(account.status, 1);
        assert_eq!(
            household_memberships::Entity::find()
                .count(&db)
                .await
                .unwrap(),
            1
        );
        assert!(account.active);
        fixtures::seed_care_doses(&db).await;
        assert_eq!(
            accounts::Entity::find_by_id(71001)
                .one(&db)
                .await
                .unwrap()
                .unwrap()
                .status,
            2
        );
        assert_eq!(
            household_memberships::Entity::find()
                .count(&db)
                .await
                .unwrap(),
            3
        );
        assert_eq!(accounts::Entity::find().count(&db).await.unwrap(), 1);
        assert_eq!(medications::Entity::find().count(&db).await.unwrap(), 1);
        db.close().await.unwrap();
    })
    .await
}

async fn restored_database() -> loco_rs::prelude::DatabaseConnection {
    let verified = scenario::setup_connection().await;
    verified.close().await.unwrap();
    let mut options = migration::sea_orm::ConnectOptions::new(
        std::env::var("MEDTRACKER_TEST_SETUP_DATABASE_URL").unwrap(),
    );
    options.min_connections(1).max_connections(1);
    migration::sea_orm::Database::connect(options)
        .await
        .unwrap()
}

async fn reset_schema(migrate: bool) {
    let db = scenario::setup_connection().await;
    // SeaQuery's SchemaStatement and SeaORM's SchemaManager cannot express
    // PostgreSQL DROP SCHEMA CASCADE. Only whole-run exclusive tests use this
    // exception, after setup_connection verifies the UUID database owner marker.
    db.execute_unprepared(
        "DROP SCHEMA IF EXISTS public CASCADE; DROP SCHEMA IF EXISTS med_tracker CASCADE; CREATE SCHEMA public AUTHORIZATION pg_database_owner; GRANT USAGE ON SCHEMA public TO PUBLIC",
    )
    .await
    .unwrap();
    if migrate {
        migration::Migrator::up(&db, None).await.unwrap();
    }
    db.close().await.unwrap();
}

async fn schema_case<T>(body: impl std::future::Future<Output = T>) -> T {
    reset_schema(false).await;
    let result = std::panic::AssertUnwindSafe(body).catch_unwind().await;
    reset_schema(true).await;
    match result {
        Ok(value) => value,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

async fn ledger_rows(db: &loco_rs::prelude::DatabaseConnection) -> Vec<(String, i64)> {
    db.query_all_raw(migration::sea_orm::Statement::from_string(
        migration::sea_orm::DbBackend::Postgres,
        "SELECT version, applied_at FROM public.seaql_migrations ORDER BY version",
    ))
    .await
    .unwrap()
    .into_iter()
    .map(|row| {
        (
            row.try_get("", "version").unwrap(),
            row.try_get("", "applied_at").unwrap(),
        )
    })
    .collect()
}

#[tokio::test]
async fn fresh_database_is_created_by_loco_migrations() {
    schema_case(async {
        let db = restored_database().await;
        migration::Migrator::up(&db, None)
            .await
            .expect("Loco must build an empty database without a schema import");
        let ledger = ledger_rows(&db).await;
        assert!(!ledger.is_empty());
        assert!(
            ledger
                .iter()
                .any(|row| row.0 == "m20261102_000029_nhs_dmd_import_trace_id")
        );
        migration::Migrator::up(&db, None).await.unwrap();
        assert_eq!(ledger_rows(&db).await, ledger);
        db.close().await.unwrap();
    })
    .await
}

#[tokio::test]
async fn adoption_fact_backfill_indexes_pre_existing_linked_take_evidence_idempotently() {
    schema_case(async {
        use med_tracker::models::_entities::{
            medication_takes, medications, person_schedules, schedules,
            shared_schedule_adoption_facts, shared_schedule_administrations,
            shared_schedule_executions, shared_schedule_states, versions,
        };
        use sea_orm::{
            ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, PaginatorTrait,
            QueryFilter, QuerySelect, prelude::Decimal,
        };
        let db = restored_database().await;
        // Apply through m20261029_000024_live_adoption_history, leaving the
        // frozen-evidence and backfill migrations pending.
        migration::Migrator::up(&db, Some(23)).await.unwrap();
        fixtures::seed_persistence(&db).await;
        fixtures::seed_care_doses(&db).await;
        // SeaORM/SeaQuery cannot toggle validation triggers. These seed writes
        // emulate pre-feature rows that runtime paths originally wrote under
        // tenant authority, so the runtime guards are paused exactly around the
        // fixture statements and restored before the pending migrations run.
        db.execute_unprepared(
            "ALTER TABLE public.schedules DISABLE TRIGGER shared_execution_guard;\
             ALTER TABLE public.person_schedules DISABLE TRIGGER legacy_canonical_insert_guard;\
             ALTER TABLE public.shared_schedule_states DISABLE TRIGGER shared_schedule_guard",
        )
        .await
        .unwrap();
        let stock = medications::Entity::find_by_id(80001)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        let now = chrono::Utc::now().naive_utc();
        let plan_id = uuid::Uuid::new_v4().to_string();
        let source = schedules::ActiveModel {
            household_id: Set(72001),
            person_id: Set(73001),
            medication_id: Set(80001),
            active: Set(true),
            start_date: Set(Some("2020-01-01".parse().unwrap())),
            end_date: Set(Some("2099-12-31".parse().unwrap())),
            dose_amount: Set(Some(Decimal::new(2, 0))),
            dose_unit: Set(Some("tablet".into())),
            schedule_type: Set(6),
            schedule_config: Set(serde_json::json!({})),
            portable_id: Set(uuid::Uuid::new_v4().to_string()),
            person_schedule_id: Set(None),
            canonical_origin: Set(true),
            clinical_revision: Set(Some(1)),
            origin_time_zone: Set(Some("Europe/London".into())),
            created_at: Set(now - chrono::Duration::days(3)),
            updated_at: Set(now - chrono::Duration::days(2)),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        let taken_at = now - chrono::Duration::days(1);
        #[derive(sea_orm::FromQueryResult)]
        struct PriorSchemaTake {
            id: i64,
            portable_id: String,
            client_uuid: Option<String>,
            taken_at: Option<chrono::NaiveDateTime>,
            created_at: chrono::NaiveDateTime,
            updated_at: chrono::NaiveDateTime,
        }
        let take_portable_id = uuid::Uuid::new_v4().to_string();
        let take_client_uuid = uuid::Uuid::new_v4().to_string();
        let inserted = medication_takes::Entity::insert(medication_takes::ActiveModel {
            household_id: Set(72001),
            schedule_id: Set(Some(source.id)),
            portable_id: Set(take_portable_id),
            client_uuid: Set(Some(take_client_uuid)),
            dose_amount: Set(Some(Decimal::new(2, 0))),
            dose_unit: Set(Some("tablet".into())),
            taken_at: Set(Some(taken_at)),
            taken_from_medication_id: Set(Some(80001)),
            created_at: Set(taken_at),
            updated_at: Set(taken_at),
            ..Default::default()
        })
        .exec(&db)
        .await
        .unwrap();
        let take = medication_takes::Entity::find_by_id(inserted.last_insert_id)
            .select_only()
            .columns([
                medication_takes::Column::Id,
                medication_takes::Column::PortableId,
                medication_takes::Column::ClientUuid,
                medication_takes::Column::TakenAt,
                medication_takes::Column::CreatedAt,
                medication_takes::Column::UpdatedAt,
            ])
            .into_model::<PriorSchemaTake>()
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        let snapshot = serde_json::json!({
            "id":take.id,"portable_id":take.portable_id,"client_uuid":take.client_uuid,
            "household_id":72001,"schedule_id":source.id,"person_medication_id":null,
            "person_id":73001,"medication_id":80001,"taken_from_medication_id":80001,
            "taken_from_location_id":null,"dose_amount":"2","dose_unit":"tablet",
            "taken_at":taken_at.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            "created_at":take.created_at.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            "updated_at":take.updated_at.format("%Y-%m-%dT%H:%M:%SZ").to_string()
        });
        let changes: serde_json::Map<String, serde_json::Value> = snapshot
            .as_object()
            .unwrap()
            .iter()
            .map(|(key, value)| (key.clone(), serde_json::json!([null, value])))
            .collect();
        versions::ActiveModel {
            item_type: Set("MedicationTake".into()),
            item_id: Set(take.id),
            event: Set("create".into()),
            object: Set(Some(snapshot.to_string())),
            object_changes: Set(Some(
                serde_json::Value::Object(changes).to_string(),
            )),
            whodunnit: Set(Some("71001".into())),
            request_id: Set(Some("seeded-take-request".into())),
            household_id: Set(Some(72001)),
            actor_membership_id: Set(Some(74001)),
            audit_context: Set(serde_json::json!({"actor_account_id":71001,"actor_person_id":73001,"actor_membership_id":74001,"household_id":72001,"request_id":"seeded-take-request","active_role":"administrator","permissions_version":1,"authentication_method":"api_session","session_reference":"api_session:synthetic"})),
            created_at: Set(Some(taken_at)),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        person_schedules::ActiveModel {
            id: Set(plan_id.clone()),
            person_id: Set(73001),
            origin_household_id: Set(72001),
            origin_schedule_id: Set(source.id),
            origin_stock_id: Set(80001),
            origin_stock_portable_id: Set(stock.portable_id.clone()),
            medicine_name: Set(stock.name.clone()),
            stock_unit: Set(stock.dose_unit.clone()),
            stock_default_known: Set(true),
            origin_time_zone: Set("Europe/London".into()),
            timezone_provenance: Set("preserved_origin_zone".into()),
            clinical_revision: Set(1),
            active: Set(true),
            dose_amount: Set(Some(Decimal::new(2, 0))),
            dose_unit: Set(Some("tablet".into())),
            start_date: Set(Some("2020-01-01".parse().unwrap())),
            end_date: Set(Some("2099-12-31".parse().unwrap())),
            schedule_type: Set(6),
            schedule_config: Set(serde_json::json!({})),
            created_at: Set(now - chrono::Duration::days(2)),
            updated_at: Set(now - chrono::Duration::days(2)),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        shared_schedule_states::ActiveModel {
            id: Set(plan_id.clone()),
            person_id: Set(73001),
            medicine_name: Set(stock.name.clone()),
            stock_unit: Set(stock.dose_unit.clone()),
            stock_default_known: Set(true),
            origin_time_zone: Set("Europe/London".into()),
            clinical_revision: Set(1),
            active: Set(true),
            dose_amount: Set(Some(Decimal::new(2, 0))),
            dose_unit: Set(Some("tablet".into())),
            start_date: Set(Some("2020-01-01".parse().unwrap())),
            end_date: Set(Some("2099-12-31".parse().unwrap())),
            schedule_type: Set(6),
            schedule_config: Set(serde_json::json!({})),
            created_at: Set(now - chrono::Duration::days(2)),
            updated_at: Set(now - chrono::Duration::days(2)),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        shared_schedule_executions::ActiveModel {
            schedule_id: Set(source.id),
            portable_id: Set(source.portable_id.clone()),
            household_id: Set(72001),
            person_id: Set(73001),
            person_schedule_id: Set(plan_id.clone()),
            approval_id: Set(None),
        }
        .insert(&db)
        .await
        .unwrap();
        // The pre-feature link between the source and its canonical plan is
        // restored while the runtime guards are still paused.
        schedules::Entity::update_many()
            .col_expr(
                schedules::Column::PersonScheduleId,
                sea_orm::sea_query::Expr::val(plan_id.clone()),
            )
            .filter(schedules::Column::Id.eq(source.id))
            .exec(&db)
            .await
            .unwrap();
        db.execute_unprepared(
            "ALTER TABLE public.schedules ENABLE TRIGGER shared_execution_guard;\
             ALTER TABLE public.person_schedules ENABLE TRIGGER legacy_canonical_insert_guard;\
             ALTER TABLE public.shared_schedule_states ENABLE TRIGGER shared_schedule_guard",
        )
        .await
        .unwrap();
        let request = uuid::Uuid::new_v4().to_string();
        versions::ActiveModel {
            item_type: Set("PersonSchedule".into()),
            item_id: Set(source.id),
            event: Set("create".into()),
            object: Set(None),
            object_changes: Set(Some(
                serde_json::json!({"id":[null,plan_id.clone()]}).to_string(),
            )),
            whodunnit: Set(Some("71001".into())),
            request_id: Set(Some(request.clone())),
            household_id: Set(Some(72001)),
            actor_membership_id: Set(Some(74001)),
            audit_context: Set(serde_json::json!({"actor_account_id":71001,"actor_person_id":73001,"actor_membership_id":74001,"household_id":72001,"request_id":request,"active_role":"administrator","permissions_version":1,"authentication_method":"api_session","session_reference":"api_session:synthetic-grant"})),
            created_at: Set(Some(now - chrono::Duration::days(2))),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        migration::Migrator::up(&db, None).await.unwrap();
        let facts = shared_schedule_adoption_facts::Entity::find()
            .all(&db)
            .await
            .unwrap();
        assert_eq!(facts.len(), 1, "The linked original take must be backfilled");
        assert_eq!(facts[0].medication_take_id, take.id);
        assert_eq!(facts[0].person_schedule_id, Some(plan_id.clone()));
        assert_eq!(facts[0].source_schedule_id, source.id);
        assert_eq!(facts[0].person_id, 73001);
        assert_eq!(facts[0].household_id, 72001);
        assert_eq!(facts[0].taken_at, take.taken_at.unwrap());
        assert!(!facts[0].fact_hash.is_empty());
        assert_eq!(facts[0].captured_by_account_id, 71001);
        assert_eq!(facts[0].captured_by_membership_id, 74001);
        assert_eq!(facts[0].request_id, request);
        assert_eq!(facts[0].guardian_declaration_id, None);
        let entries = shared_schedule_administrations::Entity::find()
            .all(&db)
            .await
            .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].person_schedule_id, plan_id);
        assert_eq!(entries[0].medication_take_id, take.id);
        assert_eq!(entries[0].taken_at, take.taken_at.unwrap());
        let state = shared_schedule_states::Entity::find_by_id(&plan_id)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(state.latest_taken_at, take.taken_at);
        migration::Migrator::up(&db, None).await.unwrap();
        assert_eq!(
            shared_schedule_adoption_facts::Entity::find()
                .count(&db)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            shared_schedule_administrations::Entity::find()
                .count(&db)
                .await
                .unwrap(),
            1
        );
        db.close().await.unwrap();
    })
    .await
}

#[tokio::test]
async fn migrations_provision_the_standard_durable_browser_session_store() {
    let db = restored_database().await;
    let exists = db
        .query_one_raw(migration::sea_orm::Statement::from_string(
            migration::sea_orm::DbBackend::Postgres,
            "SELECT to_regclass('public.browser_sessions') IS NOT NULL AS present",
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<bool>("", "present")
        .unwrap();
    db.close().await.unwrap();
    assert!(exists, "Standard durable browser session store is absent");
}

#[tokio::test]
async fn medication_review_history_is_append_only_for_the_application_role() {
    let db = restored_database().await;
    let row = db
        .query_one_raw(migration::sea_orm::Statement::from_string(
            migration::sea_orm::DbBackend::Postgres,
            "SELECT has_table_privilege('med_tracker_app','public.medication_review_histories','SELECT') AS readable,has_table_privilege('med_tracker_app','public.medication_review_histories','INSERT') AS appendable,has_table_privilege('med_tracker_app','public.medication_review_histories','UPDATE') AS mutable,has_table_privilege('med_tracker_app','public.medication_review_histories','DELETE') AS deletable",
        ))
        .await
        .unwrap()
        .unwrap();
    assert!(row.try_get::<bool>("", "readable").unwrap());
    assert!(row.try_get::<bool>("", "appendable").unwrap());
    assert!(!row.try_get::<bool>("", "mutable").unwrap());
    assert!(!row.try_get::<bool>("", "deletable").unwrap());
    db.close().await.unwrap();
}

#[tokio::test]
async fn registration_policy_exposes_only_active_owner_existence() {
    schema_case(async {
        let db = restored_database().await;
        migration::Migrator::up(&db, None).await.unwrap();
        fixtures::seed_persistence(&db).await;
        for (change, expected) in [
            ("", false),
            (
                "UPDATE public.household_memberships SET role='owner' WHERE id=74001",
                true,
            ),
            (
                "UPDATE public.household_memberships SET status='revoked' WHERE id=74001",
                false,
            ),
        ] {
            db.execute_unprepared("RESET ROLE").await.unwrap();
            if !change.is_empty() {
                db.execute_unprepared(change).await.unwrap();
            }
            db.execute_unprepared("SET ROLE med_tracker_app")
                .await
                .unwrap();
            let result = db.query_one_raw(migration::sea_orm::Statement::from_string(
                migration::sea_orm::DbBackend::Postgres,
                "SELECT public.registration_has_active_owner() AS has_owner, (SELECT count(*) FROM public.household_memberships) AS visible_memberships, pg_has_role(current_user, 'med_tracker_owner', 'MEMBER') AS can_assume_owner_role",
            )).await.unwrap().unwrap();
            assert_eq!(result.try_get::<bool>("", "has_owner").unwrap(), expected);
            assert_eq!(result.try_get::<i64>("", "visible_memberships").unwrap(), 0);
            assert!(!result.try_get::<bool>("", "can_assume_owner_role").unwrap());
        }
        db.close().await.unwrap();
    }).await
}

#[tokio::test]
async fn development_seed_creates_a_usable_account_and_household() {
    schema_case(async {
        use loco_rs::{
            app::{AppContext, Hooks},
            config::Config,
            environment::Environment,
        };
        use med_tracker::models::{
            access::{self, Actor, HouseholdScope},
            entities::{account, medication},
        };
        use sea_orm::EntityTrait;
        let db = restored_database().await;
        let context = AppContext::builder(
            Environment::Development,
            db.clone(),
            Config::new(&Environment::Development).unwrap(),
        )
        .build();
        let owned_url = std::env::var("MEDTRACKER_TEST_SETUP_DATABASE_URL").unwrap();
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(120),
            tokio::process::Command::new(env!("CARGO_BIN_EXE_med-tracker"))
                .args(["db", "seed", "--environment", "test"])
                .env("DATABASE_URL", &owned_url)
                .kill_on_drop(true)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            result.status.success(),
            "Standard development seeding must be usable: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let account = account::Entity::find_by_id(71001)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(account.email, "persistence@example.test");
        let tenant = access::begin(
            &db,
            &HouseholdScope {
                actor: Actor {
                    account_id: account.id,
                },
                household_id: 72001,
                request_id: "seed-proof".into(),
            },
            None,
        )
        .await
        .unwrap();
        let medicines = access::medication_scope(&tenant)
            .all(tenant.transaction())
            .await
            .unwrap();
        assert_eq!(medicines.len(), 1);
        assert_eq!(medicines[0].id, 80001);
        assert_eq!(medicines[0].current_supply.unwrap().to_string(), "10.00");
        tenant.rollback().await.unwrap();
        let production =
            AppContext::builder(Environment::Production, db.clone(), context.config.clone())
                .build();
        assert!(
            med_tracker::app::App::seed(&production, std::path::Path::new("src/fixtures"))
                .await
                .is_err()
        );
        assert_eq!(medication::Entity::find().all(&db).await.unwrap().len(), 1);
        assert!(
            med_tracker::app::App::seed(&context, std::path::Path::new("src/fixtures"))
                .await
                .is_err()
        );
        db.close().await.unwrap();
        let runtime_uri = std::env::var("DATABASE_URL").unwrap();
        let mut config = Config::new(&Environment::Test).unwrap();
        config.database.uri = runtime_uri.clone();
        let Some(loco_rs::config::QueueConfig::Postgres(queue)) = config.queue.as_mut() else {
            panic!("PostgreSQL queue required")
        };
        queue.uri = runtime_uri.clone();
        let boot = med_tracker::app::App::boot(
            loco_rs::boot::StartMode::ServerOnly,
            &Environment::Test,
            config,
        )
        .await
        .unwrap();
        let mut server = loco_rs::TestServer::new(
            boot.router
                .as_ref()
                .unwrap()
                .clone()
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .unwrap();
        server.save_cookies();
        let login = server
            .post("/api/auth/sign-in/email")
            .add_header("origin", boot.app_context.config.server.full_url())
            .json(&serde_json::json!({"email":"persistence@example.test","password":"password"}))
            .await;
        assert_eq!(login.status_code(), 200, "{}", login.text());
        assert_eq!(
            login.json::<serde_json::Value>()["user"]["id"]
                .to_string()
                .trim_matches('"'),
            "71001"
        );
        let session = server.get("/api/auth/get-session").await;
        assert_eq!(session.status_code(), 200, "{}", session.text());
        assert_eq!(
            session.json::<serde_json::Value>()["user"]["id"]
                .to_string()
                .trim_matches('"'),
            "71001"
        );
        let medicines = server
            .get("/households/persistence-fixture/medications")
            .await;
        assert_eq!(medicines.status_code(), 200, "{}", medicines.text());
        assert!(medicines.text().contains("Synthetic"));
        assert_eq!(
            server.get("/administration/nhs-dmd").await.status_code(),
            403
        );
        drop(server);
        let mut platform_server = loco_rs::TestServer::new(
            boot.router
                .unwrap()
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .unwrap();
        platform_server.save_cookies();
        let login = platform_server
            .post("/api/auth/sign-in/email")
            .add_header("origin", boot.app_context.config.server.full_url())
            .json(&serde_json::json!({"email":"platform-admin@example.test","password":"password"}))
            .await;
        assert_eq!(login.status_code(), 200, "{}", login.text());
        let platform_users = platform_server.get("/administration/users").await;
        assert_eq!(
            platform_users.status_code(),
            200,
            "{}",
            platform_users.text()
        );
        let importer = platform_server.get("/administration/nhs-dmd").await;
        assert_eq!(importer.status_code(), 200, "{}", importer.text());
        for obsolete in ["/platform/users", "/admin/nhs-dmd"] {
            assert_eq!(platform_server.get(obsolete).await.status_code(), 404);
        }
        assert_eq!(
            platform_server
                .get("/households/persistence-fixture/admin")
                .await
                .status_code(),
            403
        );
        drop(platform_server);
        if let Some(queue) = boot.app_context.queue_provider.as_ref() {
            queue.shutdown().unwrap();
        }
        boot.app_context.db.close().await.unwrap();
    })
    .await
}

#[tokio::test]
async fn fresh_migration_refuses_an_existing_accounts_table() {
    schema_case(async {
        let db = restored_database().await;
        db.execute_unprepared(
            "CREATE TABLE accounts (sentinel integer); INSERT INTO accounts VALUES (42)",
        )
        .await
        .unwrap();
        assert!(migration::Migrator::up(&db, None).await.is_err());
        db.close().await.unwrap();
    })
    .await
}

#[tokio::test]
async fn fresh_audit_triggers_preserve_concurrent_chain_and_runtime_permissions() {
    schema_case(async {
        use migration::sea_orm::{DbBackend, Statement};
        let db = restored_database().await;
        migration::Migrator::up(&db, None).await.unwrap();
        fixtures::seed_persistence(&db).await;
        let uri = std::env::var("DATABASE_URL").unwrap();
        let baseline: i64 = db
            .query_one_raw(Statement::from_string(
                DbBackend::Postgres,
                "SELECT count(*) AS entries FROM audit_ledger_entries",
            ))
            .await
            .unwrap()
            .unwrap()
            .try_get("", "entries")
            .unwrap();
        let mut writers = tokio::task::JoinSet::new();
        for _ in 0..6 {
            let uri = uri.clone();
            writers.spawn(async move {
                let mut options = migration::sea_orm::ConnectOptions::new(uri);
                options.max_connections(1);
                let writer = migration::sea_orm::Database::connect(options).await.unwrap();
                let result = std::panic::AssertUnwindSafe(async {
                writer.execute_unprepared("SET med_tracker.current_household_id = '72001'; INSERT INTO security_audit_events(household_id,event_type,created_at,updated_at) VALUES (72001,'migration-proof',now(),now()); INSERT INTO versions(household_id,item_type,item_id,event,created_at) VALUES (72001,'Medication',80001,'update',now())").await.unwrap();
                for statement in [
                    "INSERT INTO audit_ledger_entries DEFAULT VALUES",
                    "UPDATE audit_ledger_entries SET sequence=0",
                    "DELETE FROM audit_ledger_entries",
                    "UPDATE security_audit_events SET event_type='tampered'",
                    "DELETE FROM versions",
                    "UPDATE seaql_migrations SET applied_at=0",
                ] {
                    assert!(writer.execute_unprepared(statement).await.is_err(), "Runtime accepted {statement}");
                }
                }).catch_unwind().await;
                writer.close().await.unwrap();
                if let Err(payload) = result {
                    std::panic::resume_unwind(payload);
                }
            });
        }
        let mut failures = Vec::new();
        while let Some(result) = writers.join_next().await {
            if let Err(error) = result {
                failures.push(error);
            }
        }
        assert!(failures.is_empty(), "Audit writers failed: {failures:?}");
        let clinical = db.query_one_raw(Statement::from_string(DbBackend::Postgres,"SELECT (SELECT count(*) FROM security_audit_events WHERE event_type='migration-proof') AS security,(SELECT count(*) FROM versions WHERE item_type='Medication' AND item_id=80001 AND event='update') AS medications")).await.unwrap().unwrap();
        assert_eq!(clinical.try_get::<i64>("", "security").unwrap(), 6);
        assert_eq!(clinical.try_get::<i64>("", "medications").unwrap(), 6);
        let row = db.query_one_raw(Statement::from_string(DbBackend::Postgres, r#"
            SELECT count(*)::bigint AS entries,
                bool_and(sequence = ordinal AND previous_hash IS NOT DISTINCT FROM previous_entry_hash) AS linked,
                bool_and(entry_hash = digest(convert_to('medtracker.audit.ledger.v1' || chr(31) || chain_key || chr(31) || chain_epoch::text || chr(31) || sequence::text || chr(31), 'UTF8') || COALESCE(previous_hash, '\x'::bytea) || canonical_payload, 'sha256')) AS hashes,
                bool_and(retain_until >= occurred_at + interval '9 years') AS retained
            FROM (SELECT *, row_number() OVER (PARTITION BY chain_key,chain_epoch ORDER BY sequence) AS ordinal, lag(entry_hash) OVER (PARTITION BY chain_key,chain_epoch ORDER BY sequence) AS previous_entry_hash FROM audit_ledger_entries) entries
        "#)).await.unwrap().unwrap();
        assert_eq!(row.try_get::<i64>("", "entries").unwrap(), baseline + 12);
        for column in ["linked", "hashes", "retained"] {
            assert!(
                row.try_get::<bool>("", column).unwrap(),
                "Audit check failed: {column}"
            );
        }
        let pending: i64 = db.query_one_raw(Statement::from_string(DbBackend::Postgres, "SELECT count(*)::bigint AS pending FROM audit_export_deliveries WHERE status='pending' AND audit_ledger_entry_id IS NOT NULL")).await.unwrap().unwrap().try_get("", "pending").unwrap();
        assert_eq!(pending, baseline + 12);
        db.execute_unprepared("DELETE FROM security_audit_events; DELETE FROM versions")
            .await
            .unwrap();
        let retained: i64 = db
            .query_one_raw(Statement::from_string(
                DbBackend::Postgres,
                "SELECT count(*)::bigint AS retained FROM audit_ledger_entries",
            ))
            .await
            .unwrap()
            .unwrap()
            .try_get("", "retained")
            .unwrap();
        assert_eq!(retained, baseline + 12);
        db.close().await.unwrap();
    }).await
}

#[test]
fn development_has_a_stable_session_key() {
    use base64::Engine;
    use loco_rs::{config::Config, environment::Environment};
    let first = Config::new(&Environment::Development).unwrap();
    let second = Config::new(&Environment::Development).unwrap();
    let key = first
        .settings
        .as_ref()
        .and_then(|settings| settings["browser_session"]["key"].as_str())
        .expect("Development must provide a stable session key");
    assert_eq!(
        base64::engine::general_purpose::STANDARD
            .decode(key)
            .unwrap()
            .len(),
        64
    );
    assert_eq!(
        second.settings.as_ref().unwrap()["browser_session"]["key"],
        key
    );
}

#[tokio::test]
async fn owned_postgres_fixture() {
    let setup = scenario::setup_connection().await;
    setup.close().await.unwrap();
    let scenario = scenario::Scenario::new().await;
    let run = uuid::Uuid::parse_str(&std::env::var("MEDTRACKER_TEST_RUN_ID").unwrap()).unwrap();
    assert_eq!(
        scenario.database_name().await,
        format!("api_run_{}", run.simple())
    );
    let row = scenario.runtime.query_one_raw(migration::sea_orm::Statement::from_string(
        scenario.runtime.get_database_backend(),
        "SELECT current_setting('server_version_num')::int AS version, r.rolsuper, r.rolcreatedb, r.rolcreaterole, r.rolbypassrls, pg_has_role(current_user, 'med_tracker_app', 'MEMBER') AS app_member, pg_has_role(current_user, 'med_tracker_owner', 'MEMBER') AS owner_member FROM pg_catalog.pg_roles r WHERE r.rolname=current_user",
    )).await.unwrap().unwrap();
    let version: i32 = row.try_get("", "version").unwrap();
    let app_member: bool = row.try_get("", "app_member").unwrap();
    let forbidden = [
        "rolsuper",
        "rolcreatedb",
        "rolcreaterole",
        "rolbypassrls",
        "owner_member",
    ]
    .map(|column| row.try_get::<bool>("", column).unwrap());
    scenario.close().await;
    assert!(
        version >= 180_000,
        "expected PostgreSQL 18 or newer, found server_version_num {version}"
    );
    assert!(app_member);
    assert!(forbidden.into_iter().all(|value| !value));
    assert_ne!(
        std::env::var("MEDTRACKER_PERSISTENCE_FORCE_FAILURE").as_deref(),
        Ok("1"),
        "Forced persistence fixture failure"
    );
}

#[tokio::test]
async fn fresh_setup_refuses_an_unrecognised_schema_without_changing_data() {
    schema_case(async {
        use med_tracker::models::_entities::accounts;
        use sea_orm::{
            EntityTrait,
            sea_query::{Alias, Expr, ExprTrait, Query},
        };

        let db = restored_database().await;
        migration::Migrator::up(&db, None).await.unwrap();
        fixtures::seed_persistence(&db).await;
        db.execute(
            Query::update()
                .table(Alias::new("seaql_migrations"))
                .value(Alias::new("version"), "retired_authentication_baseline")
                .and_where(
                    Expr::col(Alias::new("version"))
                        .eq("m20261013_000001_create_medtracker_native"),
                ),
        )
        .await
        .unwrap();
        let ledger = ledger_rows(&db).await;
        let account = accounts::Entity::find_by_id(71001).one(&db).await.unwrap();
        assert!(account.is_some());
        assert!(migration::Migrator::up(&db, None).await.is_err());
        assert_eq!(ledger_rows(&db).await, ledger);
        assert_eq!(
            accounts::Entity::find_by_id(71001).one(&db).await.unwrap(),
            account
        );
        db.close().await.unwrap();
    })
    .await
}

async fn setup_context(
    directory: &std::path::Path,
    runtime: Option<&str>,
    update: Option<&str>,
) -> loco_rs::app::AppContext {
    use loco_rs::{app::Hooks, config::QueueConfig, environment::Environment};
    let mut config = med_tracker::app::App::load_config(&Environment::Production)
        .await
        .unwrap();
    config.database.uri = std::env::var("MEDTRACKER_TEST_SETUP_DATABASE_URL").unwrap();
    if let Some(QueueConfig::Postgres(queue)) = config.queue.as_mut() {
        queue.uri.clone_from(&config.database.uri);
    }
    config.settings.as_mut().unwrap()["database_setup"] = serde_json::json!({
        "runtime_url":runtime,"update_url":update,"output_directory":directory,"persist_config":true
    });
    loco_rs::boot::create_context::<med_tracker::app::App>(&Environment::Production, config)
        .await
        .unwrap()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SetupCredentials {
    Generated,
    Urls,
    Fields,
}

fn postgres_fields(uri: &str) -> serde_json::Value {
    let uri = url::Url::parse(uri).unwrap();
    serde_json::json!({
        "url":"",
        "host":uri.host_str().unwrap(),
        "port":uri.port().unwrap_or(5432).to_string(),
        "dbname":percent_encoding::percent_decode_str(uri.path().trim_start_matches('/')).decode_utf8().unwrap(),
        "username":uri.username(),
        "password":percent_encoding::percent_decode_str(uri.password().unwrap()).decode_utf8().unwrap(),
    })
}

async fn setup_access_case(credentials: SetupCredentials) {
    schema_case(async {
        use loco_rs::{
            app::Hooks,
            boot::StartMode,
            config::{Config, QueueConfig},
            environment::Environment,
            task::{Tasks, Vars},
        };
        use sea_orm::{Database, EntityTrait};
        let directory = tempfile::tempdir().unwrap();
        let control =
            url::Url::parse(&std::env::var("MEDTRACKER_TEST_SETUP_DATABASE_URL").unwrap()).unwrap();
        let suffix = uuid::Uuid::new_v4().simple().to_string();
        let chosen = |kind: &str| {
            let mut uri = control.clone();
            uri.set_username(&format!("setup_{kind}_{suffix}")).unwrap();
            let password = if credentials == SetupCredentials::Fields {
                percent_encoding::utf8_percent_encode(
                    " leading password'with:+@%2F\"\\{{ literal template }} ",
                    percent_encoding::NON_ALPHANUMERIC,
                )
                .to_string()
            } else {
                "password'with:+@symbols".to_owned()
            };
            uri.set_password(Some(&password)).unwrap();
            uri.to_string()
        };
        let chosen_runtime = chosen("runtime");
        let chosen_update = chosen("update");
        let mut ctx = setup_context(
            directory.path(),
            (credentials == SetupCredentials::Urls).then_some(chosen_runtime.as_str()),
            (credentials == SetupCredentials::Urls).then_some(chosen_update.as_str()),
        )
        .await;
        if credentials == SetupCredentials::Fields {
            let runtime = postgres_fields(&chosen_runtime);
            let update = postgres_fields(&chosen_update);
            let setup = &mut ctx.config.settings.as_mut().unwrap()["database_setup"];
            setup["runtime"] =
                serde_json::json!({"username":runtime["username"], "password":runtime["password"]});
            setup["update"] =
                serde_json::json!({"username":update["username"], "password":update["password"]});
        }
        let mut tasks = Tasks::default();
        med_tracker::app::App::register_tasks(&mut tasks);
        tasks
            .run(&ctx, "database-setup", &Vars::default())
            .await
            .unwrap();
        let read_uri = |kind: &str| {
            let path = directory.path().join(kind).join("production.local.yaml");
            let contents = std::fs::read(path).unwrap();
            let value: serde_yaml_ng::Value = serde_yaml_ng::from_slice(&contents).unwrap();
            value["settings"]["database_setup"]["stored_database_url"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let runtime_uri = read_uri("runtime");
        let update_uri = read_uri("update");
        if credentials == SetupCredentials::Urls {
            assert_eq!(runtime_uri, chosen_runtime);
            assert_eq!(update_uri, chosen_update);
        }
        if credentials == SetupCredentials::Fields {
            assert_eq!(
                postgres_fields(&runtime_uri),
                postgres_fields(&chosen_runtime)
            );
            assert_eq!(
                postgres_fields(&update_uri),
                postgres_fields(&chosen_update)
            );
            for (uri, allowed) in [(&update_uri, true), (&runtime_uri, false)] {
                let fields = postgres_fields(uri);
                let output = tokio::time::timeout(
                    std::time::Duration::from_secs(120),
                    tokio::process::Command::new(env!("CARGO_BIN_EXE_med-tracker"))
                        .args(["db", "migrate", "--environment", "production"])
                        .env_remove("DATABASE_URL")
                        .env_remove("LOCO_CONFIG_FOLDER")
                        .env("PGHOST", fields["host"].as_str().unwrap())
                        .env("PGPORT", fields["port"].as_str().unwrap())
                        .env("PGDATABASE", fields["dbname"].as_str().unwrap())
                        .env("PGUSER", fields["username"].as_str().unwrap())
                        .env("PGPASSWORD", fields["password"].as_str().unwrap())
                        .kill_on_drop(true)
                        .output(),
                )
                .await
                .unwrap()
                .unwrap();
                assert_eq!(
                    output.status.success(),
                    allowed,
                    "Native migration command must preserve role separation"
                );
                let stderr = String::from_utf8_lossy(&output.stderr);
                assert!(!stderr.contains(fields["password"].as_str().unwrap()));
                if !allowed {
                    assert!(stderr.contains("permission denied"));
                }
            }
        }
        let runtime = Database::connect(runtime_uri.clone()).await.unwrap();
        let update = Database::connect(update_uri.clone()).await.unwrap();
        migration::provision::validate(
            &runtime,
            url::Url::parse(&runtime_uri).unwrap().username(),
            migration::provision::Access::Runtime,
        )
        .await
        .unwrap();
        migration::provision::validate(
            &update,
            url::Url::parse(&update_uri).unwrap().username(),
            migration::provision::Access::Update,
        )
        .await
        .unwrap();
        assert!(migration::Migrator::up(&runtime, None).await.is_err());
        migration::Migrator::up(&update, None).await.unwrap();
        fixtures::seed_persistence(&ctx.db).await;
        let before = med_tracker::models::_entities::accounts::Entity::find_by_id(71001)
            .one(&ctx.db)
            .await
            .unwrap()
            .unwrap();
        tasks
            .run(&ctx, "database-setup", &Vars::default())
            .await
            .unwrap();
        assert_eq!(read_uri("runtime"), runtime_uri);
        assert_eq!(read_uri("update"), update_uri);
        assert_eq!(
            med_tracker::models::_entities::accounts::Entity::find_by_id(71001)
                .one(&ctx.db)
                .await
                .unwrap()
                .unwrap(),
            before
        );
        let mut config =
            Config::from_folder(&Environment::Production, &directory.path().join("runtime"))
                .unwrap();
        let mut administrator_config = config.clone();
        administrator_config
            .database
            .uri
            .clone_from(&ctx.config.database.uri);
        if let Some(QueueConfig::Postgres(queue)) = administrator_config.queue.as_mut() {
            queue.uri.clone_from(&ctx.config.database.uri);
        }
        let administrator_boot = med_tracker::app::App::boot(
            StartMode::ServerOnly,
            &Environment::Production,
            administrator_config,
        )
        .await;
        let rejected = administrator_boot.is_err();
        if let Ok(boot) = administrator_boot {
            if let Some(queue) = &boot.app_context.queue_provider {
                queue.shutdown().unwrap();
            }
            boot.app_context.db.close().await.unwrap();
        }
        assert!(
            rejected,
            "Normal production startup must reject bootstrap credentials"
        );
        config.database.uri.clone_from(&runtime_uri);
        if let Some(QueueConfig::Postgres(queue)) = config.queue.as_mut() {
            queue.uri.clone_from(&runtime_uri);
        }
        if credentials == SetupCredentials::Fields {
            config.settings.as_mut().unwrap()["postgres"] = postgres_fields(&runtime_uri);
            config.database.uri = "postgresql://invalid:password@invalid/invalid".to_owned();
            med_tracker::models::platform::database_connection::configure(&mut config).unwrap();
        }
        let boot =
            med_tracker::app::App::boot(StartMode::ServerOnly, &Environment::Production, config)
                .await
                .unwrap();
        if let Some(queue) = &boot.app_context.queue_provider {
            queue.shutdown().unwrap();
        }
        boot.app_context.db.close().await.unwrap();
        runtime.close().await.unwrap();
        update.close().await.unwrap();
        if let Some(queue) = &ctx.queue_provider {
            queue.shutdown().unwrap();
        }
        // SeaQuery has no DROP ROLE statement; only these test-created logins
        // are removed, after UUID database ownership was checked by schema_case.
        for uri in [runtime_uri, update_uri] {
            let username = url::Url::parse(&uri).unwrap().username().to_owned();
            assert!(
                username
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            );
            ctx.db
                .execute_unprepared(&format!("DROP ROLE {username}"))
                .await
                .unwrap();
        }
        ctx.db.close().await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn database_setup_generates_credentials_and_supports_restricted_boot_and_updates() {
    setup_access_case(SetupCredentials::Generated).await;
}

#[tokio::test]
async fn database_setup_uses_supplied_credentials_and_preserves_data_on_repeat() {
    setup_access_case(SetupCredentials::Urls).await;
}

#[tokio::test]
async fn database_setup_uses_cnpg_fields_for_restricted_boot_and_native_migrations() {
    setup_access_case(SetupCredentials::Fields).await;
}

#[tokio::test]
async fn database_setup_rejects_an_incompatible_existing_login_before_installing_schema() {
    schema_case(async {
        use loco_rs::{
            app::Hooks,
            task::{Tasks, Vars},
        };
        let directory = tempfile::tempdir().unwrap();
        let mut runtime =
            url::Url::parse(&std::env::var("MEDTRACKER_TEST_SETUP_DATABASE_URL").unwrap()).unwrap();
        runtime.set_username("pg_read_all_data").unwrap();
        runtime.set_password(Some("password")).unwrap();
        let ctx = setup_context(directory.path(), Some(runtime.as_str()), None).await;
        let mut tasks = Tasks::default();
        med_tracker::app::App::register_tasks(&mut tasks);
        assert!(
            tasks
                .run(&ctx, "database-setup", &Vars::default())
                .await
                .is_err()
        );
        assert!(
            !migration::SchemaManager::new(&ctx.db)
                .has_table("accounts")
                .await
                .unwrap()
        );
        if let Some(queue) = &ctx.queue_provider {
            queue.shutdown().unwrap();
        }
        ctx.db.close().await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn development_seed_provisions_android_mobile_oauth_client_and_pkce_flow() {
    schema_case(async {
        use loco_rs::{
            app::Hooks,
            config::Config,
            environment::Environment,
        };
        let db = restored_database().await;
        let owned_url = std::env::var("MEDTRACKER_TEST_SETUP_DATABASE_URL").unwrap();
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(120),
            tokio::process::Command::new(env!("CARGO_BIN_EXE_med-tracker"))
                .args(["db", "seed", "--environment", "test"])
                .env("DATABASE_URL", &owned_url)
                .kill_on_drop(true)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            result.status.success(),
            "Standard development seeding must succeed: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        {
            use med_tracker::models::_entities::oauth_applications;
            use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};

            let seeded = oauth_applications::Entity::find()
                .filter(
                    oauth_applications::Column::ClientId
                        .eq(med_tracker::models::seed::LOCAL_ANDROID_CLIENT_ID),
                )
                .one(&db)
                .await
                .unwrap()
                .expect("development seed must register local Android OAuth client");
            assert_eq!(
                seeded.client_id,
                med_tracker::models::seed::LOCAL_ANDROID_CLIENT_ID
            );
            let ensured = med_tracker::models::seed::ensure_local_mobile_oauth_client(&db)
                .await
                .unwrap();
            assert_eq!(ensured.id, seeded.id);
            assert_eq!(
                oauth_applications::Entity::find()
                    .filter(
                        oauth_applications::Column::ClientId
                            .eq(med_tracker::models::seed::LOCAL_ANDROID_CLIENT_ID)
                    )
                    .count(&db)
                    .await
                    .unwrap(),
                1
            );
        }
        db.close().await.unwrap();

        let runtime_uri = std::env::var("DATABASE_URL").unwrap();
        let mut config = Config::new(&Environment::Test).unwrap();
        config.database.uri = runtime_uri.clone();
        config.settings.get_or_insert_with(|| serde_json::json!({}))["browser_session"] = serde_json::json!({
            "key": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, [7_u8; 64]),
            "secure": false,
        });
        let Some(loco_rs::config::QueueConfig::Postgres(queue)) = config.queue.as_mut() else {
            panic!("PostgreSQL queue required")
        };
        queue.uri = runtime_uri;
        let boot = med_tracker::app::App::boot(
            loco_rs::boot::StartMode::ServerOnly,
            &Environment::Test,
            config,
        )
        .await
        .unwrap();
        let mut server = loco_rs::TestServer::new(
            boot.router
                .as_ref()
                .unwrap()
                .clone()
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .unwrap();
        server.save_cookies();

        let debug_redirect = med_tracker::models::seed::LOCAL_ANDROID_DEBUG_REDIRECT_URI;
        let capabilities = server.get("/api/v1/capabilities").await;
        assert_eq!(capabilities.status_code(), 200, "{}", capabilities.text());
        let body: serde_json::Value = capabilities.json();
        let clients = body["data"]["authentication"]["mobile_oauth"]["clients"]
            .as_array()
            .expect("mobile_oauth.clients array");
        let matching: Vec<&serde_json::Value> = clients
            .iter()
            .filter(|client| {
                client["redirect_uris"]
                    .as_array()
                    .is_some_and(|uris| uris.iter().any(|uri| uri == debug_redirect))
            })
            .collect();
        assert_eq!(
            matching.len(),
            1,
            "expected exactly one mobile OAuth client for {debug_redirect}, got {clients:?}"
        );
        let client_id = matching[0]["client_id"]
            .as_str()
            .expect("client_id string")
            .to_owned();
        assert_eq!(
            matching[0]["scopes"],
            serde_json::json!(["medtracker", "offline_access"])
        );

        let login = server
            .post("/api/auth/sign-in/email")
            .add_header("origin", boot.app_context.config.server.full_url())
            .json(&serde_json::json!({
                "email": "persistence@example.test",
                "password": "password",
            }))
            .await;
        assert_eq!(login.status_code(), 200, "{}", login.text());

        let state = uuid::Uuid::new_v4().to_string();
        let code_challenge = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        let code_verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let authorize_query = serde_urlencoded::to_string([
            ("client_id", client_id.as_str()),
            ("response_type", "code"),
            ("redirect_uri", debug_redirect),
            ("scope", "medtracker offline_access"),
            ("state", state.as_str()),
            ("response_mode", "query"),
            ("code_challenge", code_challenge),
            ("code_challenge_method", "S256"),
        ])
        .unwrap();
        let consent = server.get(&format!("/authorize?{authorize_query}")).await;
        assert_eq!(consent.status_code(), 200, "{}", consent.text());
        let html = consent.text();
        let csrf = html
            .split("name=\"authenticity_token\" value=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        let consent_nonce = html
            .split("name=\"consent_nonce\" value=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        let approved = server
            .post("/authorize")
            .add_header("sec-fetch-site", "same-origin")
            .form(&[
                ("authenticity_token", csrf),
                ("consent_nonce", consent_nonce),
                ("client_id", client_id.as_str()),
                ("response_type", "code"),
                ("redirect_uri", debug_redirect),
                ("state", state.as_str()),
                ("response_mode", "query"),
                ("code_challenge", code_challenge),
                ("code_challenge_method", "S256"),
                ("scope[]", "medtracker"),
                ("scope[]", "offline_access"),
            ])
            .await;
        assert_eq!(approved.status_code(), 303, "{}", approved.text());
        let location = url::Url::parse(approved.header("location").to_str().unwrap()).unwrap();
        let params: std::collections::HashMap<_, _> = location.query_pairs().collect();
        assert_eq!(params.get("state").map(std::ops::Deref::deref), Some(state.as_str()));
        let code = params.get("code").expect("authorization code").to_string();

        let token = server
            .post("/token")
            .form(&[
                ("grant_type", "authorization_code"),
                ("client_id", client_id.as_str()),
                ("code", code.as_str()),
                ("redirect_uri", debug_redirect),
                ("code_verifier", code_verifier),
            ])
            .await;
        assert_eq!(token.status_code(), 200, "{}", token.text());
        let token_body: serde_json::Value = token.json();
        let access_token = token_body["access_token"]
            .as_str()
            .expect("access_token")
            .to_owned();
        let refresh_token = token_body["refresh_token"]
            .as_str()
            .expect("refresh_token")
            .to_owned();
        assert!(!access_token.is_empty());
        assert!(!refresh_token.is_empty());

        let refreshed = server
            .post("/token")
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", client_id.as_str()),
                ("refresh_token", refresh_token.as_str()),
            ])
            .await;
        assert_eq!(refreshed.status_code(), 200, "{}", refreshed.text());
        assert!(
            refreshed.json::<serde_json::Value>()["access_token"]
                .as_str()
                .is_some_and(|value| !value.is_empty())
        );

        drop(server);
        if let Some(queue) = boot.app_context.queue_provider.as_ref() {
            queue.shutdown().unwrap();
        }
        boot.app_context.db.close().await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn episode_upgrade_preserves_dated_and_timed_journals() {
    schema_case(async {
        use med_tracker::models::_entities::{
            health_event_entries as entries, health_events as events,
        };
        use sea_orm::{
            ColumnTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
            sea_query::{Expr, Query},
        };

        let db = restored_database().await;
        let position = migration::Migrator::migrations()
            .iter()
            .position(|m| m.name().contains("_000052_"))
            .unwrap();
        migration::Migrator::up(&db, Some(u32::try_from(position).unwrap()))
            .await
            .unwrap();
        let existing = scenario::Scenario::new().await;
        let household = existing.household.id;
        let person = existing.account.person_id;
        let now = chrono::Utc::now();
        let day = chrono::NaiveDate::from_ymd_opt(2026, 10, 25).unwrap();
        let time = chrono::NaiveTime::from_hms_opt(1, 30, 0).unwrap();
        let backend = db.get_database_backend();
        db.execute_raw(
            backend.build(
                &Query::insert()
                    .into_table("health_events")
                    .columns([
                        "household_id",
                        "person_id",
                        "event_kind",
                        "title",
                        "started_on",
                        "created_at",
                        "updated_at",
                    ])
                    .values_panic([
                        Expr::val(household),
                        Expr::val(person),
                        Expr::val(0),
                        Expr::val("Journal"),
                        Expr::val(day),
                        Expr::val(now.naive_utc()),
                        Expr::val(now.naive_utc()),
                    ])
                    .to_owned(),
            ),
        )
        .await
        .unwrap();
        let event = events::Entity::find()
            .select_only()
            .column(events::Column::Id)
            .filter(events::Column::HouseholdId.eq(household))
            .filter(events::Column::Title.eq("Journal"))
            .into_tuple::<i64>()
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        for (body, clock, zone) in [
            ("Date only", None, None),
            ("Timed", Some(time), Some("Europe/London")),
        ] {
            db.execute_raw(
                backend.build(
                    &Query::insert()
                        .into_table("health_event_entries")
                        .columns([
                            "portable_id",
                            "household_id",
                            "person_id",
                            "health_event_id",
                            "occurred_on",
                            "occurred_time",
                            "time_zone",
                            "body",
                            "created_at",
                        ])
                        .values_panic([
                            Expr::val(uuid::Uuid::new_v4().to_string()),
                            Expr::val(household),
                            Expr::val(person),
                            Expr::val(event),
                            Expr::val(day),
                            Expr::val(clock),
                            Expr::val(zone),
                            Expr::val(body),
                            Expr::val(now),
                        ])
                        .to_owned(),
                ),
            )
            .await
            .unwrap();
        }
        migration::Migrator::up(&db, None).await.unwrap();
        let rows = entries::Entity::find()
            .filter(entries::Column::HouseholdId.eq(household))
            .filter(entries::Column::HealthEventId.eq(event))
            .order_by_asc(entries::Column::Id)
            .all(&db)
            .await
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert!(
            rows.iter().all(|row| row.occurred_on == day
                && row.entry_kind == 0
                && row.person_id == person)
        );
        assert_eq!(
            (
                rows[0].body.as_str(),
                rows[0].occurred_time,
                rows[0].time_zone.as_deref()
            ),
            ("Date only", None, None)
        );
        assert_eq!(
            (
                rows[1].body.as_str(),
                rows[1].occurred_time,
                rows[1].time_zone.as_deref()
            ),
            ("Timed", Some(time), Some("Europe/London"))
        );

        existing.close().await;
        db.close().await.unwrap();
    })
    .await;
}
