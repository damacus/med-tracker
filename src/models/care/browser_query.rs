use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    authorization,
    care::{
        doses,
        medications::{self, StockSnapshot},
    },
    entities::{
        dosage, location, medication, medication_take, person, person_medication, schedule, version,
    },
    errors::OperationError,
};
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, JoinType, QueryFilter, QueryOrder, QuerySelect, QueryTrait,
};
use serde::Serialize;
use std::collections::HashMap;

mod detail_page;
pub(crate) use detail_page::{DetailRead, detail_page};

mod inventory_page;
pub(crate) use inventory_page::{InventoryMove, InventoryRead, inventory_page};
mod management_page;
pub(crate) use management_page::{
    WizardData, location_form_page, location_page, medication_form_page, wizard_context,
    wizard_page,
};

#[derive(Serialize)]
pub struct Assignment {
    pub id: i64,
    pub person_id: i64,
    pub source_type: &'static str,
    pub person_name: String,
    pub amount: String,
    pub unit: String,
    pub can_record: bool,
    pub available: bool,
}

pub struct Detail {
    pub stock: StockSnapshot,
    pub assignments: Vec<Assignment>,
    pub dose_options: Vec<dosage::Model>,
    pub dose_history: Vec<DoseHistory>,
    pub can_adjust: bool,
    pub location_name: String,
}

pub struct DoseHistory {
    pub person_name: String,
    pub amount: Option<String>,
    pub unit: Option<String>,
    pub location_name: Option<String>,
    pub taken_at: Option<chrono::NaiveDateTime>,
    pub historical_entry: bool,
}

#[derive(Serialize, sea_orm::FromQueryResult)]
pub struct LocationChoice {
    pub id: i64,
    pub name: String,
}

pub struct FormContext {
    pub locations: Vec<LocationChoice>,
    pub snapshot: Option<StockSnapshot>,
    pub options_mode: bool,
}

pub async fn form_context(
    tenant: &TenantTransaction,
    id: Option<&str>,
) -> Result<FormContext, OperationError> {
    access::recheck(tenant).await?;
    form_data(tenant, id).await
}

async fn form_data(
    tenant: &TenantTransaction,
    id: Option<&str>,
) -> Result<FormContext, OperationError> {
    let household_id = tenant.scope().household_id;
    let locations = location::Entity::find()
        .in_tenant(household_id)
        .order_by_asc(location::Column::Name)
        .order_by_asc(location::Column::Id)
        .all(tenant.transaction())
        .await?
        .into_iter()
        .map(|record| LocationChoice {
            id: record.id,
            name: record.name,
        })
        .collect();
    let snapshot = match id {
        Some(id) => Some(medications::read_stock_snapshot(tenant, id).await?),
        None => None,
    };
    let options_mode = match &snapshot {
        Some(snapshot) => dosage::Entity::find()
            .in_tenant(household_id)
            .filter(dosage::Column::MedicationId.eq(snapshot.medication.id))
            .one(tenant.transaction())
            .await?
            .is_some(),
        None => false,
    };
    Ok(FormContext {
        locations,
        snapshot,
        options_mode,
    })
}

#[derive(Serialize)]
pub struct MedicationCard {
    pub id: i64,
    pub location_id: i64,
    pub name: String,
    pub quantity: Option<String>,
    pub unit: String,
}

#[derive(Serialize)]
pub struct InventoryCard {
    pub id: i64,
    #[serde(skip)]
    location_id: i64,
    pub name: String,
    pub description: Option<String>,
    pub location_name: String,
    pub category: Option<String>,
    pub quantity: Option<String>,
    pub unit: String,
    pub low_stock: bool,
    pub out_of_stock: bool,
}

pub struct Inventory {
    pub medications: Vec<InventoryCard>,
    pub locations: Vec<LocationChoice>,
    pub categories: Vec<String>,
}

#[derive(sea_orm::FromQueryResult)]
struct InventoryRecord {
    id: i64,
    location_id: i64,
    name: Option<String>,
    friendly_name: Option<String>,
    description: Option<String>,
    category: Option<String>,
    current_supply: Option<sea_orm::prelude::Decimal>,
    reorder_threshold: sea_orm::prelude::Decimal,
    dose_unit: Option<String>,
}

