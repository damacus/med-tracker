use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table("notification_preferences")
                    .add_column(
                        ColumnDef::new(Alias::new("schedule_reminder_overrides"))
                            .json_binary()
                            .not_null()
                            .default(sea_orm_migration::sea_orm::prelude::Json::Object(
                                Default::default(),
                            )),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Schedule reminder overrides migration is forward-only".into(),
        ))
    }
}
