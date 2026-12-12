use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_query::{Expr, ExprTrait, Func, Order, Query};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let mut profile = Table::create();
        profile
            .table("person_dose_slots")
            .col(ColumnDef::new("person_id").big_integer().primary_key())
            .col(
                ColumnDef::new("revision")
                    .big_integer()
                    .not_null()
                    .default(1),
            )
            .foreign_key(
                ForeignKey::create()
                    .from("person_dose_slots", "person_id")
                    .to("people", "id")
                    .on_delete(ForeignKeyAction::Cascade),
            );
        for name in ["breakfast", "lunch", "tea_time", "bedtime"] {
            profile.col(ColumnDef::new(name).time());
        }
        manager.create_table(profile.to_owned()).await?;
        manager
            .create_table(
                Table::create()
                    .table("schedule_slot_changes")
                    .col(ColumnDef::new("plan_id").text().not_null())
                    .col(ColumnDef::new("clinical_revision").big_integer().not_null())
                    .col(ColumnDef::new("effective_on").date().not_null())
                    .col(ColumnDef::new("changed_at").timestamp().not_null())
                    .col(ColumnDef::new("previous_times").json_binary().not_null())
                    .col(ColumnDef::new("next_times").json_binary().not_null())
                    .col(ColumnDef::new("previous_slots").json_binary())
                    .col(ColumnDef::new("next_slots").json_binary())
                    .primary_key(Index::create().col("plan_id").col("clinical_revision"))
                    .foreign_key(
                        ForeignKey::create()
                            .from("schedule_slot_changes", "plan_id")
                            .to("person_schedules", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table("restored_schedule_slot_changes")
                    .col(ColumnDef::new("schedule_id").big_integer().primary_key())
                    .col(ColumnDef::new("household_id").big_integer().not_null())
                    .col(ColumnDef::new("changes").json_binary().not_null())
                    .foreign_key(
                        ForeignKey::create()
                            .from(
                                "restored_schedule_slot_changes",
                                ("schedule_id", "household_id"),
                            )
                            .to("schedules", ("id", "household_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        let db = manager.get_connection();
        // SeaQuery has no PostgreSQL policy or grant DDL. The temporary owner
        // read policy permits the one-time seed under FORCE ROW LEVEL SECURITY.
        db.execute_unprepared("CREATE POLICY dose_slot_seed ON public.notification_preferences FOR SELECT TO med_tracker_owner USING (true)").await?;
        let select = Query::select()
            .columns([
                "person_id",
                "morning_time",
                "afternoon_time",
                "evening_time",
                "night_time",
            ])
            .from("notification_preferences")
            .to_owned();
        let seed = Query::insert()
            .into_table("person_dose_slots")
            .columns(["person_id", "breakfast", "lunch", "tea_time", "bedtime"])
            .select_from(select)
            .map_err(|error| DbErr::Migration(error.to_string()))?
            .to_owned();
        db.execute(&seed).await?;
        // SeaQuery has no ALTER TABLE FORCE RLS or trigger-state builder. The
        // migration owner holds table locks until commit. Historical executions
        // are excluded, and every update changes only equivalent timing metadata.
        db.execute_unprepared(
            "ALTER TABLE public.person_schedules NO FORCE ROW LEVEL SECURITY;
            ALTER TABLE public.household_memberships NO FORCE ROW LEVEL SECURITY;
            ALTER TABLE public.shared_schedule_states NO FORCE ROW LEVEL SECURITY;
            ALTER TABLE public.schedules NO FORCE ROW LEVEL SECURITY;
            ALTER TABLE public.shared_schedule_states DISABLE TRIGGER shared_schedule_guard;
            ALTER TABLE public.schedules DISABLE TRIGGER shared_execution_guard",
        )
        .await?;
        for table in ["person_schedules", "shared_schedule_states", "schedules"] {
            adopt_matches(manager, table).await?;
        }
        db.execute_unprepared(
            "ALTER TABLE public.schedules ENABLE TRIGGER shared_execution_guard;
            ALTER TABLE public.shared_schedule_states ENABLE TRIGGER shared_schedule_guard;
            ALTER TABLE public.schedules FORCE ROW LEVEL SECURITY;
            ALTER TABLE public.household_memberships FORCE ROW LEVEL SECURITY;
            ALTER TABLE public.shared_schedule_states FORCE ROW LEVEL SECURITY;
            ALTER TABLE public.person_schedules FORCE ROW LEVEL SECURITY",
        )
        .await?;
        db.execute_unprepared(include_str!("../dose-slots.sql"))
            .await?;
        Ok(())
    }
}

async fn adopt_matches(manager: &SchemaManager<'_>, table: &'static str) -> Result<(), DbErr> {
    let db = manager.get_connection();
    let names = ["breakfast", "lunch", "tea_time", "bedtime"];
    let mut offset = 0;
    loop {
        let mut select = Query::select();
        select
            .from(table)
            .inner_join(
                "person_dose_slots",
                Expr::col((table, "person_id")).equals(("person_dose_slots", "person_id")),
            )
            .column((table, "id"))
            .column((table, "schedule_type"))
            .expr_as(
                Expr::col((table, "schedule_config")).cast_as("text"),
                "config",
            )
            .and_where(Expr::col((table, "retired_at")).is_null())
            .and_where(Expr::col((table, "schedule_type")).is_in([0, 1]))
            .order_by((table, "id"), Order::Asc)
            .limit(256)
            .offset(offset);
        if table == "schedules" {
            select.and_where(Expr::col((table, "execution_ended_at")).is_null());
            let elsewhere = Query::select()
                .expr(1)
                .from("household_memberships")
                .and_where(
                    Expr::col(("household_memberships", "person_id")).equals((table, "person_id")),
                )
                .and_where(
                    Expr::col(("household_memberships", "household_id"))
                        .ne(Expr::col((table, "household_id"))),
                )
                .and_where(Expr::col(("household_memberships", "revoked_at")).is_null())
                .and_where(
                    Expr::col(("household_memberships", "status")).is_in(["active", "suspended"]),
                )
                .to_owned();
            select.and_where(
                Expr::col((table, "person_schedule_id"))
                    .is_not_null()
                    .or(Expr::exists(elsewhere).not()),
            );
        }
        for name in names {
            select.expr_as(
                Func::cust("to_char").args([
                    Expr::col(("person_dose_slots", name)),
                    Expr::val("HH24:MI:SS.US"),
                ]),
                name,
            );
        }
        let rows = db
            .query_all_raw(db.get_database_backend().build(&select.to_owned()))
            .await?;
        for row in &rows {
            let kind: i32 = row.try_get("", "schedule_type")?;
            let raw: String = row.try_get("", "config")?;
            let mut config: serde_json::Value =
                serde_json::from_str(&raw).map_err(|err| DbErr::Migration(err.to_string()))?;
            let Some(times) = config["times"].as_array() else {
                continue;
            };
            if !matches!((kind, times.len()), (0, 1) | (1, 2..=4)) {
                continue;
            }
            let mut profile = Vec::new();
            for name in names {
                profile.push((name, row.try_get::<Option<String>>("", name)?));
            }
            let mut slots = Vec::new();
            for value in times {
                let Some(time) = value.as_str() else { break };
                let precise = format!("{time}:00.000000");
                let mut candidates = profile
                    .iter()
                    .filter(|(_, stored)| stored.as_deref() == Some(&precise));
                let Some((name, _)) = candidates.next() else {
                    break;
                };
                if candidates.next().is_some() || slots.contains(name) {
                    break;
                }
                slots.push(*name);
            }
            if slots.len() != times.len() {
                continue;
            }
            config["dose_slots"] = serde_json::json!(slots);
            let id = if table == "schedules" {
                Expr::val(row.try_get::<i64>("", "id")?)
            } else {
                Expr::val(row.try_get::<String>("", "id")?)
            };
            let update = Query::update()
                .table(table)
                .value(
                    "schedule_config",
                    Expr::val(config.to_string()).cast_as("jsonb"),
                )
                .and_where(Expr::col("id").eq(id))
                .to_owned();
            db.execute(&update).await?;
        }
        if rows.len() < 256 {
            return Ok(());
        }
        offset += 256;
    }
}
