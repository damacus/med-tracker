use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

const STATUSES: [&str; 7] = [
    "discussed",
    "planned",
    "sent",
    "acknowledged",
    "booked",
    "attended",
    "closed",
];

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table("referrals")
                    .col(ColumnDef::new("id").uuid().not_null().primary_key())
                    .col(ColumnDef::new("person_id").big_integer().not_null())
                    .col(ColumnDef::new("title").text().not_null())
                    .col(status())
                    .foreign_key(
                        ForeignKey::create()
                            .from("referrals", "person_id")
                            .to("people", "id"),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("referrals_person_id_idx")
                    .table("referrals")
                    .col("person_id")
                    .col("id")
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table("referral_evidence")
                    .col(ColumnDef::new("id").uuid().not_null().primary_key())
                    .col(ColumnDef::new("referral_id").uuid().not_null())
                    .col(status())
                    .col(
                        ColumnDef::new("kind")
                            .text()
                            .not_null()
                            .check(Expr::col("kind").is_in([
                                "initial",
                                "current",
                                "historical",
                                "correction",
                            ])),
                    )
                    .col(ColumnDef::new("source").text().not_null())
                    .col(ColumnDef::new("event_date").text())
                    .col(ColumnDef::new("factual_update").text())
                    .col(ColumnDef::new("private_notes").text())
                    .col(ColumnDef::new("expected_window").text())
                    .col(ColumnDef::new("closure_reason").text().check(
                        Expr::col("closure_reason").is_in([
                            "completed",
                            "declined_by_provider",
                            "withdrawn_by_patient",
                            "no_longer_required",
                            "other",
                        ]),
                    ))
                    .col(ColumnDef::new("closure_wording").text())
                    .col(
                        ColumnDef::new("recorded_at")
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new("recorded_by_account_id")
                            .big_integer()
                            .not_null(),
                    )
                    .col(ColumnDef::new("recorded_by_name").text())
                    .foreign_key(
                        ForeignKey::create()
                            .from("referral_evidence", "referral_id")
                            .to("referrals", "id"),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("referral_evidence_referral_date_idx")
                    .table("referral_evidence")
                    .col("referral_id")
                    .col("event_date")
                    .col("recorded_at")
                    .col("id")
                    .to_owned(),
            )
            .await?;
        // SeaORM SchemaManager and SeaQuery do not expose PostgreSQL grants
        // or forced row-level security and policy DDL.
        manager
            .get_connection()
            .execute_unprepared(include_str!("../referral-access.sql"))
            .await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}

fn status() -> ColumnDef {
    ColumnDef::new("status")
        .text()
        .not_null()
        .check(Expr::col("status").is_in(STATUSES))
        .to_owned()
}
