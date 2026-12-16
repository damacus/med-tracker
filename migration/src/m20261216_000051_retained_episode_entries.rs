use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_query::{Expr, ExprTrait, Func, Query, SelectStatement, UnionType};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let retained = "retained_health_event_entries";
        manager
            .create_table(
                Table::create()
                    .table(retained)
                    .col(ColumnDef::new("id").big_integer().not_null().primary_key())
                    .col(ColumnDef::new("portable_id").text().not_null())
                    .col(ColumnDef::new("household_id").big_integer().not_null())
                    .col(ColumnDef::new("person_id").big_integer().not_null())
                    .col(ColumnDef::new("health_event_id").big_integer().not_null())
                    .col(ColumnDef::new("occurred_on").date().not_null())
                    .col(ColumnDef::new("occurred_time").time())
                    .col(ColumnDef::new("time_zone").text())
                    .col(ColumnDef::new("body").text().not_null())
                    .col(ColumnDef::new("recorded_by_membership_id").big_integer())
                    .col(
                        ColumnDef::new("created_at")
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(retained, "person_id")
                            .to("people", "id"),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_retained_entries_person_episode")
                    .table(retained)
                    .col("person_id")
                    .col("health_event_id")
                    .to_owned(),
            )
            .await?;
        let db = manager.get_connection();
        // SeaQuery cannot define PostgreSQL RLS, OLD-based retention triggers or security-barrier views.
        db.execute_unprepared(include_str!("../episode-entry-history.sql"))
            .await?;
        let query = entries("health_event_entries")
            .union(UnionType::All, entries(retained))
            .to_owned();
        let select = db.get_database_backend().build(&query);
        db.execute_unprepared(&format!(
            "CREATE VIEW public.personal_episode_entries WITH (security_barrier=true) AS {select};
             REVOKE ALL ON public.personal_episode_entries FROM PUBLIC, med_tracker_app;
             GRANT SELECT ON public.personal_episode_entries TO med_tracker_app"
        ))
        .await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}

fn entries(source: &'static str) -> SelectStatement {
    Query::select()
        .columns([
            "id",
            "person_id",
            "health_event_id",
            "occurred_on",
            "occurred_time",
            "time_zone",
            "body",
            "recorded_by_membership_id",
        ])
        .from(("public", source))
        .and_where(
            Expr::col("person_id").in_subquery(
                Query::select()
                    .expr(Func::cust("public.current_care_history_subject"))
                    .to_owned(),
            ),
        )
        .to_owned()
}
