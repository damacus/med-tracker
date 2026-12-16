use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_index(
                Index::create()
                    .name("health_events_entry_parent")
                    .table("health_events")
                    .col("id")
                    .col("household_id")
                    .col("person_id")
                    .unique()
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table("health_event_entries")
                    .col(
                        ColumnDef::new("id")
                            .big_integer()
                            .not_null()
                            .auto_increment()
                            .primary_key(),
                    )
                    .col(ColumnDef::new("portable_id").text().not_null())
                    .col(ColumnDef::new("household_id").big_integer().not_null())
                    .col(ColumnDef::new("person_id").big_integer().not_null())
                    .col(ColumnDef::new("health_event_id").big_integer().not_null())
                    .col(ColumnDef::new("occurred_on").date().not_null())
                    .col(ColumnDef::new("occurred_time").time())
                    .col(ColumnDef::new("time_zone").text())
                    .col(ColumnDef::new("body").text().not_null())
                    .col(ColumnDef::new("recorded_by_membership_id").big_integer())
                    .col(
                        ColumnDef::new("created_at")
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .check(
                        Expr::col("occurred_time")
                            .is_null()
                            .eq(Expr::col("time_zone").is_null()),
                    )
                    .index(
                        Index::create()
                            .unique()
                            .col("household_id")
                            .col("portable_id"),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("health_event_entries_parent_fk")
                            .from(
                                "health_event_entries",
                                ("health_event_id", "household_id", "person_id"),
                            )
                            .to("health_events", ("id", "household_id", "person_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("health_event_entries_event_date")
                    .table("health_event_entries")
                    .col("health_event_id")
                    .col("occurred_on")
                    .col("id")
                    .to_owned(),
            )
            .await?;
        // SeaQuery cannot express PostgreSQL role grants or forced row-level security policies.
        manager
            .get_connection()
            .execute_unprepared(include_str!("../health-event-entry-access.sql"))
            .await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}
