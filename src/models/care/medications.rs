pub(crate) mod allocations;
mod audit;
pub(crate) use audit::medication_snapshot;
pub(crate) use projection::{decimal_string, serialize_many};
pub mod crud;
pub(super) mod forecast;
mod inventory;
mod projection;
pub mod reading;
mod restock;
pub mod stock_removals;

use crate::models::{
    access::{self, TenantTransaction},
    entities::{api_change_event, dosage, household, medication, version},
    errors::OperationError,
    identity::credentials::CredentialProvenance,
};
use crate::views::medications::MedicationResponse;
use chrono::Utc;
use sea_orm::prelude::Decimal;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseTransaction, EntityTrait,
    PrimaryKeyTrait, QueryFilter, QuerySelect, Set,
};
use serde_json::{Value, json};
use std::str::FromStr;

type ApiError = OperationError;

fn valid_stock_decimal(value: Decimal) -> bool {
    value >= Decimal::ZERO && value.normalize().scale() <= 2 && value < Decimal::from(100_000_000)
}

#[derive(Clone, Debug)]
pub struct AdjustStock {
    pub medication_id: String,
    pub new_quantity: String,
    pub reason: Option<String>,
}

pub struct Restock {
    pub medication_id: String,
    pub quantity: String,
    pub restock_date: String,
    pub original_etag: String,
}

pub async fn restock(
    tenant: &TenantTransaction,
    input: Restock,
    provenance: Option<&CredentialProvenance>,
) -> Result<medication::Model, OperationError> {
    restock::execute(&StockContext { tenant, provenance }, input).await
}

pub async fn restock_option(
    tenant: &TenantTransaction,
    input: Restock,
    option_id: &str,
    provenance: Option<&CredentialProvenance>,
) -> Result<medication::Model, OperationError> {
    restock::execute_selected(&StockContext { tenant, provenance }, input, Some(option_id)).await
}

#[derive(Clone, Debug)]
pub enum Command {
    AdjustStock(AdjustStock),
}

#[derive(Clone, Debug)]
pub struct ScalarPrecondition {
    pub original_etag: String,
}

#[derive(Debug)]
pub struct StockSnapshot {
    pub medication: medication::Model,
    pub representation: MedicationResponse,
    pub etag: String,
}

struct StockContext<'a> {
    tenant: &'a TenantTransaction,
    provenance: Option<&'a CredentialProvenance>,
}

pub async fn execute(
    tenant: &TenantTransaction,
    command: Command,
) -> Result<medication::Model, OperationError> {
    execute_with_options(tenant, command, None, None).await
}

pub async fn execute_with_options(
    tenant: &TenantTransaction,
    command: Command,
    scalar: Option<&ScalarPrecondition>,
    provenance: Option<&CredentialProvenance>,
) -> Result<medication::Model, OperationError> {
    let Command::AdjustStock(input) = command;
    inventory::adjust(&StockContext { tenant, provenance }, input, scalar).await
}

pub async fn read_stock_snapshot(
    tenant: &TenantTransaction,
    id: &str,
) -> Result<StockSnapshot, OperationError> {
    access::recheck(tenant).await?;
    let medication = visible_medication(tenant, id)
        .await?
        .ok_or(OperationError::NotFound)?;
    snapshot(tenant.transaction(), medication, tenant.settings()).await
}

async fn snapshot(
    db: &DatabaseTransaction,
    medication: medication::Model,
    settings: Option<&serde_json::Value>,
) -> Result<StockSnapshot, OperationError> {
    let row = projection::serialize_many(db, vec![medication.clone()], settings)
        .await?
        .remove(0);
    stock_snapshot(medication, row)
}

pub(super) async fn page_snapshot(
    tenant: &TenantTransaction,
    medication: medication::Model,
    location_portable_id: String,
) -> Result<StockSnapshot, OperationError> {
    let locations =
        std::collections::HashMap::from([(medication.location_id, location_portable_id)]);
    let row = projection::serialize_with_locations(
        tenant.transaction(),
        vec![medication.clone()],
        tenant.settings(),
        &locations,
    )
    .await?
    .remove(0);
    stock_snapshot(medication, row)
}

fn stock_snapshot(
    medication: medication::Model,
    row: crate::views::medications::Medication,
) -> Result<StockSnapshot, OperationError> {
    let representation = MedicationResponse { data: row };
    let etag = crate::views::canonical_etag(&representation)?;
    Ok(StockSnapshot {
        medication,
        representation,
        etag,
    })
}

pub(super) fn visible_medication_query(
    tenant: &TenantTransaction,
    id: &str,
) -> sea_orm::Select<medication::Entity> {
    let query = access::medication_scope(tenant);
    match id.parse::<i64>() {
        Ok(id) => query.filter(medication::Column::Id.eq(id)),
        Err(_) => query.filter(medication::Column::PortableId.eq(id)),
    }
}

async fn visible_medication(
    tenant: &TenantTransaction,
    id: &str,
) -> Result<Option<medication::Model>, OperationError> {
    visible_medication_query(tenant, id)
        .one(tenant.transaction())
        .await
        .map_err(database_error)
}

async fn lock<E>(db: &DatabaseTransaction, id: i64) -> Result<(), OperationError>
where
    E: EntityTrait,
    E::PrimaryKey: PrimaryKeyTrait<ValueType = i64>,
{
    E::find_by_id(id)
        .lock_exclusive()
        .one(db)
        .await
        .map_err(database_error)?
        .ok_or(OperationError::NotFound)?;
    Ok(())
}

pub(crate) async fn lock_household(
    db: &DatabaseTransaction,
    id: i64,
) -> Result<(), OperationError> {
    lock::<household::Entity>(db, id).await
}

pub(crate) async fn lock_medication(
    db: &DatabaseTransaction,
    id: i64,
) -> Result<(), OperationError> {
    lock::<medication::Entity>(db, id).await
}

fn database_error(error: sea_orm::DbErr) -> OperationError {
    allocations::reservation_write_error(&error).unwrap_or_else(|| error.into())
}

fn validation(message: &str) -> OperationError {
    OperationError::Validation {
        details: json!({"error": message}),
    }
}

pub(super) fn stock_unit(clinical_unit: &str) -> &str {
    match clinical_unit {
        "tablet" | "capsule" | "gummy" | "sachet" | "spray" | "drop" | "pad" | "ml" => {
            clinical_unit
        }
        _ => "units",
    }
}

fn field_validation(field: &str, message: &str) -> OperationError {
    OperationError::Validation {
        details: json!({"error": message, "errors": {field: [message]}}),
    }
}

fn conflict() -> OperationError {
    OperationError::Conflict {
        code: "conflict".into(),
        details: json!({"error": "Record has changed since it was last read"}),
    }
}
