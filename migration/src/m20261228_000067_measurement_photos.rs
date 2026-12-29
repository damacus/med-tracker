use sea_orm_migration::{prelude::*, sea_orm::TransactionTrait};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let transaction = manager.get_connection().begin().await?;
        let schema = SchemaManager::new(&transaction);
        schema
            .create_table(
                Table::create()
                    .table("measurement_photos")
                    .col(
                        ColumnDef::new("measurement_id")
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new("jpeg").binary().not_null().check(
                            Expr::expr(Func::cust("octet_length").arg(Expr::col("jpeg")))
                                .between(1, 1024 * 1024),
                        ),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from("measurement_photos", "measurement_id")
                            .to("measurements", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        // SeaQuery's schema builders cannot express RLS, its policies or role grants.
        transaction
            .execute_unprepared(include_str!("../measurement-photo-access.sql"))
            .await?;
        transaction.commit().await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}
