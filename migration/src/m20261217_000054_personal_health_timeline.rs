use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_query::{Expr, ExprTrait, Func, Query, SelectStatement, UnionType};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in [
            "medication_takes",
            "medication_dose_occurrences",
            "retained_administrations",
            "retained_care_events",
        ] {
            manager
                .alter_table(
                    Table::alter()
                        .table(table)
                        .add_column(ColumnDef::new("care_time_zone").text())
                        .to_owned(),
                )
                .await?;
        }
        for table in ["medication_dose_occurrences", "retained_care_events"] {
            manager
                .alter_table(
                    Table::alter()
                        .table(table)
                        .add_column(ColumnDef::new("scheduled_time_zone").text())
                        .to_owned(),
                )
                .await?;
        }
        let db = manager.get_connection();
        // SeaORM SchemaManager and SeaQuery can express the columns and projections, but
        // cannot define PostgreSQL RLS policies, trigger bodies, view security options or grants.
        db.execute_unprepared(include_str!("../personal-health-timeline.sql"))
            .await?;
        let timeline = episodes(false)
            .union(UnionType::All, episodes(true))
            .union(UnionType::All, notes())
            .union(UnionType::All, doses(false))
            .union(UnionType::All, doses(true))
            .union(UnionType::All, weights())
            .to_owned();
        for (name, query) in [
            ("personal_timeline_calendar", calendar()),
            ("personal_timeline_rows", timeline),
        ] {
            let select = db.get_database_backend().build(&query);
            db.execute_unprepared(&format!(
                "CREATE VIEW public.{name} WITH (security_barrier=true) AS {select};
                 REVOKE ALL ON public.{name} FROM PUBLIC, med_tracker_app;
                 GRANT SELECT ON public.{name} TO med_tracker_app"
            ))
            .await?;
        }
        Ok(())
    }
}

fn current_subject() -> Expr {
    Func::cust("public.current_care_history_subject").into()
}

fn calendar() -> SelectStatement {
    let memberships = "household_memberships";
    let household = "households";
    Query::select()
        .columns([
            (memberships, "id"),
            (memberships, "person_id"),
            (memberships, "joined_at"),
        ])
        .column((household, "timezone"))
        .from(("public", memberships))
        .inner_join(
            ("public", household),
            Expr::col((memberships, "household_id")).equals((household, "id")),
        )
        .and_where(Expr::col((memberships, "person_id")).eq(current_subject()))
        .and_where(Expr::col((memberships, "status")).eq("active"))
        .and_where(Expr::col((memberships, "revoked_at")).is_null())
        .and_where(Expr::col((household, "status")).eq("active"))
        .and_where(Expr::col((household, "lifecycle_state")).eq("active"))
        .to_owned()
}

fn null_as(ty: &'static str) -> Expr {
    Expr::val(None::<String>).cast_as(ty)
}

fn shifted(zone: Expr, instant: Expr) -> Expr {
    Func::cust("pg_catalog.timezone")
        .args([
            zone,
            Func::cust("pg_catalog.timezone")
                .args([Expr::val("UTC"), instant])
                .into(),
        ])
        .into()
}

fn empty_fields(query: &mut SelectStatement) {
    query
        .expr_as(Expr::val(false), "scheduled")
        .expr_as(null_as("date"), "window_start")
        .expr_as(null_as("date"), "window_end")
        .expr_as(null_as("uuid"), "reading_id");
}

fn utc_instant(day: Expr, clock: Expr, zone: Expr) -> Expr {
    Func::cust("pg_catalog.timezone")
        .args([
            Expr::val("UTC"),
            Func::cust("pg_catalog.timezone")
                .args([zone, day.add(clock)])
                .into(),
        ])
        .into()
}

fn episodes(ending: bool) -> SelectStatement {
    let day = if ending {
        Expr::col("ended_on")
    } else {
        Expr::col("occurred_at").cast_as("date")
    };
    let clock = Expr::col(if ending { "ended_time" } else { "started_time" });
    let zone = Expr::col("time_zone");
    let mut query = Query::select();
    query
        .columns(["id", "person_id"])
        .expr_as(Expr::val(i32::from(ending)), "kind")
        .expr_as(day.clone(), "day")
        .expr_as(clock.clone(), "local_time")
        .expr_as(utc_instant(day.clone(), clock, zone.clone()), "sort_at")
        .expr_as(zone, "zone")
        .from(("public", "personal_care_records_v2"))
        .and_where(Expr::col("kind").eq(2))
        .and_where(day.is_not_null());
    empty_fields(&mut query);
    query
}

