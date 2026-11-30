use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_query::{
    Expr, ExprTrait, Func, Order, Query, SelectStatement, UnionType,
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let retained = Alias::new("retained_care_events");
        manager
            .create_table(
                Table::create()
                    .table(retained.clone())
                    .col(ColumnDef::new(Alias::new("id")).big_integer().not_null())
                    .col(ColumnDef::new(Alias::new("kind")).integer().not_null())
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
                        ColumnDef::new(Alias::new("occurred_at"))
                            .timestamp()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("recorded_at"))
                            .timestamp()
                            .not_null(),
                    )
                    .col(ColumnDef::new(Alias::new("title")).text())
                    .col(ColumnDef::new(Alias::new("ended_on")).date())
                    .col(ColumnDef::new(Alias::new("recorder_membership_id")).big_integer())
                    .col(ColumnDef::new(Alias::new("notes")).text())
                    .col(ColumnDef::new(Alias::new("detail")).text())
                    .col(ColumnDef::new(Alias::new("reason")).text())
                    .col(ColumnDef::new(Alias::new("recorded_by")).text())
                    .primary_key(
                        Index::create()
                            .col(Alias::new("kind"))
                            .col(Alias::new("id")),
                    )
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
                    .name("idx_retained_care_events_person_time")
                    .table(retained)
                    .col(Alias::new("person_id"))
                    .col(Alias::new("occurred_at"))
                    .col(Alias::new("kind"))
                    .col(Alias::new("id"))
                    .to_owned(),
            )
            .await?;
        let db = manager.get_connection();
        // SeaQuery lacks PL/pgSQL trigger bodies with OLD and TG_TABLE_NAME,
        // RLS and security-barrier view DDL. The trigger copies OLD inside the
        // delete transaction. The migration owner already has CREATE on public.
        db.execute_unprepared(include_str!("../care-history.sql"))
            .await?;
        let query = observations()
            .union(UnionType::All, administrations())
            .union(UnionType::All, retained_administrations())
            .union(UnionType::All, dose_outcomes())
            .union(UnionType::All, retained_care_events())
            .to_owned();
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

fn subject_scope(person: Expr) -> Expr {
    person.in_subquery(
        Query::select()
            .expr(Func::cust("public.current_care_history_subject"))
            .to_owned(),
    )
}

fn empty_text() -> Expr {
    Expr::val(None::<String>).cast_as("text")
}

fn observations() -> SelectStatement {
    Query::select()
        .columns(["id", "person_id"])
        .expr_as(Expr::val(2), "kind")
        .expr_as(Expr::col("started_on").cast_as("timestamp"), "occurred_at")
        .column("title")
        .expr_as(Expr::val(None::<i32>).cast_as("numeric"), "dose_amount")
        .expr_as(empty_text(), "dose_unit")
        .column("notes")
        .expr_as(Expr::col("action_taken"), "detail")
        .expr_as(empty_text(), "reason")
        .expr_as(
            recorded_by("health_events", "HealthEvent", Order::Asc),
            "recorded_by",
        )
        .column("ended_on")
        .expr_as(
            Expr::val(None::<i64>).cast_as("bigint"),
            "recorder_membership_id",
        )
        .from(("public", "health_events"))
        .and_where(subject_scope(Expr::col("person_id")))
        .to_owned()
}

fn medication_history(source: &'static str) -> SelectStatement {
    Query::select()
        .from(("public", source))
        .left_join(
            ("public", "schedules"),
            Expr::col(("schedules", "id")).equals((source, "schedule_id")),
        )
        .left_join(
            ("public", "person_medications"),
            Expr::col(("person_medications", "id")).equals((source, "person_medication_id")),
        )
        .column((source, "id"))
        .expr_as(subject_from_dose_source(), "person_id")
        .and_where(subject_scope(subject_from_dose_source()))
        .to_owned()
}

fn subject_from_dose_source() -> Expr {
    Func::coalesce([
        Expr::col(("schedules", "person_id")),
        Expr::col(("person_medications", "person_id")),
    ])
    .into()
}

