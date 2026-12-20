use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table("gp_appointment_drafts")
                    .col(ColumnDef::new("owner_account_id").big_integer().not_null())
                    .col(ColumnDef::new("person_id").big_integer().not_null())
                    .col(ColumnDef::new("id").uuid().not_null())
                    .col(ColumnDef::new("revision").big_integer().not_null())
                    .col(ColumnDef::new("content").json_binary().not_null())
                    .col(
                        ColumnDef::new("saved_at")
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .primary_key(
                        Index::create()
                            .col("owner_account_id")
                            .col("person_id")
                            .col("id"),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from("gp_appointment_drafts", "owner_account_id")
                            .to("accounts", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from("gp_appointment_drafts", "person_id")
                            .to("people", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        // SeaORM SchemaManager and SeaQuery do not expose PostgreSQL grants or forced RLS DDL.
        manager
            .get_connection()
            .execute_unprepared(include_str!("../gp-appointment-draft-access.sql"))
            .await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}