fn inventory_name(friendly_name: Option<String>, name: Option<String>) -> String {
    friendly_name
        .filter(|value| !value.is_empty())
        .or(name)
        .unwrap_or_else(|| "Medication".to_owned())
}

pub async fn inventory(
    tenant: &TenantTransaction,
    location_id: Option<i64>,
    category: Option<&str>,
) -> Result<Inventory, OperationError> {
    access::recheck(tenant).await?;
    inventory_rows(tenant, location_id, category).await
}

async fn inventory_rows(
    tenant: &TenantTransaction,
    location_id: Option<i64>,
    category: Option<&str>,
) -> Result<Inventory, OperationError> {
    let locations = location::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .select_only()
        .columns([location::Column::Id, location::Column::Name])
        .order_by_asc(location::Column::Name)
        .into_model::<LocationChoice>()
        .all(tenant.transaction())
        .await?;
    let location_names: HashMap<_, _> = locations
        .iter()
        .map(|row| (row.id, row.name.as_str()))
        .collect();
    let category = category.filter(|value| !value.is_empty());
    let mut query = access::medication_scope(tenant);
    let filtered_categories = if location_id.is_some() || category.is_some() {
        Some(
            query
                .clone()
                .select_only()
                .column(medication::Column::Category)
                .filter(medication::Column::Category.ne(""))
                .distinct()
                .into_tuple::<String>()
                .all(tenant.transaction())
                .await?,
        )
    } else {
        None
    };
    if let Some(id) = location_id {
        query = query.filter(medication::Column::LocationId.eq(id));
    }
    if let Some(category) = category {
        query = query.filter(medication::Column::Category.eq(category));
    }
    let records = query
        .select_only()
        .columns([
            medication::Column::Id,
            medication::Column::LocationId,
            medication::Column::Name,
            medication::Column::FriendlyName,
            medication::Column::Description,
            medication::Column::Category,
            medication::Column::CurrentSupply,
            medication::Column::ReorderThreshold,
            medication::Column::DoseUnit,
        ])
        .order_by_asc(medication::Column::Name)
        .order_by_asc(medication::Column::Id)
        .into_model::<InventoryRecord>()
        .all(tenant.transaction())
        .await?;
    let mut categories = filtered_categories.unwrap_or_else(|| {
        records
            .iter()
            .filter_map(|row| row.category.as_ref().filter(|value| !value.is_empty()))
            .cloned()
            .collect()
    });
    categories.sort();
    categories.dedup();
    let medications = records
        .into_iter()
        .map(|row| {
            let out_of_stock = row
                .current_supply
                .is_some_and(|quantity| quantity <= 0.into());
            let low_stock = row
                .current_supply
                .is_some_and(|quantity| quantity <= row.reorder_threshold);
            InventoryCard {
                id: row.id,
                location_id: row.location_id,
                name: inventory_name(row.friendly_name, row.name),
                description: row.description,
                location_name: location_names
                    .get(&row.location_id)
                    .copied()
                    .unwrap_or("Location")
                    .to_owned(),
                category: row.category,
                quantity: row
                    .current_supply
                    .map(|value| value.normalize().to_string()),
                unit: row.dose_unit.unwrap_or_default(),
                low_stock,
                out_of_stock,
            }
        })
        .collect();
    Ok(Inventory {
        medications,
        locations,
        categories,
    })
}

pub async fn index(tenant: &TenantTransaction) -> Result<Vec<MedicationCard>, OperationError> {
    medication_cards(tenant, None).await
}

pub struct DoseStockCards {
    pub original_name: Option<String>,
    pub choices: Vec<DoseStockChoice>,
}

pub struct DoseStockChoice {
    pub medication: MedicationCard,
    pub location_name: String,
}