fn administrations() -> SelectStatement {
    let takes = "medication_takes";
    medication_history(takes)
        .left_join(
            ("public", "medications"),
            Expr::col(("medications", "id")).eq(Func::coalesce([
                Expr::col((takes, "taken_from_medication_id")),
                Expr::col(("schedules", "medication_id")),
                Expr::col(("person_medications", "medication_id")),
            ])),
        )
        .expr_as(Expr::val(0), "kind")
        .expr_as(Expr::col((takes, "taken_at")), "occurred_at")
        .expr_as(Expr::col(("medications", "name")), "title")
        .columns([(takes, "dose_amount"), (takes, "dose_unit")])
        .expr_as(empty_text(), "notes")
        .expr_as(empty_text(), "detail")
        .expr_as(empty_text(), "reason")
        .expr_as(
            recorded_by(takes, "MedicationTake", Order::Asc),
            "recorded_by",
        )
        .expr_as(Expr::val(None::<String>).cast_as("date"), "ended_on")
        .expr_as(
            Expr::val(None::<i64>).cast_as("bigint"),
            "recorder_membership_id",
        )
        .and_where(Expr::col((takes, "taken_at")).is_not_null())
        .to_owned()
}

fn retained_administrations() -> SelectStatement {
    Query::select()
        .columns(["id", "person_id"])
        .expr_as(Expr::val(0), "kind")
        .expr_as(Expr::col("taken_at"), "occurred_at")
        .expr_as(Expr::col("medicine"), "title")
        .columns(["dose_amount", "dose_unit"])
        .expr_as(empty_text(), "notes")
        .expr_as(empty_text(), "detail")
        .expr_as(empty_text(), "reason")
        .column("recorded_by")
        .expr_as(Expr::val(None::<String>).cast_as("date"), "ended_on")
        .expr_as(
            Expr::val(None::<i64>).cast_as("bigint"),
            "recorder_membership_id",
        )
        .from(("public", "retained_administrations"))
        .and_where(subject_scope(Expr::col("person_id")))
        .to_owned()
}

fn dose_outcomes() -> SelectStatement {
    let outcomes = "medication_dose_occurrences";
    medication_history(outcomes)
        .left_join(
            ("public", "medications"),
            Expr::col(("medications", "id")).eq(Func::coalesce([
                Expr::col(("schedules", "medication_id")),
                Expr::col(("person_medications", "medication_id")),
            ])),
        )
        .expr_as(Expr::val(1), "kind")
        .expr_as(Expr::col((outcomes, "resolved_at")), "occurred_at")
        .expr_as(Expr::col(("medications", "name")), "title")
        .expr_as(Expr::val(None::<i32>).cast_as("numeric"), "dose_amount")
        .expr_as(empty_text(), "dose_unit")
        .expr_as(Expr::col((outcomes, "note")), "notes")
        .expr_as(Expr::col((outcomes, "outcome")), "detail")
        .column((outcomes, "reason"))
        .expr_as(
            recorded_by(outcomes, "MedicationDoseOccurrence", Order::Desc),
            "recorded_by",
        )
        .expr_as(Expr::val(None::<String>).cast_as("date"), "ended_on")
        .expr_as(
            Expr::col((outcomes, "resolved_by_membership_id")),
            "recorder_membership_id",
        )
        .and_where(Expr::col((outcomes, "resolved_at")).is_not_null())
        .to_owned()
}

fn retained_care_events() -> SelectStatement {
    Query::select()
        .columns(["id", "person_id", "kind", "occurred_at", "title"])
        .expr_as(Expr::val(None::<i32>).cast_as("numeric"), "dose_amount")
        .expr_as(empty_text(), "dose_unit")
        .columns([
            "notes",
            "detail",
            "reason",
            "recorded_by",
            "ended_on",
            "recorder_membership_id",
        ])
        .from(("public", "retained_care_events"))
        .and_where(subject_scope(Expr::col("person_id")))
        .to_owned()
}

fn recorded_by(source: &'static str, item_type: &'static str, order: Order) -> Expr {
    Expr::from(
        Query::select()
            .column(("versions", "whodunnit"))
            .from(("public", "versions"))
            .and_where(Expr::col(("versions", "item_type")).eq(item_type))
            .and_where(Expr::col(("versions", "item_id")).equals((source, "id")))
            .and_where(Expr::col(("versions", "event")).is_in(["create", "update"]))
            .order_by(("versions", "id"), order)
            .limit(1)
            .to_owned(),
    )
}
