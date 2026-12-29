use sea_orm::TransactionTrait;
use sea_orm_migration::prelude::*;
pub use sea_orm_migration::{MigrationTrait, MigratorTrait, SchemaManager, sea_orm};

mod fresh;
pub mod m20261005_000002_provision_runtime;
pub mod m20261006_000003_canonical_take_identity;
pub mod m20261006_000004_browser_sessions;
pub mod m20261006_000005_access_token_scopes;
pub mod m20261006_000006_registration_policy;
pub mod m20261006_000007_better_auth_identity;
pub mod m20261008_000008_support_access;
pub mod m20261012_000009_notification_deliveries;
pub mod m20261013_000010_review_edit;
pub mod m20261016_000011_account_avatars;
pub mod m20261016_000012_support_expiry;
pub mod m20261017_000013_guardian_declarations;
pub mod m20261021_000014_member_directory_identity;
pub mod m20261021_000016_invitation_mail_attempts;
pub mod m20261022_000017_guardian_recovery;
pub mod m20261027_000018_personal_history;
pub mod m20261028_000019_history_audit_outcome;
pub mod m20261028_000020_person_schedules;
pub mod m20261028_000021_person_schedule_execution_policy;
pub mod m20261028_000022_approved_sharing;
pub mod m20261029_000023_legacy_schedule_prescriptions;
pub mod m20261029_000024_live_adoption_history;
pub mod m20261029_000025_frozen_adoption_history;
pub mod m20261029_000026_adoption_fact_backfill;
pub mod m20261030_000027_restore_history_indexing;
pub mod m20261102_000028_frozen_capture_completeness;
mod m20261102_000029_nhs_dmd_import_trace_id;
pub mod m20261102_000029_shared_execution_approval_policy;
pub mod m20261102_000030_shared_schedule_current_execution_policy;
pub mod m20261102_000031_guardian_authority_plan_cache;
pub mod m20261102_000032_guardian_authority_join_order;
pub mod m20261104_000033_guardian_authority_eligibility;
pub mod m20261104_000034_sharing_member_plan_cache;
pub mod m20261106_000035_loco_queue;
pub mod m20261111_000036_household_medication_barcodes;
pub mod m20261111_000037_household_ai_consent;
pub mod m20261115_000038_historical_dose_entry;
mod m20261123_000039_stock_allocations;
mod m20261130_000040_retained_administrations;
mod m20261130_000041_care_history;
mod m20261206_000042_dose_slots;
mod m20261206_000043_schedule_reminder_overrides;
mod m20261210_000042_care_outcome_dates;
mod m20261212_000044_named_slot_history;
mod m20261212_000045_shared_named_slot_cap;
mod m20261214_000046_person_avatar_keys;
mod m20261214_000047_person_avatar_sources;
mod m20261215_000048_measurements;
mod m20261216_000049_weekly_recaps;
mod m20261216_000050_health_event_entries;
mod m20261216_000051_retained_episode_entries;
mod m20261217_000052_health_event_episodes_and_conditions;
mod m20261217_000053_referrals;
mod m20261217_000054_personal_health_timeline;
mod m20261217_000055_vital_measurements;
mod m20261219_000056_first_owner_invitations;
mod m20261219_000057_follow_up_drafts;
mod m20261219_000058_follow_up_shares;
mod m20261219_000059_follow_up_reminders;
mod m20261220_000060_gp_appointment_drafts;
mod m20261220_000061_gp_appointment_publications;
mod m20261220_000062_guardian_referrals;
mod m20261221_000063_condition_consultation;
mod m20261221_000064_care_action_snapshot;
mod m20261221_000065_recorded_medication_name;
mod m20261228_000066_connected_services;
mod m20261228_000067_measurement_photos;
mod native_authentication;
pub mod provision;
pub use m20261006_000003_canonical_take_identity::CANONICAL_CLIENT_UUID_SQL;

pub struct Migrator;
struct StandardMigrator;