pub async fn dose_stock_cards(
    tenant: &TenantTransaction,
    original: i64,
    original_product_matches: bool,
    eligible: &[i64],
) -> Result<DoseStockCards, OperationError> {
    use super::stock_identity::{ExactProductIdentity, NHS_DMD_SYSTEM};
    use crate::models::entities::nhs_dmd_barcode as product;

    access::recheck(tenant).await?;
    let records = access::medication_scope(tenant)
        .filter(medication::Column::Id.is_in(eligible.iter().copied().chain([original])))
        .join(
            JoinType::LeftJoin,
            medication::Entity::belongs_to(location::Entity)
                .from((
                    medication::Column::LocationId,
                    medication::Column::HouseholdId,
                ))
                .to((location::Column::Id, location::Column::HouseholdId))
                .into(),
        )
        .order_by_asc(medication::Column::Name)
        .order_by_asc(medication::Column::Id)
        .select_also(location::Entity)
        .all(tenant.transaction())
        .await?;
    let ineligible_original = (!eligible.contains(&original)).then_some(original);
    let mut identities = HashMap::new();
    for (record, _) in &records {
        if Some(record.id) != ineligible_original
            && ExactProductIdentity::from_stock(record).is_some()
            && let (Some(code), Some(class)) = (&record.dmd_code, &record.dmd_concept_class)
        {
            identities.insert(record.id, (code.clone(), class.clone()));
        }
    }
    let mut descriptions = HashMap::new();
    if !identities.is_empty() {
        let mut matches = Condition::any();
        for (code, class) in identities.values() {
            matches = matches.add(
                Condition::all()
                    .add(product::Column::Code.eq(code))
                    .add(product::Column::ConceptClass.eq(class)),
            );
        }
        let products = product::Entity::find()
            .filter(product::Column::System.eq(NHS_DMD_SYSTEM))
            .filter(matches)
            .select_only()
            .columns([
                product::Column::Code,
                product::Column::ConceptClass,
                product::Column::Display,
            ])
            .distinct()
            .into_tuple::<(String, String, String)>()
            .all(tenant.transaction())
            .await?;
        for (code, class, display) in products {
            descriptions
                .entry((code, class))
                .and_modify(|value| *value = None)
                .or_insert(Some(display));
        }
    }
    let mut original_name = None;
    let choices = records
        .into_iter()
        .filter_map(|(record, location)| {
            let stored = record.name.clone();
            let mut card = medication_card(record);
            if card.id == original && original_product_matches {
                original_name = Some(card.name.clone());
            }
            if Some(card.id) == ineligible_original {
                return None;
            }
            let product = identities
                .get(&card.id)
                .and_then(|identity| descriptions.get(identity))
                .and_then(Option::as_deref)
                .filter(|name| !name.trim().is_empty())
                .or(stored.as_deref());
            if let Some(name) = product.filter(|name| !name.trim().is_empty() && *name != card.name)
            {
                card.name.push_str(" · ");
                card.name.push_str(name);
            }
            Some(DoseStockChoice {
                medication: card,
                location_name: location.map(|location| location.name).unwrap_or_default(),
            })
        })
        .collect();
    Ok(DoseStockCards {
        original_name,
        choices,
    })
}

pub async fn index_at_location(
    tenant: &TenantTransaction,
    location_id: i64,
) -> Result<Vec<MedicationCard>, OperationError> {
    medication_cards(tenant, Some(location_id)).await
}

async fn medication_cards(
    tenant: &TenantTransaction,
    location_id: Option<i64>,
) -> Result<Vec<MedicationCard>, OperationError> {
    access::recheck(tenant).await?;
    let mut query = access::medication_scope(tenant);
    if let Some(location_id) = location_id {
        query = query.filter(medication::Column::LocationId.eq(location_id));
    }
    let records = query
        .order_by_asc(medication::Column::Name)
        .order_by_asc(medication::Column::Id)
        .all(tenant.transaction())
        .await?;
    Ok(records.into_iter().map(medication_card).collect())
}

