use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(Alias::new("conditions"))
                    .add_column(
                        ColumnDef::new(Alias::new("diagnostic_source"))
                            .text()
                            .null(),
                    )
                    .add_column(ColumnDef::new(Alias::new("consulted_on")).date().null())
                    .add_column(ColumnDef::new(Alias::new("service_type")).text().null())
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}
