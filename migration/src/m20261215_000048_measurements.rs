use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let mut table = Table::create();
        table
            .table("measurements")
            .col(
                ColumnDef::new("internal_id")
                    .big_integer()
                    .not_null()
                    .auto_increment()
                    .primary_key(),
            )
            .col(ColumnDef::new("id").uuid().not_null().unique_key())
            .col(ColumnDef::new("person_id").big_integer().not_null())
            .col(ColumnDef::new("household_id").big_integer().not_null())
            .col(ColumnDef::new("person_portable_id").text().not_null())
            .col(ColumnDef::new("observed_at").timestamp().not_null())
            .col(
                ColumnDef::new("original_observed_at")
                    .timestamp()
                    .not_null(),
            )
            .col(
                ColumnDef::new("offset_seconds")
                    .integer()
                    .not_null()
                    .check(Expr::col("offset_seconds").between(-86_399, 86_399)),
            )
            .col(ColumnDef::new("time_zone").text().not_null())
            .col(ColumnDef::new("local_date").date().not_null())
            .col(
                ColumnDef::new("value")
                    .decimal()
                    .not_null()
                    .check(Expr::col("value").gt(0)),
            )
            .col(
                ColumnDef::new("unit")
                    .text()
                    .not_null()
                    .check(Expr::col("unit").is_in(["kg", "[lb_av]"])),
            )
            .col(
                ColumnDef::new("kg")
                    .decimal()
                    .not_null()
                    .check(Expr::col("kg").gt(0)),
            )
            .col(ColumnDef::new("note").text())
            .col(
                ColumnDef::new("version")
                    .big_integer()
                    .not_null()
                    .check(Expr::col("version").gt(0)),
            )
            .col(ColumnDef::new("created_at").timestamp().not_null())
            .col(ColumnDef::new("updated_at").timestamp().not_null())
            .col(ColumnDef::new("deleted_at").timestamp())
            .col(
                ColumnDef::new("created_by_account_id")
                    .big_integer()
                    .not_null(),
            )
            .col(
                ColumnDef::new("updated_by_account_id")
                    .big_integer()
                    .not_null(),
            )
            .col(ColumnDef::new("created_by").text().not_null())
            .col(ColumnDef::new("updated_by").text().not_null())
            .col(ColumnDef::new("original_fingerprint").text().not_null())
            .foreign_key(
                ForeignKey::create()
                    .from("measurements", "person_id")
                    .to("people", "id"),
            );
        manager.create_table(table.to_owned()).await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_measurements_person_time")
                    .table("measurements")
                    .col("person_id")
                    .col("observed_at")
                    .col("id")
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_measurements_household_person_time")
                    .table("measurements")
                    .col("household_id")
                    .col("person_id")
                    .col("observed_at")
                    .col("id")
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table("measurement_preferences")
                    .col(ColumnDef::new("account_id").big_integer().not_null())
                    .col(ColumnDef::new("person_id").big_integer().not_null())
                    .primary_key(Index::create().col("account_id").col("person_id"))
                    .foreign_key(
                        ForeignKey::create()
                            .from("measurement_preferences", "person_id")
                            .to("people", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .col(ColumnDef::new("hidden").boolean().not_null())
                    .foreign_key(
                        ForeignKey::create()
                            .from("measurement_preferences", "account_id")
                            .to("accounts", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        // SeaQuery's schema builders do not model RLS policies, role grants,
        // or a SQL function bound to the current tenant and account settings.
        manager
            .get_connection()
            .execute_unprepared(include_str!("../measurement-access.sql"))
            .await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}
