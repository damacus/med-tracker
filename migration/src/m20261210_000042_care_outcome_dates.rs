//! To roll back the application, run the previous binary against the upgraded schema.
//! Its care-history columns remain available, and the retention trigger keeps capturing
//! dates for future reads. Previously retained rows have no resolution version ID and
//! the ledger envelope omits due fields, so their new columns stay NULL.

use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_query::{Asterisk, Expr, ExprTrait, Func, Query};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let retained = "retained_care_events";
        manager
            .alter_table(
                Table::alter()
                    .table(retained)
                    .add_column(ColumnDef::new("scheduled_at").timestamp())
                    .add_column(ColumnDef::new("window_starts_on").date())
                    .add_column(ColumnDef::new("window_ends_on").date())
                    .to_owned(),
            )
            .await?;
        let db = manager.get_connection();
        // SeaQuery lacks PL/pgSQL trigger bodies accessing OLD, PostgreSQL security-barrier
        // view options and grants. Keep the original subject-scoped view as the row source.
        db.execute_unprepared(include_str!("../care-outcome-dates.sql"))
            .await?;
        let records = "personal_care_record_events";
        let live = "medication_dose_occurrences";
        let outcome = Expr::col((records, "kind")).eq(1);
        let mut query = Query::select();
        query
            .column((records, Asterisk))
            .from(("public", records))
            .left_join(
                ("public", live),
                outcome
                    .clone()
                    .and(Expr::col((records, "id")).equals((live, "id"))),
            )
            .left_join(
                ("public", retained),
                outcome
                    .and(Expr::col((records, "id")).equals((retained, "id")))
                    .and(Expr::col((records, "kind")).equals((retained, "kind")))
                    .and(Expr::col((records, "person_id")).equals((retained, "person_id"))),
            );
        for column in ["scheduled_at", "window_starts_on", "window_ends_on"] {
            query.expr_as(
                Func::coalesce([Expr::col((live, column)), Expr::col((retained, column))]),
                column,
            );
        }
        let select = db.get_database_backend().build(&query);
        db.execute_unprepared(&format!(
            "CREATE VIEW public.personal_care_records WITH (security_barrier=true) AS {select};
             REVOKE ALL ON public.personal_care_records FROM PUBLIC, med_tracker_app;
             GRANT SELECT ON public.personal_care_records TO med_tracker_app"
        ))
        .await?;
        Ok(())
    }
}
