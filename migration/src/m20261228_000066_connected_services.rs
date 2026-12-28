use sea_orm_migration::prelude::*;

const CONNECTIONS: &str = "connected_service_connections";
const ATTEMPTS: &str = "connected_service_oauth_attempts";
const SYNC_STATES: &str = "connected_service_sync_states";
const OBSERVATIONS: &str = "connected_service_observations";

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(CONNECTIONS)
                    .col(ColumnDef::new("id").uuid().not_null().primary_key())
                    .col(ColumnDef::new("person_id").big_integer().not_null())
                    .col(ColumnDef::new("provider").text().not_null())
                    .col(ColumnDef::new("external_profile_hash").text().not_null())
                    .col(ColumnDef::new("credentials").binary())
                    .col(ColumnDef::new("categories").json_binary().not_null())
                    .col(ColumnDef::new("start_date").date().not_null())
                    .col(
                        ColumnDef::new("generation")
                            .big_integer()
                            .not_null()
                            .check(Expr::col("generation").gt(0)),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(CONNECTIONS, "person_id")
                            .to("people", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .index(Index::create().unique().col("person_id").col("provider"))
                    .index(
                        Index::create()
                            .name("connected_service_provider_profile_key")
                            .unique()
                            .col("provider")
                            .col("external_profile_hash"),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(SYNC_STATES)
                    .col(ColumnDef::new("window_end").timestamp_with_time_zone())
                    .col(ColumnDef::new("high_water").timestamp_with_time_zone())
                    .col(ColumnDef::new("subscription").text())
                    .col(ColumnDef::new("connection_id").uuid().not_null())
                    .col(ColumnDef::new("category").text().not_null())
                    .col(ColumnDef::new("cursor").text())
                    .col(ColumnDef::new("modified_since").timestamp_with_time_zone())
                    .col(ColumnDef::new("last_success").timestamp_with_time_zone())
                    .primary_key(Index::create().col("connection_id").col("category"))
                    .foreign_key(&mut connection_key(SYNC_STATES))
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(OBSERVATIONS)
                    .col(ColumnDef::new("id").uuid().not_null().primary_key())
                    .col(ColumnDef::new("connection_id").uuid().not_null())
                    .col(ColumnDef::new("category").text().not_null())
                    .col(ColumnDef::new("external_id_hash").text().not_null())
                    .col(
                        ColumnDef::new("modified")
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new("observed_at")
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(ColumnDef::new("payload").binary().not_null())
                    .foreign_key(&mut connection_key(OBSERVATIONS))
                    .index(
                        Index::create()
                            .unique()
                            .col("connection_id")
                            .col("category")
                            .col("external_id_hash"),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("connected_service_observations_history_idx")
                    .table(OBSERVATIONS)
                    .col("connection_id")
                    .col("observed_at")
                    .col("id")
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(ATTEMPTS)
                    .col(ColumnDef::new("person_id").big_integer().not_null())
                    .col(ColumnDef::new("provider").text().not_null())
                    .col(ColumnDef::new("account_id").big_integer().not_null())
                    .col(ColumnDef::new("state").uuid().not_null())
                    .col(
                        ColumnDef::new("expires_at")
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .primary_key(Index::create().col("person_id").col("provider"))
                    .foreign_key(
                        ForeignKey::create()
                            .from(ATTEMPTS, "person_id")
                            .to("people", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(ATTEMPTS, "account_id")
                            .to("accounts", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        // SchemaManager and SeaQuery have no PostgreSQL GRANT, forced RLS or
        // policy DDL builders. Keep that DDL separate from the table definitions.
        manager
            .get_connection()
            .execute_unprepared(include_str!("../connected-service-access.sql"))
            .await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}

fn connection_key(table: &'static str) -> ForeignKeyCreateStatement {
    ForeignKey::create()
        .from(table, "connection_id")
        .to(CONNECTIONS, "id")
        .on_delete(ForeignKeyAction::Cascade)
        .to_owned()
}
