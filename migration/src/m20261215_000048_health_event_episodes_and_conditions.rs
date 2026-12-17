use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_query::{
    Expr, ExprTrait, Func, Order, Query, SelectStatement, UnionType,
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let health_events = Alias::new("health_events");
        manager
            .alter_table(
                Table::alter()
                    .table(health_events.clone())
                    .add_column(ColumnDef::new(Alias::new("started_time")).time())
                    .add_column(ColumnDef::new(Alias::new("ended_time")).time())
                    .add_column(ColumnDef::new(Alias::new("time_zone")).text())
                    .add_column(
                        ColumnDef::new(Alias::new("tags"))
                            .json_binary()
                            .not_null()
                            .default(Expr::cust("'[]'::jsonb")),
                    )
                    .add_column(ColumnDef::new(Alias::new("clinician_name")).text())
                    .add_column(ColumnDef::new(Alias::new("practice_name")).text())
                    .add_column(ColumnDef::new(Alias::new("source")).text())
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .name("idx_health_events_id_household_person")
                    .table(health_events.clone())
                    .unique()
                    .col(Alias::new("id"))
                    .col(Alias::new("household_id"))
                    .col(Alias::new("person_id"))
                    .to_owned(),
            )
            .await?;

        let entries = Alias::new("health_event_entries");
        manager
            .create_table(
                Table::create()
                    .table(entries.clone())
                    .col(
                        ColumnDef::new(Alias::new("id"))
                            .big_integer()
                            .not_null()
                            .auto_increment()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("household_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("health_event_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("person_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("portable_id"))
                            .text()
                            .not_null()
                            .default(Expr::cust("(gen_random_uuid())::text")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("entry_kind"))
                            .integer()
                            .not_null(),
                    )
                    .col(ColumnDef::new(Alias::new("occurred_on")).date().not_null())
                    .col(ColumnDef::new(Alias::new("occurred_time")).time())
                    .col(ColumnDef::new(Alias::new("time_zone")).text())
                    .col(ColumnDef::new(Alias::new("title")).text())
                    .col(ColumnDef::new(Alias::new("body")).text())
                    .col(ColumnDef::new(Alias::new("severity")).integer())
                    .col(ColumnDef::new(Alias::new("measurement_kind")).text())
                    .col(ColumnDef::new(Alias::new("measurement_value")).text())
                    .col(ColumnDef::new(Alias::new("measurement_unit")).text())
                    .col(ColumnDef::new(Alias::new("measurement_source")).text())
                    .col(ColumnDef::new(Alias::new("contact_kind")).text())
                    .col(ColumnDef::new(Alias::new("clinician_name")).text())
                    .col(ColumnDef::new(Alias::new("practice_name")).text())
                    .col(ColumnDef::new(Alias::new("action_taken")).text())
                    .col(ColumnDef::new(Alias::new("source")).text())
                    .col(
                        ColumnDef::new(Alias::new("tags"))
                            .json_binary()
                            .not_null()
                            .default(Expr::cust("'[]'::jsonb")),
                    )
                    .col(ColumnDef::new(Alias::new("recorded_by_membership_id")).big_integer())
                    .col(
                        ColumnDef::new(Alias::new("created_at"))
                            .custom(Alias::new("timestamp(6) without time zone"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("updated_at"))
                            .custom(Alias::new("timestamp(6) without time zone"))
                            .not_null(),
                    )
                    .check(Expr::col(Alias::new("entry_kind")).is_in([0, 1, 2]))
                    .check(
                        Expr::col(Alias::new("severity"))
                            .is_null()
                            .or(Expr::col(Alias::new("severity")).is_in([0, 1, 2])),
                    )
                    .check(Expr::col(Alias::new("measurement_source")).is_null().or(
                        Expr::col(Alias::new("measurement_source")).is_in([
                            "manual",
                            "device",
                            "clinician",
                        ]),
                    ))
                    .check(Expr::col(Alias::new("contact_kind")).is_null().or(
                        Expr::col(Alias::new("contact_kind")).is_in([
                            "gp_visit",
                            "clinic_visit",
                            "phone_call",
                            "urgent_care",
                            "hospital",
                            "pharmacy",
                            "other",
                        ]),
                    ))
                    .check(Expr::col(Alias::new("source")).is_null().or(
                        Expr::col(Alias::new("source")).is_in([
                            "patient",
                            "carer",
                            "clinician",
                            "device",
                            "imported",
                        ]),
                    ))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_health_event_entries_event")
                            .from(
                                entries.clone(),
                                (
                                    Alias::new("health_event_id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .to(
                                health_events.clone(),
                                (
                                    Alias::new("id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::NoAction),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_health_event_entries_recorded_by_membership")
                            .from(entries.clone(), Alias::new("recorded_by_membership_id"))
                            .to(Alias::new("household_memberships"), Alias::new("id"))
                            .on_delete(ForeignKeyAction::SetNull)
                            .on_update(ForeignKeyAction::NoAction),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .name("idx_health_event_entries_household_portable")
                    .table(entries.clone())
                    .unique()
                    .col(Alias::new("household_id"))
                    .col(Alias::new("portable_id"))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_health_event_entries_id_household")
                    .table(entries.clone())
                    .unique()
                    .col(Alias::new("id"))
                    .col(Alias::new("household_id"))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_health_event_entries_timeline")
                    .table(entries.clone())
                    .col((Alias::new("health_event_id"), IndexOrder::Asc))
                    .col((Alias::new("occurred_on"), IndexOrder::Desc))
                    .col((Alias::new("occurred_time"), IndexOrder::Desc))
                    .col((Alias::new("created_at"), IndexOrder::Desc))
                    .col((Alias::new("id"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_health_event_entries_person_date")
                    .table(entries.clone())
                    .col((Alias::new("household_id"), IndexOrder::Asc))
                    .col((Alias::new("person_id"), IndexOrder::Asc))
                    .col((Alias::new("occurred_on"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;

        let conditions = Alias::new("conditions");
        manager
            .create_table(
                Table::create()
                    .table(conditions.clone())
                    .col(
                        ColumnDef::new(Alias::new("id"))
                            .big_integer()
                            .not_null()
                            .auto_increment()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("household_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("person_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("portable_id"))
                            .text()
                            .not_null()
                            .default(Expr::cust("(gen_random_uuid())::text")),
                    )
                    .col(ColumnDef::new(Alias::new("title")).text().not_null())
                    .col(
                        ColumnDef::new(Alias::new("activity_status"))
                            .integer()
                            .not_null(),
                    )
                    .col(ColumnDef::new(Alias::new("certainty")).integer().not_null())
                    .col(
                        ColumnDef::new(Alias::new("provenance"))
                            .integer()
                            .not_null(),
                    )
                    .col(ColumnDef::new(Alias::new("started_on")).date())
                    .col(ColumnDef::new(Alias::new("ended_on")).date())
                    .col(ColumnDef::new(Alias::new("clinician_name")).text())
                    .col(ColumnDef::new(Alias::new("practice_name")).text())
                    .col(ColumnDef::new(Alias::new("notes")).text())
                    .col(
                        ColumnDef::new(Alias::new("created_at"))
                            .custom(Alias::new("timestamp(6) without time zone"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("updated_at"))
                            .custom(Alias::new("timestamp(6) without time zone"))
                            .not_null(),
                    )
                    .check(Expr::col(Alias::new("activity_status")).is_in([0, 1, 2, 3]))
                    .check(Expr::col(Alias::new("certainty")).is_in([0, 1, 2]))
                    .check(Expr::col(Alias::new("provenance")).is_in([0, 1, 2, 3]))
                    .check(
                        Expr::col(Alias::new("ended_on"))
                            .is_null()
                            .or(Expr::col(Alias::new("started_on")).is_null())
                            .or(Expr::col(Alias::new("started_on"))
                                .lte(Expr::col(Alias::new("ended_on")))),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_conditions_household")
                            .from(conditions.clone(), Alias::new("household_id"))
                            .to(Alias::new("households"), Alias::new("id"))
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::NoAction),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_conditions_person")
                            .from(conditions.clone(), Alias::new("person_id"))
                            .to(Alias::new("people"), Alias::new("id"))
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::NoAction),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_conditions_person_id_household")
                            .from(
                                conditions.clone(),
                                (Alias::new("person_id"), Alias::new("household_id")),
                            )
                            .to(
                                Alias::new("household_memberships"),
                                (Alias::new("person_id"), Alias::new("household_id")),
                            )
                            .on_delete(ForeignKeyAction::NoAction)
                            .on_update(ForeignKeyAction::NoAction),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .name("idx_conditions_household_portable")
                    .table(conditions.clone())
                    .unique()
                    .col(Alias::new("household_id"))
                    .col(Alias::new("portable_id"))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_conditions_id_household")
                    .table(conditions.clone())
                    .unique()
                    .col(Alias::new("id"))
                    .col(Alias::new("household_id"))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_conditions_id_household_person")
                    .table(conditions.clone())
                    .unique()
                    .col(Alias::new("id"))
                    .col(Alias::new("household_id"))
                    .col(Alias::new("person_id"))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_conditions_person_status")
                    .table(conditions.clone())
                    .col(Alias::new("household_id"))
                    .col(Alias::new("person_id"))
                    .col(Alias::new("activity_status"))
                    .col(Alias::new("id"))
                    .to_owned(),
            )
            .await?;

        let event_conditions = Alias::new("health_event_conditions");
        manager
            .create_table(
                Table::create()
                    .table(event_conditions.clone())
                    .col(
                        ColumnDef::new(Alias::new("id"))
                            .big_integer()
                            .not_null()
                            .auto_increment()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("household_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("person_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("health_event_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("condition_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(ColumnDef::new(Alias::new("notes")).text())
                    .col(
                        ColumnDef::new(Alias::new("created_at"))
                            .custom(Alias::new("timestamp(6) without time zone"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("updated_at"))
                            .custom(Alias::new("timestamp(6) without time zone"))
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_health_event_conditions_event")
                            .from(
                                event_conditions.clone(),
                                (
                                    Alias::new("health_event_id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .to(
                                health_events.clone(),
                                (
                                    Alias::new("id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::NoAction),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_health_event_conditions_condition")
                            .from(
                                event_conditions.clone(),
                                (
                                    Alias::new("condition_id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .to(
                                conditions.clone(),
                                (
                                    Alias::new("id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::NoAction),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .name("idx_health_event_conditions_unique")
                    .table(event_conditions.clone())
                    .unique()
                    .col(Alias::new("health_event_id"))
                    .col(Alias::new("condition_id"))
                    .to_owned(),
            )
            .await?;

        let relations = Alias::new("health_event_relations");
        manager
            .create_table(
                Table::create()
                    .table(relations.clone())
                    .col(
                        ColumnDef::new(Alias::new("id"))
                            .big_integer()
                            .not_null()
                            .auto_increment()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("household_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("person_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("health_event_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("related_health_event_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("relation_kind"))
                            .integer()
                            .not_null()
                            .default(0),
                    )
                    .col(
                        ColumnDef::new(Alias::new("created_at"))
                            .custom(Alias::new("timestamp(6) without time zone"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("updated_at"))
                            .custom(Alias::new("timestamp(6) without time zone"))
                            .not_null(),
                    )
                    .check(Expr::col(Alias::new("relation_kind")).is_in([0, 1, 2]))
                    .check(
                        Expr::col(Alias::new("health_event_id"))
                            .ne(Expr::col(Alias::new("related_health_event_id"))),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_health_event_relations_event")
                            .from(
                                relations.clone(),
                                (
                                    Alias::new("health_event_id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .to(
                                health_events.clone(),
                                (
                                    Alias::new("id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::NoAction),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_health_event_relations_related_event")
                            .from(
                                relations.clone(),
                                (
                                    Alias::new("related_health_event_id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .to(
                                health_events.clone(),
                                (
                                    Alias::new("id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::NoAction),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .name("idx_health_event_relations_unique")
                    .table(relations.clone())
                    .unique()
                    .col(Alias::new("health_event_id"))
                    .col(Alias::new("related_health_event_id"))
                    .to_owned(),
            )
            .await?;

        let dose_links = Alias::new("health_event_dose_links");
        manager
            .create_table(
                Table::create()
                    .table(dose_links.clone())
                    .col(
                        ColumnDef::new(Alias::new("id"))
                            .big_integer()
                            .not_null()
                            .auto_increment()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("household_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("person_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("health_event_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("medication_take_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(ColumnDef::new(Alias::new("entry_id")).big_integer())
                    .col(ColumnDef::new(Alias::new("reason")).text())
                    .col(
                        ColumnDef::new(Alias::new("created_at"))
                            .custom(Alias::new("timestamp(6) without time zone"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("updated_at"))
                            .custom(Alias::new("timestamp(6) without time zone"))
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_health_event_dose_links_event")
                            .from(
                                dose_links.clone(),
                                (
                                    Alias::new("health_event_id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .to(
                                health_events.clone(),
                                (
                                    Alias::new("id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::NoAction),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_health_event_dose_links_take")
                            .from(
                                dose_links.clone(),
                                (Alias::new("medication_take_id"), Alias::new("household_id")),
                            )
                            .to(
                                Alias::new("medication_takes"),
                                (Alias::new("id"), Alias::new("household_id")),
                            )
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::NoAction),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_health_event_dose_links_entry")
                            .from(
                                dose_links.clone(),
                                (Alias::new("entry_id"), Alias::new("household_id")),
                            )
                            .to(
                                entries.clone(),
                                (Alias::new("id"), Alias::new("household_id")),
                            )
                            .on_delete(ForeignKeyAction::SetNull)
                            .on_update(ForeignKeyAction::NoAction),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .name("idx_health_event_dose_links_unique")
                    .table(dose_links.clone())
                    .unique()
                    .col(Alias::new("health_event_id"))
                    .col(Alias::new("medication_take_id"))
                    .to_owned(),
            )
            .await?;

        let summaries = Alias::new("health_event_summaries");
        manager
            .create_table(
                Table::create()
                    .table(summaries.clone())
                    .col(
                        ColumnDef::new(Alias::new("id"))
                            .big_integer()
                            .not_null()
                            .auto_increment()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("household_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("health_event_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("person_id"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(ColumnDef::new(Alias::new("summary_text")).text().not_null())
                    .col(
                        ColumnDef::new(Alias::new("source_entry_ids"))
                            .json_binary()
                            .not_null()
                            .default(Expr::cust("'[]'::jsonb")),
                    )
                    .col(
                        ColumnDef::new(Alias::new("source_dose_link_ids"))
                            .json_binary()
                            .not_null()
                            .default(Expr::cust("'[]'::jsonb")),
                    )
                    .col(ColumnDef::new(Alias::new("model_name")).text().not_null())
                    .col(ColumnDef::new(Alias::new("content_etag")).text().not_null())
                    .col(
                        ColumnDef::new(Alias::new("generated_at"))
                            .custom(Alias::new("timestamp(6) without time zone"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("created_at"))
                            .custom(Alias::new("timestamp(6) without time zone"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(Alias::new("updated_at"))
                            .custom(Alias::new("timestamp(6) without time zone"))
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_health_event_summaries_event")
                            .from(
                                summaries.clone(),
                                (
                                    Alias::new("health_event_id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .to(
                                health_events,
                                (
                                    Alias::new("id"),
                                    Alias::new("household_id"),
                                    Alias::new("person_id"),
                                ),
                            )
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::NoAction),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .name("idx_health_event_summaries_event_unique")
                    .table(summaries)
                    .unique()
                    .col(Alias::new("health_event_id"))
                    .to_owned(),
            )
            .await?;

        let retained = Alias::new("retained_care_events");
        manager
            .alter_table(
                Table::alter()
                    .table(retained)
                    .add_column(ColumnDef::new(Alias::new("health_event_id")).big_integer())
                    .add_column(ColumnDef::new(Alias::new("started_time")).time())
                    .add_column(ColumnDef::new(Alias::new("ended_time")).time())
                    .add_column(ColumnDef::new(Alias::new("entry_kind")).text())
                    .add_column(ColumnDef::new(Alias::new("clinician_name")).text())
                    .add_column(ColumnDef::new(Alias::new("practice_name")).text())
                    .add_column(ColumnDef::new(Alias::new("measurement_summary")).text())
                    .add_column(ColumnDef::new(Alias::new("condition_titles")).text())
                    .to_owned(),
            )
            .await?;

        let db = manager.get_connection();
        // SeaQuery cannot express PostgreSQL ALTER TABLE CHECK jsonb_typeof/cross-column
        // constraints, expression unique indexes (LEAST/GREATEST), RLS/FORCE RLS,
        // role/sequence GRANT/REVOKE, PL/pgSQL trigger functions accessing OLD/TG_TABLE_NAME,
        // or CREATE VIEW ... WITH (security_barrier=true).
        db.execute_unprepared(include_str!("../health-episodes.sql"))
            .await?;

        let events_query = episodes()
            .union(UnionType::All, episode_entries())
            .union(UnionType::All, episode_dose_links())
            .union(UnionType::All, administrations())
            .union(UnionType::All, retained_administrations())
            .union(UnionType::All, dose_outcomes())
            .union(UnionType::All, retained_care_events())
            .to_owned();
        let events_select = db.get_database_backend().build(&events_query);
        db.execute_unprepared(&format!(
            "CREATE VIEW public.personal_care_record_events WITH (security_barrier=true) AS {events_select};
             REVOKE ALL ON public.personal_care_record_events FROM PUBLIC, med_tracker_app;"
        ))
        .await?;

        let records_select = db
            .get_database_backend()
            .build(&personal_care_records_query());
        db.execute_unprepared(&format!(
            "CREATE VIEW public.personal_care_records WITH (security_barrier=true) AS {records_select};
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

fn empty_time() -> Expr {
    Expr::val(None::<String>).cast_as("time")
}

fn empty_bigint() -> Expr {
    Expr::val(None::<i64>).cast_as("bigint")
}

fn empty_numeric() -> Expr {
    Expr::val(None::<i32>).cast_as("numeric")
}

fn empty_date() -> Expr {
    Expr::val(None::<String>).cast_as("date")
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

fn episodes() -> SelectStatement {
    let he = "health_events";
    let condition_titles = Expr::from(
        Query::select()
            .expr(
                Func::cust("string_agg")
                    .args([Expr::col(("conditions", "title")), Expr::val(", ")]),
            )
            .from_as(("public", "health_event_conditions"), "hec")
            .inner_join(
                ("public", "conditions"),
                Expr::col(("conditions", "id"))
                    .equals(("hec", "condition_id"))
                    .and(Expr::col(("conditions", "household_id")).equals(("hec", "household_id")))
                    .and(Expr::col(("conditions", "person_id")).equals(("hec", "person_id"))),
            )
            .and_where(Expr::col(("hec", "health_event_id")).equals((he, "id")))
            .and_where(Expr::col(("hec", "household_id")).equals((he, "household_id")))
            .and_where(Expr::col(("hec", "person_id")).equals((he, "person_id")))
            .to_owned(),
    );
    Query::select()
        .columns([(he, "id"), (he, "person_id")])
        .expr_as(Expr::val(2), "kind")
        .expr_as(
            Expr::col((he, "started_on")).cast_as("timestamp"),
            "occurred_at",
        )
        .column((he, "title"))
        .expr_as(empty_numeric(), "dose_amount")
        .expr_as(empty_text(), "dose_unit")
        .column((he, "notes"))
        .expr_as(Expr::col((he, "action_taken")), "detail")
        .expr_as(empty_text(), "reason")
        .expr_as(recorded_by(he, "HealthEvent", Order::Asc), "recorded_by")
        .column((he, "ended_on"))
        .expr_as(empty_bigint(), "recorder_membership_id")
        .column((he, "started_time"))
        .column((he, "ended_time"))
        .expr_as(empty_text(), "entry_kind")
        .column((he, "clinician_name"))
        .column((he, "practice_name"))
        .expr_as(empty_text(), "measurement_summary")
        .expr_as(Expr::col((he, "id")), "health_event_id")
        .expr_as(condition_titles, "condition_titles")
        .from(("public", he))
        .and_where(subject_scope(Expr::col((he, "person_id"))))
        .to_owned()
}

fn episode_entries() -> SelectStatement {
    let entries = "health_event_entries";
    let he = "health_events";
    let entry_kind_text = Expr::case(Expr::col((entries, "entry_kind")).eq(0), "note")
        .case(Expr::col((entries, "entry_kind")).eq(1), "observation")
        .case(Expr::col((entries, "entry_kind")).eq(2), "care_contact")
        .finally(empty_text());
    let measurement_summary = Expr::case(
        Expr::col((entries, "measurement_kind"))
            .is_not_null()
            .and(Expr::col((entries, "measurement_value")).is_not_null()),
        Func::cust("btrim").args([Func::cust("concat_ws")
            .args([
                Expr::val(" "),
                Func::cust("concat")
                    .args([Expr::col((entries, "measurement_kind")), Expr::val(":")])
                    .into(),
                Expr::col((entries, "measurement_value")),
                Expr::col((entries, "measurement_unit")),
            ])
            .into()]),
    )
    .finally(empty_text());
    Query::select()
        .columns([(entries, "id"), (entries, "person_id")])
        .expr_as(Expr::val(3), "kind")
        .expr_as(
            Expr::col((entries, "occurred_on")).cast_as("timestamp"),
            "occurred_at",
        )
        .expr_as(
            Func::coalesce::<[Expr; 2], Expr>([
                Func::cust("nullif")
                    .args([Expr::col((entries, "title")), Expr::val("")])
                    .into(),
                Expr::col((he, "title")),
            ]),
            "title",
        )
        .expr_as(empty_numeric(), "dose_amount")
        .expr_as(empty_text(), "dose_unit")
        .expr_as(Expr::col((entries, "body")), "notes")
        .expr_as(Expr::col((entries, "action_taken")), "detail")
        .expr_as(empty_text(), "reason")
        .expr_as(
            recorded_by(entries, "HealthEventEntry", Order::Asc),
            "recorded_by",
        )
        .expr_as(empty_date(), "ended_on")
        .expr_as(
            Expr::col((entries, "recorded_by_membership_id")),
            "recorder_membership_id",
        )
        .expr_as(Expr::col((entries, "occurred_time")), "started_time")
        .expr_as(empty_time(), "ended_time")
        .expr_as(entry_kind_text, "entry_kind")
        .column((entries, "clinician_name"))
        .column((entries, "practice_name"))
        .expr_as(measurement_summary, "measurement_summary")
        .column((entries, "health_event_id"))
        .expr_as(empty_text(), "condition_titles")
        .from(("public", entries))
        .inner_join(
            ("public", he),
            Expr::col((he, "id"))
                .equals((entries, "health_event_id"))
                .and(Expr::col((he, "household_id")).equals((entries, "household_id")))
                .and(Expr::col((he, "person_id")).equals((entries, "person_id"))),
        )
        .and_where(subject_scope(Expr::col((entries, "person_id"))))
        .to_owned()
}

fn episode_dose_links() -> SelectStatement {
    let dl = "health_event_dose_links";
    let mt = "medication_takes";
    let he = "health_events";
    let sched = "schedules";
    let pm = "person_medications";
    let med = "medications";
    Query::select()
        .columns([(dl, "id"), (dl, "person_id")])
        .expr_as(Expr::val(4), "kind")
        .expr_as(Expr::col((mt, "taken_at")), "occurred_at")
        .expr_as(Expr::col((med, "name")), "title")
        .columns([(mt, "dose_amount"), (mt, "dose_unit")])
        .expr_as(empty_text(), "notes")
        .expr_as(Expr::col((he, "title")), "detail")
        .column((dl, "reason"))
        .expr_as(
            recorded_by(dl, "HealthEventDoseLink", Order::Asc),
            "recorded_by",
        )
        .expr_as(empty_date(), "ended_on")
        .expr_as(empty_bigint(), "recorder_membership_id")
        .expr_as(empty_time(), "started_time")
        .expr_as(empty_time(), "ended_time")
        .expr_as(empty_text(), "entry_kind")
        .expr_as(empty_text(), "clinician_name")
        .expr_as(empty_text(), "practice_name")
        .expr_as(empty_text(), "measurement_summary")
        .column((dl, "health_event_id"))
        .expr_as(empty_text(), "condition_titles")
        .from(("public", dl))
        .inner_join(
            ("public", mt),
            Expr::col((mt, "id"))
                .equals((dl, "medication_take_id"))
                .and(Expr::col((mt, "household_id")).equals((dl, "household_id"))),
        )
        .inner_join(
            ("public", he),
            Expr::col((he, "id"))
                .equals((dl, "health_event_id"))
                .and(Expr::col((he, "household_id")).equals((dl, "household_id")))
                .and(Expr::col((he, "person_id")).equals((dl, "person_id"))),
        )
        .left_join(
            ("public", sched),
            Expr::col((sched, "id"))
                .equals((mt, "schedule_id"))
                .and(Expr::col((sched, "household_id")).equals((mt, "household_id"))),
        )
        .left_join(
            ("public", pm),
            Expr::col((pm, "id"))
                .equals((mt, "person_medication_id"))
                .and(Expr::col((pm, "household_id")).equals((mt, "household_id"))),
        )
        .left_join(
            ("public", med),
            Expr::col((med, "id")).eq(Func::coalesce([
                Expr::col((mt, "taken_from_medication_id")),
                Expr::col((sched, "medication_id")),
                Expr::col((pm, "medication_id")),
            ])),
        )
        .and_where(Expr::col((mt, "taken_at")).is_not_null())
        .and_where(subject_scope(Expr::col((dl, "person_id"))))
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
        .expr_as(empty_date(), "ended_on")
        .expr_as(empty_bigint(), "recorder_membership_id")
        .expr_as(empty_time(), "started_time")
        .expr_as(empty_time(), "ended_time")
        .expr_as(empty_text(), "entry_kind")
        .expr_as(empty_text(), "clinician_name")
        .expr_as(empty_text(), "practice_name")
        .expr_as(empty_text(), "measurement_summary")
        .expr_as(empty_bigint(), "health_event_id")
        .expr_as(empty_text(), "condition_titles")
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
        .expr_as(empty_date(), "ended_on")
        .expr_as(empty_bigint(), "recorder_membership_id")
        .expr_as(empty_time(), "started_time")
        .expr_as(empty_time(), "ended_time")
        .expr_as(empty_text(), "entry_kind")
        .expr_as(empty_text(), "clinician_name")
        .expr_as(empty_text(), "practice_name")
        .expr_as(empty_text(), "measurement_summary")
        .expr_as(empty_bigint(), "health_event_id")
        .expr_as(empty_text(), "condition_titles")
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
        .expr_as(empty_numeric(), "dose_amount")
        .expr_as(empty_text(), "dose_unit")
        .expr_as(Expr::col((outcomes, "note")), "notes")
        .expr_as(Expr::col((outcomes, "outcome")), "detail")
        .column((outcomes, "reason"))
        .expr_as(
            recorded_by(outcomes, "MedicationDoseOccurrence", Order::Desc),
            "recorded_by",
        )
        .expr_as(empty_date(), "ended_on")
        .expr_as(
            Expr::col((outcomes, "resolved_by_membership_id")),
            "recorder_membership_id",
        )
        .expr_as(empty_time(), "started_time")
        .expr_as(empty_time(), "ended_time")
        .expr_as(empty_text(), "entry_kind")
        .expr_as(empty_text(), "clinician_name")
        .expr_as(empty_text(), "practice_name")
        .expr_as(empty_text(), "measurement_summary")
        .expr_as(empty_bigint(), "health_event_id")
        .expr_as(empty_text(), "condition_titles")
        .and_where(Expr::col((outcomes, "resolved_at")).is_not_null())
        .to_owned()
}

fn retained_care_events() -> SelectStatement {
    Query::select()
        .columns(["id", "person_id", "kind", "occurred_at", "title"])
        .expr_as(empty_numeric(), "dose_amount")
        .expr_as(empty_text(), "dose_unit")
        .columns([
            "notes",
            "detail",
            "reason",
            "recorded_by",
            "ended_on",
            "recorder_membership_id",
            "started_time",
            "ended_time",
            "entry_kind",
            "clinician_name",
            "practice_name",
            "measurement_summary",
            "health_event_id",
            "condition_titles",
        ])
        .from(("public", "retained_care_events"))
        .and_where(subject_scope(Expr::col("person_id")))
        .to_owned()
}

fn personal_care_records_query() -> SelectStatement {
    let records = "personal_care_record_events";
    let live = "medication_dose_occurrences";
    let retained = "retained_care_events";
    let outcome = Expr::col((records, "kind")).eq(1);
    let mut query = Query::select();
    // Preserve exact 16 existing columns in identical order, then append the 8 new nullable columns.
    query
        .columns([
            (records, "id"),
            (records, "person_id"),
            (records, "kind"),
            (records, "occurred_at"),
            (records, "title"),
            (records, "dose_amount"),
            (records, "dose_unit"),
            (records, "notes"),
            (records, "detail"),
            (records, "reason"),
            (records, "recorded_by"),
            (records, "ended_on"),
            (records, "recorder_membership_id"),
        ])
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
    query
        .columns([
            (records, "started_time"),
            (records, "ended_time"),
            (records, "entry_kind"),
            (records, "clinician_name"),
            (records, "practice_name"),
            (records, "measurement_summary"),
            (records, "health_event_id"),
            (records, "condition_titles"),
        ])
        .to_owned()
}
