use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table("weekly_recap_preferences")
                    .col(
                        ColumnDef::new("membership_id")
                            .big_integer()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new("household_id").big_integer().not_null())
                    .col(ColumnDef::new("account_id").big_integer().not_null())
                    .col(
                        ColumnDef::new("membership_joined_at")
                            .timestamp()
                            .not_null(),
                    )
                    .col(ColumnDef::new("enabled_at").timestamp_with_time_zone())
                    .col(ColumnDef::new("evaluated_week").date())
                    .col(
                        ColumnDef::new("next_check_at")
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from("weekly_recap_preferences", "membership_id")
                            .to("household_memberships", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("weekly_recap_preferences_due")
                    .table("weekly_recap_preferences")
                    .col("household_id")
                    .col("next_check_at")
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table("weekly_recap_deliveries")
                    .col(ColumnDef::new("id").uuid().not_null().primary_key())
                    .col(ColumnDef::new("membership_id").big_integer().not_null())
                    .col(ColumnDef::new("household_id").big_integer().not_null())
                    .col(ColumnDef::new("account_id").big_integer().not_null())
                    .col(ColumnDef::new("week_start").date().not_null())
                    .col(
                        ColumnDef::new("subscribed_at")
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(ColumnDef::new("state").string().not_null())
                    .col(ColumnDef::new("claim").uuid())
                    .col(ColumnDef::new("claim_until").timestamp_with_time_zone())
                    .index(
                        Index::create()
                            .unique()
                            .col("membership_id")
                            .col("week_start"),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from("weekly_recap_deliveries", "membership_id")
                            .to("weekly_recap_preferences", "membership_id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        // SeaQuery cannot express PostgreSQL role grants or forced row-level security policies.
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE weekly_recap_preferences ENABLE ROW LEVEL SECURITY;
                 ALTER TABLE weekly_recap_preferences FORCE ROW LEVEL SECURITY;
                 ALTER TABLE weekly_recap_deliveries ENABLE ROW LEVEL SECURITY;
                 ALTER TABLE weekly_recap_deliveries FORCE ROW LEVEL SECURITY;
                 GRANT SELECT, INSERT, UPDATE ON weekly_recap_preferences, weekly_recap_deliveries TO med_tracker_app;
                 CREATE POLICY recap_schedule ON weekly_recap_preferences FOR SELECT TO med_tracker_app
                   USING (household_id = NULLIF(current_setting('med_tracker.current_household_id', true), '')::bigint
                     AND NULLIF(current_setting('med_tracker.current_account_id', true), '') IS NULL);
                 CREATE POLICY recap_preferences_actor ON weekly_recap_preferences TO med_tracker_app
                   USING (household_id = NULLIF(current_setting('med_tracker.current_household_id', true), '')::bigint
                     AND account_id = NULLIF(current_setting('med_tracker.current_account_id', true), '')::bigint
                     AND membership_id = NULLIF(current_setting('med_tracker.current_membership_id', true), '')::bigint);
                 CREATE POLICY recap_deliveries_actor ON weekly_recap_deliveries TO med_tracker_app
                   USING (household_id = NULLIF(current_setting('med_tracker.current_household_id', true), '')::bigint
                     AND account_id = NULLIF(current_setting('med_tracker.current_account_id', true), '')::bigint
                     AND membership_id = NULLIF(current_setting('med_tracker.current_membership_id', true), '')::bigint);",
            )
            .await?;
        Ok(())
    }
}
