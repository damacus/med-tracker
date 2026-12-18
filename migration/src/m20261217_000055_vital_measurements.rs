use sea_orm_migration::{prelude::*, sea_orm::TransactionTrait};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let transaction = manager.get_connection().begin().await?;
        let schema = SchemaManager::new(&transaction);
        let mut alter = Table::alter();
        alter
            .table("measurements")
            .add_column(ColumnDef::new("vitals").json_binary())
            .add_column(
                ColumnDef::new("kind")
                    .text()
                    .default("body_weight")
                    .not_null()
                    .check(Expr::col("kind").is_in([
                        "body_weight",
                        "temperature",
                        "blood_pressure",
                        "height",
                        "pulse",
                        "oxygen_saturation",
                        "blood_glucose",
                        "pain",
                        "body_measurement",
                    ])),
            );
        let clinical_columns = [
            "observed_at",
            "original_observed_at",
            "offset_seconds",
            "time_zone",
            "local_date",
            "value",
            "unit",
            "kg",
            "vitals",
            "note",
        ];
        for column in &clinical_columns[..8] {
            alter.modify_column(ColumnDef::new(*column).null());
        }
        schema.alter_table(alter).await?;

        // SeaQuery cannot express column grants, RLS policies or PostgreSQL's FORCE RLS option.
        // The schema owner redacts existing tombstones under the DDL lock before restoring RLS.
        transaction
            .execute_unprepared("ALTER TABLE public.measurements NO FORCE ROW LEVEL SECURITY")
            .await?;
        let mut redact = Query::update();
        redact
            .table("measurements")
            .and_where(Expr::col("deleted_at").is_not_null());
        for column in clinical_columns {
            redact.value(column, Expr::null());
        }
        transaction.execute(&redact).await?;
        transaction
            .execute_unprepared(
                "ALTER TABLE public.measurements FORCE ROW LEVEL SECURITY;
             ALTER POLICY personal_care_timeline_measurements ON public.measurements
             USING (kind = 'body_weight' AND deleted_at IS NULL
                AND person_id = (SELECT public.current_care_history_subject()));
             GRANT UPDATE (original_observed_at, vitals) ON public.measurements TO med_tracker_app",
            )
            .await?;
        transaction.commit().await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}
