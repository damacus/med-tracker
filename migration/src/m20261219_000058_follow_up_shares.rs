use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table("follow_up_task_shares")
                    .col(ColumnDef::new("id").uuid().not_null().primary_key())
                    .col(ColumnDef::new("task_id").uuid().not_null())
                    .col(ColumnDef::new("owner_account_id").big_integer().not_null())
                    .col(ColumnDef::new("person_id").big_integer().not_null())
                    .col(ColumnDef::new("household_id").big_integer().not_null())
                    .col(ColumnDef::new("recipient_id").big_integer().not_null())
                    .col(ColumnDef::new("grant_id").big_integer().not_null())
                    .col(ColumnDef::new("recipient_joined_at").timestamp().not_null())
                    .col(ColumnDef::new("grant_updated_at").timestamp().not_null())
                    .col(
                        ColumnDef::new("relationship_updated_at")
                            .timestamp()
                            .not_null(),
                    )
                    .col(ColumnDef::new("wording").text().not_null())
                    .foreign_key(
                        ForeignKey::create()
                            .from("follow_up_task_shares", "owner_account_id")
                            .to("accounts", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from("follow_up_task_shares", "recipient_id")
                            .to("household_memberships", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from("follow_up_task_shares", "grant_id")
                            .to("person_access_grants", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .index(Index::create().unique().col("task_id").col("recipient_id"))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("follow_up_shares_recipient")
                    .table("follow_up_task_shares")
                    .col("recipient_id")
                    .col("household_id")
                    .to_owned(),
            )
            .await?;
        // SchemaManager and SeaQuery do not expose PostgreSQL functions, grants or forced RLS policies.
        manager
            .get_connection()
            .execute_unprepared(include_str!("../follow-up-share-access.sql"))
            .await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}
