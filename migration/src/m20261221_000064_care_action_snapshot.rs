use sea_orm_migration::{prelude::*, sea_orm::TransactionTrait};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let transaction = manager.get_connection().begin().await?;
        let schema = SchemaManager::new(&transaction);
        let fields = ["action_jurisdiction", "action_code", "action_display"];
        let mut empty = Condition::all();
        let mut complete = Condition::all().add(Expr::col("entry_kind").eq(2));
        for name in fields {
            empty = empty.add(Expr::col(name).is_null());
            complete = complete
                .add(Expr::col(name).is_not_null())
                .add(Expr::col(name).ne(""));
        }
        schema
            .alter_table(
                Table::alter()
                    .table("health_event_entries")
                    .add_column(ColumnDef::new(fields[0]).text().null())
                    .add_column(ColumnDef::new(fields[1]).text().null())
                    .add_column(
                        ColumnDef::new(fields[2])
                            .text()
                            .null()
                            .check(Condition::any().add(empty).add(complete)),
                    )
                    .to_owned(),
            )
            .await?;
        // SeaQuery Table::alter and SchemaManager cannot grant column-level UPDATE privileges.
        transaction.execute_unprepared(
            "GRANT UPDATE (action_jurisdiction, action_code, action_display) ON public.health_event_entries TO med_tracker_app"
        ).await?;
        transaction.commit().await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}
