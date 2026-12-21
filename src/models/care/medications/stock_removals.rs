use super::*;
use crate::views::{
    PaginationMeta,
    medications::{StockRemoval, StockRemovalCollection},
};
use loco_rs::model::TenantQueryExt;

#[derive(Clone, Debug)]
pub struct RemoveStock {
    pub medication_id: String,
    pub quantity: String,
    pub reason: String,
    pub note: Option<String>,
    pub dosage_id: Option<String>,
    pub submission_id: String,
}

#[derive(PartialEq, Eq)]
struct RemovalFacts {
    quantity: String,
    reason: String,
    note: String,
    submission_id: String,
    dosage_id: String,
}

impl RemovalFacts {
    fn audit_payload(&self) -> Value {
        json!({"quantity":self.quantity,"reason":self.reason,"note":self.note,"submission_id":self.submission_id,"dosage_id":self.dosage_id})
    }
}

mod history;
mod mutation;
use sea_orm::{PaginatorTrait, QueryOrder, QuerySelect};

pub async fn create(
    tenant: &TenantTransaction,
    input: RemoveStock,
    provenance: Option<&CredentialProvenance>,
) -> Result<StockRemoval, OperationError> {
    let context = StockContext { tenant, provenance };
    lock_household(tenant.transaction(), tenant.scope().household_id).await?;
    let found = authorize(tenant, &input.medication_id).await?;
    let (quantity, facts) = validate(&input)?;
    lock_medication(tenant.transaction(), found.id).await?;
    let found = authorize(tenant, &input.medication_id).await?;
    if let Some(id) = input.dosage_id.as_deref() {
        let owned = dosage::Entity::find_by_id(id.parse::<i64>().map_err(|_| invalid())?)
            .in_tenant(tenant.scope().household_id)
            .filter(dosage::Column::MedicationId.eq(found.id))
            .one(tenant.transaction())
            .await
            .map_err(database_error)?
            .is_some();
        if !owned {
            return Err(invalid());
        }
    }
    if let Some(prior) = history::replay(tenant, found.id, &facts).await? {
        return Ok(prior);
    }
    mutation::apply(&context, found, quantity, facts, input.dosage_id).await
}

pub async fn history(
    tenant: &TenantTransaction,
    medication_id: &str,
    page: i64,
    per_page: i64,
) -> Result<StockRemovalCollection, OperationError> {
    let found = authorize(tenant, medication_id).await?;
    if page < 1 || !(1..=100).contains(&per_page) {
        return Err(validation("Invalid pagination parameters"));
    }
    let query = history_query(tenant, found.id);
    let total = query
        .clone()
        .count(tenant.transaction())
        .await
        .map_err(database_error)?;
    let rows = query
        .order_by_desc(version::Column::Id)
        .limit(per_page as u64)
        .offset(page.saturating_sub(1).saturating_mul(per_page) as u64)
        .all(tenant.transaction())
        .await
        .map_err(database_error)?;
    Ok(StockRemovalCollection {
        data: rows.iter().map(history::row).collect::<Result<_, _>>()?,
        meta: PaginationMeta {
            page,
            per_page,
            total_count: total,
        },
    })
}

pub async fn authorize(
    tenant: &TenantTransaction,
    id: &str,
) -> Result<medication::Model, OperationError> {
    access::recheck(tenant).await?;
    let found = visible_medication(tenant, id)
        .await?
        .ok_or(OperationError::NotFound)?;
    if !access::can_manage_household(tenant) {
        return Err(OperationError::Forbidden);
    }
    Ok(found)
}

fn invalid() -> OperationError {
    validation("Stock removal could not be recorded")
}

fn history_query(tenant: &TenantTransaction, id: i64) -> sea_orm::Select<version::Entity> {
    version::Entity::find()
        .filter(version::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(version::Column::ItemType.eq("MedicationStockRemoval"))
        .filter(version::Column::ItemId.eq(id))
        .filter(version::Column::Event.eq("stock_removal"))
}

fn valid_submission(id: &str) -> bool {
    uuid::Uuid::parse_str(id).is_ok_and(|parsed| parsed.to_string() == id)
}

fn stock_amount(raw: &str) -> Result<Decimal, OperationError> {
    let mut parts = raw.split('.');
    let whole = parts.next().unwrap_or("");
    let fraction = parts.next();
    if whole.is_empty()
        || !whole.bytes().all(|v| v.is_ascii_digit())
        || fraction
            .is_some_and(|v| v.is_empty() || v.len() > 2 || !v.bytes().all(|v| v.is_ascii_digit()))
        || parts.next().is_some()
    {
        return Err(invalid());
    }
    let amount = Decimal::from_str(raw).map_err(|_| invalid())?;
    if !valid_stock_decimal(amount) {
        return Err(invalid());
    }
    Ok(amount)
}

fn validate(input: &RemoveStock) -> Result<(Decimal, RemovalFacts), OperationError> {
    let quantity = stock_amount(&input.quantity)?;
    if quantity <= Decimal::ZERO {
        return Err(invalid());
    }
    if ![
        "dropped",
        "damaged",
        "expired",
        "discarded",
        "lost",
        "transferred_out",
        "other",
    ]
    .contains(&input.reason.as_str())
    {
        return Err(invalid());
    }
    let note = input.note.as_deref().unwrap_or("").trim();
    if note.chars().count() > 1000 || !valid_submission(&input.submission_id) {
        return Err(invalid());
    }
    if input.dosage_id.as_deref().is_some_and(|id| {
        !id.as_bytes()
            .first()
            .is_some_and(|v| (b'1'..=b'9').contains(v))
            || !id.bytes().all(|v| v.is_ascii_digit())
            || id.parse::<i64>().is_err()
    }) {
        return Err(invalid());
    }
    Ok((
        quantity,
        RemovalFacts {
            quantity: format_quantity(quantity),
            reason: input.reason.clone(),
            note: note.to_owned(),
            submission_id: input.submission_id.clone(),
            dosage_id: input.dosage_id.clone().unwrap_or_default(),
        },
    ))
}

fn format_quantity(value: Decimal) -> String {
    value.normalize().to_string()
}