#[async_trait::async_trait]
impl MigratorTrait for StandardMigrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(fresh::Migration),
            Box::new(m20261005_000002_provision_runtime::Migration),
            Box::new(m20261006_000003_canonical_take_identity::Migration),
            Box::new(m20261006_000004_browser_sessions::Migration),
            Box::new(m20261006_000005_access_token_scopes::Migration),
            Box::new(m20261006_000006_registration_policy::Migration),
            Box::new(m20261006_000007_better_auth_identity::Migration),
            Box::new(m20261008_000008_support_access::Migration),
            Box::new(m20261012_000009_notification_deliveries::Migration),
            Box::new(m20261013_000010_review_edit::Migration),
            Box::new(m20261016_000011_account_avatars::Migration),
            Box::new(m20261016_000012_support_expiry::Migration),
            Box::new(m20261017_000013_guardian_declarations::Migration),
            Box::new(m20261021_000014_member_directory_identity::Migration),
            Box::new(m20261021_000016_invitation_mail_attempts::Migration),
            Box::new(m20261022_000017_guardian_recovery::Migration),
            Box::new(m20261027_000018_personal_history::Migration),
            Box::new(m20261028_000019_history_audit_outcome::Migration),
            Box::new(m20261028_000020_person_schedules::Migration),
            Box::new(m20261028_000021_person_schedule_execution_policy::Migration),
            Box::new(m20261028_000022_approved_sharing::Migration),
            Box::new(m20261029_000023_legacy_schedule_prescriptions::Migration),
            Box::new(m20261029_000024_live_adoption_history::Migration),
            Box::new(m20261029_000025_frozen_adoption_history::Migration),
            Box::new(m20261029_000026_adoption_fact_backfill::Migration),
            Box::new(m20261030_000027_restore_history_indexing::Migration),
            Box::new(m20261102_000028_frozen_capture_completeness::Migration),
            Box::new(m20261102_000029_shared_execution_approval_policy::Migration),
            Box::new(m20261102_000030_shared_schedule_current_execution_policy::Migration),
            Box::new(m20261102_000031_guardian_authority_plan_cache::Migration),
            Box::new(m20261102_000032_guardian_authority_join_order::Migration),
            Box::new(m20261104_000033_guardian_authority_eligibility::Migration),
            Box::new(m20261104_000034_sharing_member_plan_cache::Migration),
            Box::new(m20261102_000029_nhs_dmd_import_trace_id::Migration),
            Box::new(m20261106_000035_loco_queue::Migration),
            Box::new(m20261111_000036_household_medication_barcodes::Migration),
            Box::new(m20261111_000037_household_ai_consent::Migration),
            Box::new(m20261115_000038_historical_dose_entry::Migration),
            Box::new(m20261123_000039_stock_allocations::Migration),
            Box::new(m20261130_000040_retained_administrations::Migration),
            Box::new(m20261130_000041_care_history::Migration),
            Box::new(m20261210_000042_care_outcome_dates::Migration),
            Box::new(m20261206_000042_dose_slots::Migration),
            Box::new(m20261206_000043_schedule_reminder_overrides::Migration),
            Box::new(m20261212_000044_named_slot_history::Migration),
            Box::new(m20261212_000045_shared_named_slot_cap::Migration),
            Box::new(m20261214_000046_person_avatar_keys::Migration),
            Box::new(m20261214_000047_person_avatar_sources::Migration),
            Box::new(m20261215_000048_measurements::Migration),
            Box::new(m20261216_000050_health_event_entries::Migration),
            Box::new(m20261216_000051_retained_episode_entries::Migration),
            Box::new(m20261216_000049_weekly_recaps::Migration),
            Box::new(m20261217_000052_health_event_episodes_and_conditions::Migration),
            Box::new(m20261217_000053_referrals::Migration),
            Box::new(m20261217_000054_personal_health_timeline::Migration),
            Box::new(m20261217_000055_vital_measurements::Migration),
            Box::new(m20261219_000056_first_owner_invitations::Migration),
            Box::new(m20261219_000057_follow_up_drafts::Migration),
            Box::new(m20261219_000058_follow_up_shares::Migration),
            Box::new(m20261219_000059_follow_up_reminders::Migration),
            Box::new(m20261220_000060_gp_appointment_drafts::Migration),
            Box::new(m20261220_000061_gp_appointment_publications::Migration),
            Box::new(m20261220_000062_guardian_referrals::Migration),
            Box::new(m20261221_000063_condition_consultation::Migration),
            Box::new(m20261221_000064_care_action_snapshot::Migration),
            Box::new(m20261221_000065_recorded_medication_name::Migration),
            Box::new(m20261228_000066_connected_services::Migration),
            Box::new(m20261228_000067_measurement_photos::Migration),
        ]
    }
}

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        StandardMigrator::migrations()
    }

    async fn fresh<'c, C: IntoSchemaManagerConnection<'c>>(_db: C) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled; create a new empty database".into(),
        ))
    }

    async fn refresh<'c, C: IntoSchemaManagerConnection<'c>>(_db: C) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled; create a new empty database".into(),
        ))
    }

    async fn reset<'c, C: IntoSchemaManagerConnection<'c>>(_db: C) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled; create a new empty database".into(),
        ))
    }

    async fn uninstall<'c, C: IntoSchemaManagerConnection<'c>>(_db: C) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled; create a new empty database".into(),
        ))
    }

    async fn down<'c, C: IntoSchemaManagerConnection<'c>>(
        _db: C,
        _steps: Option<u32>,
    ) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled; create a new empty database".into(),
        ))
    }

    async fn up<'c, C: IntoSchemaManagerConnection<'c>>(
        db: C,
        steps: Option<u32>,
    ) -> Result<(), DbErr> {
        let sea_orm::DatabaseExecutor::Connection(db) = db.into_database_executor() else {
            return Err(DbErr::Migration(
                "Migration requires its own database connection and transaction".into(),
            ));
        };
        if db.get_database_backend() != sea_orm::DbBackend::Postgres {
            return Err(DbErr::Migration(
                "MedTracker requires PostgreSQL 18 or newer".into(),
            ));
        }
        let transaction = db.begin().await?;
        let result = async {
            transaction
                .execute_unprepared(
                    "SET LOCAL search_path = public, pg_temp;
                 SET LOCAL lock_timeout = '5s';
                 SET LOCAL statement_timeout = '60s';
                 DO $$ BEGIN
                   IF current_setting('server_version_num')::int < 180000
                   THEN RAISE EXCEPTION 'MedTracker requires PostgreSQL 18 or newer'; END IF;
                 END $$;
                 ",
                )
                .await?;
            provision::lock(&transaction).await?;
            StandardMigrator::install(&transaction).await?;
            let installed = transaction.query_one_raw(sea_orm::Statement::from_sql_and_values(
                sea_orm::DbBackend::Postgres,
                "SELECT EXISTS (SELECT 1 FROM public.seaql_migrations WHERE version = $1) AS installed",
                [fresh::Migration.name().into()],
            )).await?.ok_or_else(|| DbErr::Migration("Cannot inspect migration ledger".into()))?;
            if installed.try_get::<bool>("", "installed")? {
                transaction.execute_unprepared("SET LOCAL ROLE med_tracker_owner").await?;
            }
            StandardMigrator::up(&transaction, steps).await?;
            Ok(())
        }
        .await;
        match result {
            Ok(()) => transaction.commit().await,
            Err(error) => {
                transaction.rollback().await?;
                Err(error)
            }
        }
    }
}
