use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table("follow_up_reminders")
                    .col(ColumnDef::new("task_id").uuid().not_null().primary_key())
                    .col(ColumnDef::new("owner_account_id").big_integer().not_null())
                    .col(ColumnDef::new("person_id").big_integer().not_null())
                    .col(ColumnDef::new("household_id").big_integer().not_null())
                    .col(
                        ColumnDef::new("due_at")
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from("follow_up_reminders", "owner_account_id")
                            .to("accounts", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from("follow_up_reminders", "household_id")
                            .to("households", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("follow_up_reminders_owner_household_due")
                    .table("follow_up_reminders")
                    .col("owner_account_id")
                    .col("household_id")
                    .col("due_at")
                    .to_owned(),
            )
            .await?;
        // SchemaManager and SeaQuery do not expose PostgreSQL grants or forced RLS policies.
        manager
            .get_connection()
            .execute_unprepared(include_str!("../follow-up-reminder-access.sql"))
            .await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}