fn notes() -> SelectStatement {
    let day = Expr::col("occurred_on");
    let clock = Expr::col("occurred_time");
    let zone = Expr::col("time_zone");
    let mut query = Query::select();
    query
        .columns(["id", "person_id"])
        .expr_as(Expr::val(2), "kind")
        .expr_as(day.clone(), "day")
        .expr_as(clock.clone(), "local_time")
        .expr_as(utc_instant(day, clock, zone.clone()), "sort_at")
        .expr_as(zone, "zone")
        .from(("public", "personal_episode_entries"));
    empty_fields(&mut query);
    query
}

fn doses(outcome: bool) -> SelectStatement {
    let records = "personal_care_records";
    let (live, retained) = if outcome {
        ("medication_dose_occurrences", "retained_care_events")
    } else {
        ("medication_takes", "retained_administrations")
    };
    let start = Expr::col((records, "window_starts_on"));
    let end = Expr::col((records, "window_ends_on"));
    let due = Expr::col((records, "scheduled_at"));
    let occurred = Expr::col((records, "occurred_at"));
    let single_day = start
        .clone()
        .is_not_null()
        .and(end.clone().is_null().or(end.clone().eq(start.clone())));
    let care_zone: Expr = Func::coalesce([
        Expr::col((live, "care_time_zone")),
        Expr::col((retained, "care_time_zone")),
        Expr::val("UTC"),
    ])
    .into();
    let (day, instant, zone) = if outcome {
        let due_zone: Expr = Func::coalesce([
            Expr::col((live, "scheduled_time_zone")),
            Expr::col((retained, "scheduled_time_zone")),
            Expr::val("UTC"),
        ])
        .into();
        let zone: Expr = Expr::case(single_day.clone(), due_zone)
            .finally(care_zone)
            .into();
        let instant: Expr = Expr::case(single_day.clone(), due).finally(occurred).into();
        (
            Expr::case(single_day.clone(), start.clone())
                .finally(shifted(zone.clone(), instant.clone()).cast_as("date"))
                .into(),
            instant,
            zone,
        )
    } else {
        (
            shifted(care_zone.clone(), occurred.clone()).cast_as("date"),
            occurred,
            care_zone,
        )
    };
    let mut query = Query::select();
    query
        .columns([(records, "id"), (records, "person_id")])
        .expr_as(Expr::val(if outcome { 4 } else { 3 }), "kind")
        .expr_as(day, "day")
        .expr_as(
            shifted(zone.clone(), instant.clone()).cast_as("time"),
            "local_time",
        )
        .expr_as(instant, "sort_at")
        .expr_as(zone, "zone")
        .expr_as(
            if outcome {
                single_day
            } else {
                Expr::val(false)
            },
            "scheduled",
        )
        .expr_as(start, "window_start")
        .expr_as(end, "window_end")
        .expr_as(null_as("uuid"), "reading_id")
        .from(("public", records))
        .left_join(
            ("public", live),
            Expr::col((records, "id")).equals((live, "id")),
        )
        .left_join(
            ("public", retained),
            Expr::col((records, "id"))
                .equals((retained, "id"))
                .and(Expr::col((records, "person_id")).equals((retained, "person_id")))
                .and(if outcome {
                    Expr::col((retained, "kind")).eq(1)
                } else {
                    Expr::val(true)
                }),
        )
        .and_where(Expr::col((records, "kind")).eq(i32::from(outcome)));
    if outcome {
        query.and_where(Expr::col((records, "detail")).eq("not_taken"));
    }
    query
}

fn weights() -> SelectStatement {
    let instant = Expr::col("observed_at");
    let zone = Expr::col("time_zone");
    let offset = Func::cust("pg_catalog.make_interval").args([
        Expr::val(0),
        Expr::val(0),
        Expr::val(0),
        Expr::val(0),
        Expr::val(0),
        Expr::val(0),
        Expr::col("offset_seconds"),
    ]);
    Query::select()
        .expr_as(Expr::col("internal_id"), "id")
        .column("person_id")
        .expr_as(Expr::val(5), "kind")
        .expr_as(Expr::col("local_date"), "day")
        .expr_as(instant.clone().add(offset).cast_as("time"), "local_time")
        .expr_as(instant, "sort_at")
        .expr_as(zone, "zone")
        .expr_as(Expr::val(false), "scheduled")
        .expr_as(null_as("date"), "window_start")
        .expr_as(null_as("date"), "window_end")
        .expr_as(Expr::col("id"), "reading_id")
        .from(("public", "measurements"))
        .and_where(Expr::col("deleted_at").is_null())
        .and_where(Expr::col("person_id").eq(current_subject()))
        .to_owned()
}