pub async fn person_medications(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<Vec<MedicationCard>, OperationError> {
    access::require_person_access(tenant, person_id, PersonAccess::View).await?;
    let assignments = person_medication::Entity::find()
        .select_only()
        .column(person_medication::Column::MedicationId)
        .in_tenant(tenant.scope().household_id)
        .filter(person_medication::Column::PersonId.eq(person_id))
        .filter(person_medication::Column::Active.eq(true))
        .filter(person_medication::Column::RetiredAt.is_null())
        .into_query();
    let records = access::medication_scope(tenant)
        .filter(medication::Column::Id.in_subquery(assignments))
        .order_by_asc(medication::Column::Name)
        .order_by_asc(medication::Column::Id)
        .all(tenant.transaction())
        .await?;
    Ok(records.into_iter().map(medication_card).collect())
}

fn medication_card(record: medication::Model) -> MedicationCard {
    MedicationCard {
        id: record.id,
        location_id: record.location_id,
        name: record
            .friendly_name
            .filter(|name| !name.is_empty())
            .or(record.name)
            .unwrap_or_else(|| "Medication".into()),
        quantity: record
            .current_supply
            .map(|value| value.normalize().to_string()),
        unit: record.dose_unit.unwrap_or_default(),
    }
}

pub async fn detail(
    tenant: &TenantTransaction,
    id: &str,
    zone: chrono_tz::Tz,
) -> Result<Detail, OperationError> {
    let stock = medications::read_stock_snapshot(tenant, id).await?;
    let household_id = tenant.scope().household_id;
    let location_name = location::Entity::find_by_id(stock.medication.location_id)
        .in_tenant(household_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?
        .name;
    let dose_options = dosage::Entity::find()
        .in_tenant(household_id)
        .filter(dosage::Column::MedicationId.eq(stock.medication.id))
        .order_by_asc(dosage::Column::Id)
        .all(tenant.transaction())
        .await?;
    let visible_people = access::participating_people(tenant.membership());
    let linked_schedules = schedule::Entity::find()
        .select_only()
        .column(schedule::Column::Id)
        .in_tenant(household_id)
        .filter(schedule::Column::MedicationId.eq(stock.medication.id))
        .filter(schedule::Column::PersonId.in_subquery(visible_people.clone()))
        .into_query();
    let linked_assignments = person_medication::Entity::find()
        .select_only()
        .column(person_medication::Column::Id)
        .in_tenant(household_id)
        .filter(person_medication::Column::MedicationId.eq(stock.medication.id))
        .filter(person_medication::Column::PersonId.in_subquery(visible_people))
        .into_query();
    let takes = medication_take::Entity::find()
        .in_tenant(household_id)
        .filter(
            Condition::any()
                .add(medication_take::Column::ScheduleId.in_subquery(linked_schedules))
                .add(medication_take::Column::PersonMedicationId.in_subquery(linked_assignments)),
        )
        .order_by_desc(medication_take::Column::TakenAt)
        .order_by_desc(medication_take::Column::Id)
        .limit(5)
        .all(tenant.transaction())
        .await?;
    let history_schedules: HashMap<i64, i64> = schedule::Entity::find()
        .in_tenant(household_id)
        .filter(schedule::Column::Id.is_in(takes.iter().filter_map(|take| take.schedule_id)))
        .all(tenant.transaction())
        .await?
        .into_iter()
        .map(|source| (source.id, source.person_id))
        .collect();
    let history_assignments: HashMap<i64, i64> = person_medication::Entity::find()
        .in_tenant(household_id)
        .filter(
            person_medication::Column::Id
                .is_in(takes.iter().filter_map(|take| take.person_medication_id)),
        )
        .all(tenant.transaction())
        .await?
        .into_iter()
        .map(|source| (source.id, source.person_id))
        .collect();
    let history_people: HashMap<i64, String> =
        crate::models::access::person_queries::household_participants(household_id)
            .filter(
                person::Column::Id.is_in(
                    history_schedules
                        .values()
                        .chain(history_assignments.values())
                        .copied(),
                ),
            )
            .all(tenant.transaction())
            .await?
            .into_iter()
            .map(|person| (person.id, person.name))
            .collect();
    let history_location_ids: Vec<i64> = takes
        .iter()
        .filter_map(|take| take.taken_from_location_id)
        .collect();
    let history_locations: HashMap<i64, String> = if history_location_ids.is_empty() {
        HashMap::new()
    } else {
        location::Entity::find()
            .in_tenant(household_id)
            .filter(location::Column::Id.is_in(history_location_ids))
            .all(tenant.transaction())
            .await?
            .into_iter()
            .map(|row| (row.id, row.name))
            .collect()
    };
    let dose_history = takes
        .into_iter()
        .filter_map(|take| {
            let person_id = take
                .schedule_id
                .and_then(|id| history_schedules.get(&id))
                .or_else(|| {
                    take.person_medication_id
                        .and_then(|id| history_assignments.get(&id))
                })?;
            Some(DoseHistory {
                person_name: history_people.get(person_id)?.clone(),
                amount: take.dose_amount.map(|value| value.normalize().to_string()),
                unit: take.dose_unit,
                location_name: take
                    .taken_from_location_id
                    .and_then(|id| history_locations.get(&id).cloned()),
                taken_at: take.taken_at,
                historical_entry: take.historical_entry,
            })
        })
        .collect();
    let assignments = detail_assignments(tenant, &stock.medication, zone).await?;
    Ok(Detail {
        stock,
        assignments,
        dose_options,
        dose_history,
        can_adjust: can_adjust(tenant),
        location_name,
    })
}

pub(crate) async fn detail_dose_assignments(
    tenant: &TenantTransaction,
    id: &str,
    zone: chrono_tz::Tz,
) -> Result<Vec<Assignment>, OperationError> {
    access::recheck(tenant).await?;
    let locations = location::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .select_only()
        .column(location::Column::Id)
        .into_query();
    let stock = medications::visible_medication_query(tenant, id)
        .filter(medication::Column::LocationId.in_subquery(locations))
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    detail_assignments(tenant, &stock, zone).await
}

async fn detail_assignments(
    tenant: &TenantTransaction,
    stock: &medication::Model,
    zone: chrono_tz::Tz,
) -> Result<Vec<Assignment>, OperationError> {
    let (schedules, disclosure) =
        super::browser_treatments::stock_schedules(tenant, stock, zone).await?;
    let (assignments, _) = dose_sources(tenant, stock.id, zone, None, schedules).await?;
    disclosure.verify(tenant).await?;
    Ok(assignments)
}

pub(crate) async fn dose_assignments(
    tenant: &TenantTransaction,
    medication_id: i64,
    zone: chrono_tz::Tz,
    selected: Option<super::dose_occurrences::SourceKey>,
) -> Result<(Vec<Assignment>, sea_orm::sea_query::Expr), OperationError> {
    use super::dose_occurrences::SourceKey;
    let schedules = if matches!(selected, Some(SourceKey::Assignment(_))) {
        Vec::new()
    } else {
        let mut query = access::schedule_scope(tenant);
        if let Some(SourceKey::Schedule(id)) = selected {
            query = query.filter(schedule::Column::Id.eq(id));
        }
        query
            .filter(schedule::Column::MedicationId.eq(medication_id))
            .filter(schedule::Column::Active.eq(true))
            .filter(crate::models::care::person_schedules::current_date_condition(zone))
            .order_by_asc(schedule::Column::Id)
            .all(tenant.transaction())
            .await?
    };
    dose_sources(tenant, medication_id, zone, selected, schedules).await
}

async fn dose_sources(
    tenant: &TenantTransaction,
    medication_id: i64,
    zone: chrono_tz::Tz,
    selected: Option<super::dose_occurrences::SourceKey>,
    schedules: Vec<schedule::Model>,
) -> Result<(Vec<Assignment>, sea_orm::sea_query::Expr), OperationError> {
    use super::dose_occurrences::SourceKey;
    let household_id = tenant.scope().household_id;
    let records = if matches!(selected, Some(SourceKey::Schedule(_))) {
        Vec::new()
    } else {
        let mut query = person_medication::Entity::find();
        if let Some(SourceKey::Assignment(id)) = selected {
            query = query.filter(person_medication::Column::Id.eq(id));
        }
        query
            .in_tenant(household_id)
            .filter(person_medication::Column::MedicationId.eq(medication_id))
            .filter(person_medication::Column::Active.eq(true))
            .filter(person_medication::Column::RetiredAt.is_null())
            .order_by_asc(person_medication::Column::Position)
            .order_by_asc(person_medication::Column::Id)
            .all(tenant.transaction())
            .await?
    };
    let people = crate::models::access::person_queries::household_participants(household_id)
        .filter(
            person::Column::Id.is_in(
                records
                    .iter()
                    .map(|record| record.person_id)
                    .chain(schedules.iter().map(|record| record.person_id)),
            ),
        )
        .all(tenant.transaction())
        .await?;
    let disclosure = if selected.is_some() {
        super::dashboard::disclosure(tenant, &people, &schedules, &records)?
    } else {
        sea_orm::sea_query::Expr::val(true)
    };
    let people = people
        .into_iter()
        .map(|person| (person.id, person))
        .collect();
    access::recheck(tenant).await?;
    Ok((
        assemble_sources(tenant, zone, records, schedules, &people),
        disclosure,
    ))
}

fn assemble_sources(
    tenant: &TenantTransaction,
    zone: chrono_tz::Tz,
    records: Vec<person_medication::Model>,
    schedules: Vec<schedule::Model>,
    people: &HashMap<i64, person::Model>,
) -> Vec<Assignment> {
    let permissions: HashMap<i64, (bool, bool)> = people
        .iter()
        .map(|(person_id, subject)| {
            let view = authorization::participating_person_access(
                tenant.membership(),
                subject,
                PersonAccess::View,
            );
            let record = view
                && authorization::participating_person_access(
                    tenant.membership(),
                    subject,
                    PersonAccess::Record,
                );
            (*person_id, (view, record))
        })
        .collect();
    let mut assignments = Vec::new();
    for record in records {
        let permission = permissions
            .get(&record.person_id)
            .copied()
            .unwrap_or_default();
        if !permission.0 {
            continue;
        }
        let Some(subject) = people.get(&record.person_id) else {
            continue;
        };
        let (Some(amount), Some(unit)) = (record.dose_amount, record.dose_unit) else {
            continue;
        };
        assignments.push(Assignment {
            id: record.id,
            person_id: record.person_id,
            source_type: "person_medication",
            person_name: subject.name.clone(),
            amount: amount.normalize().to_string(),
            unit,
            can_record: permission.1,
            available: true,
        });
    }
    for record in schedules {
        let permission = permissions
            .get(&record.person_id)
            .copied()
            .unwrap_or_default();
        if !permission.0 {
            continue;
        }
        let source_date = chrono::Utc::now()
            .with_timezone(&crate::models::care::person_schedules::execution_zone(
                &record, zone,
            ))
            .date_naive();
        let preview = doses::browser_schedule_preview(record.clone(), source_date);
        let (Some(subject), Some(amount), Some(unit)) =
            (people.get(&record.person_id), preview.amount, preview.unit)
        else {
            continue;
        };
        assignments.push(Assignment {
            id: record.id,
            person_id: record.person_id,
            source_type: "schedule",
            person_name: subject.name.clone(),
            amount,
            unit,
            can_record: permission.1,
            available: preview.available,
        });
    }
    assignments
}

pub struct MovedLocations {
    pub from_id: i64,
    pub from_name: String,
    pub to_id: i64,
    pub to_name: String,
}

pub async fn moved_locations(
    tenant: &TenantTransaction,
    medication_id: i64,
    moved_from: i64,
    moved_to: Option<i64>,
) -> Result<Option<MovedLocations>, OperationError> {
    access::recheck(tenant).await?;
    let Some(ids) = moved_location_ids(tenant, medication_id, moved_from, moved_to).await? else {
        return Ok(None);
    };
    let rows = location::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(location::Column::Id.is_in([ids.0, ids.1]))
        .select_only()
        .columns([location::Column::Id, location::Column::Name])
        .into_model::<LocationChoice>()
        .all(tenant.transaction())
        .await?;
    Ok(moved_names(&rows, ids))
}

async fn moved_location_ids(
    tenant: &TenantTransaction,
    medication_id: i64,
    moved_from: i64,
    moved_to: Option<i64>,
) -> Result<Option<(i64, i64)>, OperationError> {
    let revisions = version::Entity::find()
        .filter(version::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(version::Column::ItemType.eq("Medication"))
        .filter(version::Column::ItemId.eq(medication_id))
        .filter(version::Column::Event.eq("api_update"))
        .order_by_desc(version::Column::Id)
        .select_only()
        .column(version::Column::ObjectChanges)
        .into_tuple::<Option<String>>()
        .all(tenant.transaction())
        .await?;
    Ok(revisions.into_iter().flatten().find_map(|revision| {
        let changes: serde_json::Value = serde_json::from_str(&revision).ok()?;
        let pair = changes.get("location_id")?.as_array()?;
        let from_id = pair.first()?.as_i64()?;
        let to_id = pair.get(1)?.as_i64()?;
        (from_id == moved_from
            && from_id != to_id
            && moved_to.is_none_or(|expected| expected == to_id))
        .then_some((from_id, to_id))
    }))
}

fn moved_names(rows: &[LocationChoice], (from_id, to_id): (i64, i64)) -> Option<MovedLocations> {
    let name_for = |target: i64| {
        rows.iter()
            .find(|row| row.id == target)
            .map(|row| row.name.clone())
    };
    Some(MovedLocations {
        from_id,
        from_name: name_for(from_id)?,
        to_id,
        to_name: name_for(to_id)?,
    })
}

pub fn can_adjust(tenant: &TenantTransaction) -> bool {
    access::can_manage_household(tenant)
}
