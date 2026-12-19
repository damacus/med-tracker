use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table("follow_up_drafts")
                    .col(ColumnDef::new("id").uuid().not_null().primary_key())
                    .col(ColumnDef::new("person_id").big_integer().not_null())
                    .col(ColumnDef::new("owner_account_id").big_integer().not_null())
                    .col(ColumnDef::new("revision").big_integer().not_null())
                    .col(ColumnDef::new("content").json_binary().not_null())
                    .col(ColumnDef::new("reviewed").json_binary().not_null())
                    .col(ColumnDef::new("editing").json_binary())
                    .col(ColumnDef::new("last_request_id").uuid().not_null())
                    .col(
                        ColumnDef::new("saved_at")
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from("follow_up_drafts", "person_id")
                            .to("people", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from("follow_up_drafts", "owner_account_id")
                            .to("accounts", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("follow_up_drafts_owner_person")
                    .table("follow_up_drafts")
                    .unique()
                    .col("owner_account_id")
                    .col("person_id")
                    .to_owned(),
            )
            .await?;
        // SchemaManager and SeaQuery do not expose PostgreSQL grants or forced RLS policies.
        manager
            .get_connection()
            .execute_unprepared(include_str!("../follow-up-draft-access.sql"))
            .await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}
