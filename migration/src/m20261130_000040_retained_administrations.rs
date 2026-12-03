use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_query::{Expr, ExprTrait, Func, Query, UnionType};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let retained = Alias::new("retained_administrations");
        manager
            .create_table(
                Table::create()
                    .table(retained.clone())
                    .col(ColumnDef::new(Alias::new("id")).big_integer().primary_key())
                    .col(
                        ColumnDef::new(Alias::new("person_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("origin_household_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("taken_at"))
                            .timestamp()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("recorded_at"))
                            .timestamp()
                            .not_null(),
                    )
                    .col(ColumnDef::new(Alias::new("dose_amount")).decimal_len(10, 2))
                    .col(ColumnDef::new(Alias::new("dose_unit")).text())
                    .col(ColumnDef::new(Alias::new("medicine")).text())
                    .col(ColumnDef::new(Alias::new("recorded_by")).text())
                    .col(ColumnDef::new(Alias::new("stock_medication_id")).big_integer())
                    .col(ColumnDef::new(Alias::new("stock_location_id")).big_integer())
                    .foreign_key(
                        ForeignKey::create()
                            .from(retained.clone(), Alias::new("person_id"))
                            .to(Alias::new("people"), Alias::new("id")),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_retained_administrations_person_time")
                    .table(retained)
                    .col(Alias::new("person_id"))
                    .col(Alias::new("taken_at"))
                    .col(Alias::new("id"))
                    .to_owned(),
            )
            .await?;
        let db = manager.get_connection();
        // SeaQuery can express the union, but lacks view security options, RLS,
        // grants or PL/pgSQL trigger bodies that copy OLD inside the purge
        // transaction. The helper lives in the existing owner-writable schema.
        db.execute_unprepared(include_str!("../retained-administrations.sql"))
            .await?;
        let columns = [
            "id",
            "person_id",
            "taken_at",
            "dose_amount",
            "dose_unit",
            "medicine",
        ];
        let query = Query::select()
            .columns(columns)
            .from(("public", "live_personal_taken_doses"))
            .union(
                UnionType::All,
                Query::select()
                    .columns(columns)
                    .from(("public", "retained_administrations"))
                    .and_where(
                        Expr::col("person_id").in_subquery(
                            Query::select()
                                .column("person_id")
                                .from(("public", "accounts"))
                                .and_where(
                                    Expr::col("id")
                                        .eq(Func::cust("med_tracker.current_account_id")),
                                )
                                .and_where(Expr::col("active").eq(true))
                                .and_where(Expr::col("status").eq(2))
                                .to_owned(),
                        ),
                    )
                    .to_owned(),
            )
            .to_owned();
        let select = db.get_database_backend().build(&query);
        db.execute_unprepared(&format!(
            "CREATE VIEW public.personal_taken_doses WITH (security_barrier=true) AS {select};
             REVOKE ALL ON public.personal_taken_doses FROM PUBLIC, med_tracker_app;
             GRANT SELECT ON public.personal_taken_doses TO med_tracker_app"
        ))
        .await?;
        Ok(())
    }
}
