use super::projection::SourceRef;
use super::*;
use crate::models::{
    care::{doses, medications::allocations, stock_eligibility::StockMatch},
    entities::{dosage, location, person_medication},
    ids::{HouseholdId, MedicationId, PersonId},
};
use loco_rs::model::TenantQueryExt;
use sea_orm::{Condition, JoinType, QueryOrder};
use std::collections::{HashMap, HashSet};
pub(super) async fn source_stock(
    db: &DatabaseTransaction,
    context: &AuthContext,
    sources: &[SourceRef],
    medications: &HashMap<i64, &medication::Model>,
    recordable_people: &HashSet<i64>,
) -> Result<HashMap<i64, Vec<i64>>, ApiError> {
    Ok(
        select_stock(db, context, sources, medications, recordable_people)
            .await?
            .ids,
    )
}

#[derive(Default)]
pub(super) struct StockSelection {
    pub(super) ids: HashMap<i64, Vec<i64>>,
    pub(super) candidates: Vec<medication::Model>,
}

pub(super) async fn select_stock(
    db: &DatabaseTransaction,
    context: &AuthContext,
    sources: &[SourceRef],
    medications: &HashMap<i64, &medication::Model>,
    recordable_people: &HashSet<i64>,
) -> Result<StockSelection, ApiError> {
    let recordable_sources: Vec<&SourceRef> = sources
        .iter()
        .filter(|source| recordable_people.contains(&source.person_id))
        .collect();
    if recordable_sources.is_empty() {
        return Ok(StockSelection::default());
    }
    let household_id = context.scope().household_id;
    let plan_ids: HashSet<_> = recordable_sources
        .iter()
        .filter_map(|source| source.person_schedule_id.clone())
        .collect();
    let plans: HashMap<_, _> = if plan_ids.is_empty() {
        HashMap::new()
    } else {
        crate::models::entities::person_schedule::Entity::find()
            .filter(
                crate::models::entities::person_schedule::Column::Id
                    .is_in(plan_ids.iter().cloned()),
            )
            .all(db)
            .await?
            .into_iter()
            .map(|plan| (plan.id.clone(), plan))
            .collect()
    };
    let missing: Vec<_> = plan_ids
        .into_iter()
        .filter(|id| !plans.contains_key(id))
        .collect();
    let shared_plans: HashMap<_, _> = if missing.is_empty() {
        HashMap::new()
    } else {
        crate::models::entities::shared_schedule::Entity::find()
            .filter(crate::models::entities::shared_schedule::Column::Id.is_in(missing))
            .all(db)
            .await?
            .into_iter()
            .map(|plan| (plan.id.clone(), plan))
            .collect()
    };
    let all_stock = access::can_manage_household(context);
    let mut linked_stock: HashMap<i64, HashSet<MedicationId>> = HashMap::new();
    if !all_stock {
        let person_ids: Vec<i64> = recordable_sources
            .iter()
            .map(|source| source.person_id)
            .collect();
        let assignments: Vec<(i64, i64)> = person_medication::Entity::find()
            .select_only()
            .columns([
                person_medication::Column::PersonId,
                person_medication::Column::MedicationId,
            ])
            .in_tenant(household_id)
            .filter(person_medication::Column::PersonId.is_in(person_ids.clone()))
            .into_tuple()
            .all(db)
            .await
            .map_err(database_error)?;
        let schedules: Vec<(i64, i64)> = schedule::Entity::find()
            .select_only()
            .columns([schedule::Column::PersonId, schedule::Column::MedicationId])
            .in_tenant(household_id)
            .filter(schedule::Column::PersonId.is_in(person_ids))
            .into_tuple()
            .all(db)
            .await
            .map_err(database_error)?;
        for (person_id, medication_id) in assignments.into_iter().chain(schedules) {
            linked_stock
                .entry(person_id)
                .or_default()
                .insert(MedicationId::from_database(medication_id));
        }
    }
    let eligible_sources: Vec<_> = recordable_sources
        .iter()
        .filter_map(|&source| {
            let original = *medications.get(&source.medication_id)?;
            let stock_match = match &source.person_schedule_id {
                None => StockMatch::InventoryDefault,
                Some(id) => plans
                    .get(id)
                    .map(StockMatch::PrivatePrescription)
                    .or_else(|| shared_plans.get(id).map(StockMatch::SharedPrescription))?,
            };
            stock_match
                .matches(original, original)
                .then_some((source, original, stock_match))
        })
        .collect();
    if eligible_sources.is_empty() {
        return Ok(StockSelection::default());
    }
    let identities = eligible_sources.iter().fold(
        Condition::any(),
        |conditions, (_, original, stock_match)| conditions.add(stock_match.condition(original)),
    );
    let mut query = access::medication_scope(context).filter(identities);
    if !all_stock {
        let candidate_ids: HashSet<i64> = linked_stock
            .values()
            .flat_map(|ids| ids.iter().copied().map(MedicationId::get))
            .chain(recordable_sources.iter().map(|source| source.medication_id))
            .collect();
        query = query.filter(medication::Column::Id.is_in(candidate_ids));
    }
    let candidates = query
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
        .order_by_asc(location::Column::Name)
        .order_by_asc(medication::Column::Id)
        .all(db)
        .await
        .map_err(database_error)?;
    let candidate_ids: Vec<_> = candidates.iter().map(|candidate| candidate.id).collect();
    let candidates_by_id: HashMap<_, _> = candidates
        .iter()
        .map(|candidate| (candidate.id, candidate))
        .collect();
    let reservations = allocations::active_for_inventory(
        db,
        HouseholdId::from_database(household_id),
        &candidate_ids,
    )
    .await?;
    let mut by_medication = HashMap::<i64, Vec<_>>::new();
    for reservation in reservations {
        by_medication
            .entry(reservation.medication_id)
            .or_default()
            .push(reservation);
    }
    let mut tracked = HashMap::<i64, Vec<_>>::new();
    let mut source_options = HashMap::new();
    if !by_medication.is_empty() {
        let source_ids: HashSet<_> = recordable_sources
            .iter()
            .filter_map(|source| source.dosage_id)
            .collect();
        let options = dosage::Entity::find()
            .in_tenant(household_id)
            .filter(
                Condition::any()
                    .add(
                        Condition::all()
                            .add(dosage::Column::MedicationId.is_in(by_medication.keys().copied()))
                            .add(dosage::Column::CurrentSupply.is_not_null()),
                    )
                    .add(dosage::Column::Id.is_in(source_ids.iter().copied())),
            )
            .all(db)
            .await?;
        for option in options {
            if source_ids.contains(&option.id) {
                source_options.insert(option.id, option.clone());
            }
            if option.current_supply.is_some() {
                tracked
                    .entry(option.medication_id)
                    .or_default()
                    .push(option);
            }
        }
    }
    let ids = eligible_sources
        .into_iter()
        .map(|(source, original, stock_match)| {
            let linked_ids = linked_stock.get(&source.person_id);
            let ids = candidates
                .iter()
                .filter(|candidate| {
                    stock_match.selectable(original, candidate, all_stock, linked_ids, false)
                })
                .map(|candidate| candidate.id)
                .filter(|id| {
                    let Some(reservations) = by_medication.get(id) else {
                        return true;
                    };
                    let Some(candidate) = candidates_by_id.get(id) else {
                        return false;
                    };
                    let source_option = source.dosage_id.and_then(|id| source_options.get(&id));
                    let can_use = |dosage_id, supply: Decimal, unit: &str| {
                        let available = allocations::available_to_person(
                            supply,
                            PersonId::from_database(source.person_id),
                            reservations
                                .iter()
                                .filter(|reservation| reservation.dosage_id == dosage_id)
                                .map(|reservation| {
                                    (
                                        PersonId::from_database(reservation.person_id),
                                        reservation.remaining_quantity,
                                    )
                                }),
                        );
                        source
                            .dose_amount
                            .map_or(available > Decimal::ZERO, |amount| {
                                doses::sufficient_stock(Some(available), amount, unit)
                            })
                    };
                    if let Some(options) = tracked.get(id) {
                        if source.dosage_id.is_none() && source.dose_amount.is_none() {
                            return options.iter().any(|option| {
                                option.current_supply.is_some_and(|supply| {
                                    can_use(Some(option.id), supply, &option.unit)
                                })
                            });
                        }
                        return doses::selected_tracked_dosage(
                            options,
                            *id,
                            source_option,
                            source.dose_amount,
                            source.dose_unit.as_deref(),
                        )
                        .is_some_and(|option| {
                            option.current_supply.is_some_and(|supply| {
                                can_use(Some(option.id), supply, &option.unit)
                            })
                        });
                    }
                    candidate.current_supply.is_none_or(|supply| {
                        can_use(
                            None,
                            supply,
                            source.dose_unit.as_deref().unwrap_or_default(),
                        )
                    })
                })
                .collect();
            (source.id, ids)
        })
        .collect();
    Ok(StockSelection { ids, candidates })
}
