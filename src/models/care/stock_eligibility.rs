use super::{person_schedules, stock_identity::ExactProductIdentity};
use crate::models::{
    entities::{medication, person_schedule, shared_schedule},
    ids::MedicationId,
};
use sea_orm::{ColumnTrait, Condition, prelude::Decimal};
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub(super) enum StockMatch<'a> {
    InventoryDefault,
    PrivatePrescription(&'a person_schedule::Model),
    SharedPrescription(&'a shared_schedule::Model),
}

impl StockMatch<'_> {
    pub(super) fn condition(self, original: &medication::Model) -> Condition {
        match self {
            Self::InventoryDefault => stock_candidate_condition(original),
            Self::PrivatePrescription(plan) => {
                let replacements = prescription_condition(
                    ExactProductIdentity::from_private_plan(plan),
                    plan.stock_default_known,
                    plan.stock_dose_default,
                );
                let original = Condition::all()
                    .add(medication::Column::HouseholdId.eq(plan.origin_household_id))
                    .add(medication::Column::Id.eq(plan.origin_stock_id))
                    .add(medication::Column::PortableId.eq(&plan.origin_stock_portable_id));
                Condition::any().add(original).add_option(replacements)
            }
            Self::SharedPrescription(plan) => prescription_condition(
                ExactProductIdentity::from_shared_plan(plan),
                plan.stock_default_known,
                plan.stock_dose_default,
            )
            .unwrap_or_else(|| inventory_row_condition(original)),
        }
    }

    pub(super) fn matches(
        self,
        original: &medication::Model,
        candidate: &medication::Model,
    ) -> bool {
        match self {
            Self::InventoryDefault => same_stock_signature(candidate, original),
            Self::PrivatePrescription(plan) => person_schedules::stock_matches(plan, candidate),
            Self::SharedPrescription(plan) => {
                person_schedules::projection::stock_matches(plan, candidate)
            }
        }
    }

    pub(super) fn selectable(
        self,
        original: &medication::Model,
        candidate: &medication::Model,
        all_stock: bool,
        linked_stock: Option<&HashSet<MedicationId>>,
        historical_entry: bool,
    ) -> bool {
        candidate.household_id == original.household_id
            && (all_stock
                || candidate.id == original.id
                || linked_stock
                    .is_some_and(|ids| ids.contains(&MedicationId::from_database(candidate.id))))
            && self.matches(original, candidate)
            && (historical_entry
                || candidate
                    .current_supply
                    .is_none_or(|supply| supply > Decimal::ZERO))
    }
}

fn prescription_condition(
    identity: Option<ExactProductIdentity<'_>>,
    default_known: bool,
    default: Option<Decimal>,
) -> Option<Condition> {
    if !default_known {
        return None;
    }
    let identity = identity?.condition();
    let Some(default) = default else {
        return Some(identity.add(medication::Column::DoseAmount.is_null()));
    };
    let precise_default = (default >= Decimal::new(1, 2) && default < Decimal::from(100_000_000))
        .then(|| default.to_string().parse::<f64>().ok())
        .flatten();
    Some(
        identity
            .add_option(precise_default.map(|amount| medication::Column::DoseAmount.eq(amount))),
    )
}

pub(super) fn same_stock_signature(left: &medication::Model, right: &medication::Model) -> bool {
    if left.household_id == right.household_id
        && left.id == right.id
        && left.portable_id == right.portable_id
    {
        return true;
    }
    match (
        ExactProductIdentity::from_stock(left),
        ExactProductIdentity::from_stock(right),
    ) {
        (Some(left_identity), Some(right_identity)) => {
            left_identity == right_identity
                && left.dose_amount == right.dose_amount
                && left.dose_amount.is_none_or(f64::is_finite)
        }
        _ => false,
    }
}

fn inventory_row_condition(stock: &medication::Model) -> Condition {
    Condition::all()
        .add(medication::Column::HouseholdId.eq(stock.household_id))
        .add(medication::Column::Id.eq(stock.id))
        .add(medication::Column::PortableId.eq(&stock.portable_id))
}

fn stock_candidate_condition(original: &medication::Model) -> Condition {
    let mut candidates = Condition::any().add(inventory_row_condition(original));
    if let Some(identity) = ExactProductIdentity::from_stock(original)
        && original.dose_amount.is_none_or(f64::is_finite)
    {
        let dose_default = match original.dose_amount {
            Some(amount) => medication::Column::DoseAmount.eq(amount),
            None => medication::Column::DoseAmount.is_null(),
        };
        candidates = candidates.add(identity.condition().add(dose_default));
    }
    candidates
}
