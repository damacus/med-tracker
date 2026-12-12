use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::ConnectionTrait;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // SeaQuery schema builders cannot replace PostgreSQL trigger-function bodies.
        // The restricted updater has CREATE on public, so move the existing function
        // by OID to preserve both trigger bindings and its restricted EXECUTE ACL.
        manager
            .get_connection()
            .execute_unprepared(include_str!("../shared-named-slot-cap.sql"))
            .await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "The shared named-slot limit is forward-only".into(),
        ))
    }
}
