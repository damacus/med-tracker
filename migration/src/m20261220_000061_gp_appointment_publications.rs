use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table("gp_appointment_publications")
                    .col(ColumnDef::new("id").uuid().not_null().primary_key())
                    .col(ColumnDef::new("owner_account_id").big_integer().not_null())
                    .col(ColumnDef::new("person_id").big_integer().not_null())
                    .col(ColumnDef::new("draft_id").uuid().not_null())
                    .col(ColumnDef::new("draft_revision").big_integer().not_null())
                    .col(ColumnDef::new("snapshot").json_binary().not_null())
                    .col(
                        ColumnDef::new("published_at")
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .to_owned(),
            )
            .await?;
        // SeaORM SchemaManager and SeaQuery do not expose PostgreSQL grants or forced RLS DDL.
        manager
            .get_connection()
            .execute_unprepared(include_str!("../gp-appointment-publication-access.sql"))
            .await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}
