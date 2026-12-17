use crate::models::care::taper::{covering_step, parse_date};
use crate::models::care::{dose_occurrences::configured_count, treatment_command::DoseCycle};
use crate::models::entities::{dosage, medication, person_medication, schedule};
use chrono::{DateTime, NaiveDate, Utc};
use sea_orm::prelude::Decimal;
use sea_orm::{
    ColumnTrait, DatabaseTransaction, DbErr, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
};
use serde_json::Value;
use std::collections::HashMap;
use std::str::FromStr;

#[derive(Clone, Copy, Default)]
pub struct Forecast {
    pub days_until_low_stock: Option<i64>,
    pub days_until_out_of_stock: Option<i64>,
}

pub async fn for_medications(
    db: &DatabaseTransaction,
    medications: &[medication::Model],
    settings: Option<&serde_json::Value>,
) -> Result<HashMap<i64, Forecast>, DbErr> {
    if medications.is_empty() {
        return Ok(HashMap::new());
    }
    let today = date_in_zone(
        Utc::now(),
        crate::models::settings::text(settings, &["time_zone"]),
    )
    .map_err(DbErr::Custom)?;
    for_medications_on(db, medications, today).await
}

async fn for_medications_on(
    db: &DatabaseTransaction,
    medications: &[medication::Model],
    today: NaiveDate,
) -> Result<HashMap<i64, Forecast>, DbErr> {
    let mut daily_rates = HashMap::<i64, Decimal>::new();
    collect_usage(db, medications, today, |medication_id, _, usage| {
        if let Some(rate) = usage.rate(usage.unit) {
            *daily_rates.entry(medication_id).or_default() += rate;
        }
    })
    .await?;
    Ok(medications
        .iter()
        .map(|medication| {
            let rate = daily_rates.get(&medication.id).copied().unwrap_or_default();
            (medication.id, forecast(medication, rate))
        })
        .collect())
}

pub(in crate::models::care) struct RecapForecast {
    pub medicines: HashMap<i64, Forecast>,
    pub options: HashMap<i64, Forecast>,
}

pub(in crate::models::care) async fn for_recap(
    db: &DatabaseTransaction,
    medications: &[medication::Model],
    options: &HashMap<i64, Vec<dosage::Model>>,
    today: NaiveDate,
) -> Result<RecapForecast, DbErr> {
    let mut medicine_rates = HashMap::<i64, Decimal>::new();
    let mut option_rates = HashMap::<i64, Decimal>::new();
    let source_options: HashMap<_, _> = options
        .values()
        .flatten()
        .map(|option| (option.id, option))
        .collect();
    let tracked: HashMap<i64, Vec<dosage::Model>> = options
        .iter()
        .filter_map(|(&id, rows)| {
            let filtered: Vec<_> = rows
                .iter()
                .filter(|row| row.current_supply.is_some())
                .cloned()
                .collect();
            (!filtered.is_empty()).then_some((id, filtered))
        })
        .collect();
    collect_usage(db, medications, today, |medicine_id, source_id, usage| {
        if let Some(tracked) = tracked.get(&medicine_id) {
            let source = source_id.and_then(|id| source_options.get(&id).copied());
            if source_id.is_some() && source.is_none() {
                return;
            }
            if let Some(option) = super::super::doses::selected_tracked_dosage(
                tracked,
                medicine_id,
                source,
                usage.amount,
                usage.unit,
            ) && let Some(rate) = usage.rate(Some(&option.unit))
            {
                *option_rates.entry(option.id).or_default() += rate;
            }
        } else if let Some(rate) = usage.rate(usage.unit) {
            *medicine_rates.entry(medicine_id).or_default() += rate;
        }
    })
    .await?;
    Ok(RecapForecast {
        medicines: medications
            .iter()
            .filter(|row| !tracked.contains_key(&row.id))
            .map(|row| {
                let rate = medicine_rates.get(&row.id).copied().unwrap_or_default();
                (row.id, forecast(row, rate))
            })
            .collect(),
        options: tracked
            .values()
            .flatten()
            .map(|row| {
                let rate = option_rates.get(&row.id).copied().unwrap_or_default();
                (
                    row.id,
                    supply_forecast(
                        row.current_supply,
                        row.reorder_threshold.unwrap_or_default(),
                        rate,
                    ),
                )
            })
            .collect(),
    })
}

struct Usage<'a> {
    amount: Option<Decimal>,
    unit: Option<&'a str>,
    max: i32,
    cycle: Option<i32>,
}

impl Usage<'_> {
    fn rate(&self, unit: Option<&str>) -> Option<Decimal> {
        Some(daily_rate(
            self.max,
            stock_quantity(self.amount, unit)?,
            self.cycle,
        ))
    }
}

async fn collect_usage(
    db: &DatabaseTransaction,
    medications: &[medication::Model],
    today: NaiveDate,
    mut add: impl FnMut(i64, Option<i64>, Usage<'_>),
) -> Result<(), DbErr> {
    if medications.is_empty() {
        return Ok(());
    }
    let ids: Vec<i64> = medications.iter().map(|medication| medication.id).collect();
    let mut last_schedule_id = 0;
    loop {
        let rows = schedule::Entity::find()
            .filter(
                schedule::Column::HouseholdId.is_in(medications.iter().map(|row| row.household_id)),
            )
            .filter(schedule::Column::MedicationId.is_in(ids.clone()))
            .filter(schedule::Column::Id.gt(last_schedule_id))
            .filter(schedule::Column::Active.eq(true))
            .filter(schedule::Column::StartDate.lte(today))
            .filter(crate::models::care::treatments::end_on_or_after(today))
            .order_by_asc(schedule::Column::Id)
            .limit(256)
            .all(db)
            .await?;
        if rows.is_empty() {
            break;
        }
        for row in &rows {
            if let Some(usage) = schedule_usage(row, today) {
                add(row.medication_id, row.source_dosage_option_id, usage);
            }
        }
        last_schedule_id = rows.last().map(|row| row.id).unwrap_or(last_schedule_id);
        if rows.len() < 256 {
            break;
        }
    }
    let mut last_assignment_id = 0;
    loop {
        let rows = person_medication::Entity::find()
            .filter(
                person_medication::Column::HouseholdId
                    .is_in(medications.iter().map(|row| row.household_id)),
            )
            .filter(person_medication::Column::MedicationId.is_in(ids.clone()))
            .filter(person_medication::Column::Id.gt(last_assignment_id))
            .filter(person_medication::Column::Active.eq(true))
            .filter(person_medication::Column::RetiredAt.is_null())
            .order_by_asc(person_medication::Column::Id)
            .limit(256)
            .all(db)
            .await?;
        if rows.is_empty() {
            break;
        }
        for row in &rows {
            if let Some(max) = row.max_daily_doses {
                add(
                    row.medication_id,
                    row.source_dosage_option_id,
                    Usage {
                        amount: row.dose_amount,
                        unit: row.dose_unit.as_deref(),
                        max,
                        cycle: row.dose_cycle,
                    },
                );
            }
        }
        last_assignment_id = rows.last().map(|row| row.id).unwrap_or(last_assignment_id);
        if rows.len() < 256 {
            break;
        }
    }
    Ok(())
}

fn date_in_zone(now: DateTime<Utc>, configured_zone: Option<&str>) -> Result<NaiveDate, String> {
    match configured_zone {
        None => Ok(now.date_naive()),
        Some(name) => name
            .parse::<chrono_tz::Tz>()
            .map(|zone| now.with_timezone(&zone).date_naive())
            .map_err(|_| format!("invalid TZ time zone: {name}")),
    }
}

#[cfg(test)]
fn schedule_rate(schedule: &schedule::Model, today: NaiveDate) -> Option<Decimal> {
    let usage = schedule_usage(schedule, today)?;
    usage.rate(usage.unit)
}

fn schedule_usage(schedule: &schedule::Model, today: NaiveDate) -> Option<Usage<'_>> {
    let config = effective_config(schedule, today);
    let defaults = &schedule.schedule_config;
    let max = configured_count(config)
        .filter(|count| *count > 0)
        .or_else(|| configured_count(defaults).filter(|count| *count > 0))
        .or(schedule.max_daily_doses)
        .or_else(|| crate::models::care::dose_slots::count(config))
        .or_else(|| crate::models::care::dose_slots::count(defaults))?;
    let amount = config_decimal(config, &["amount", "dose_amount"])
        .or_else(|| config_decimal(defaults, &["amount", "dose_amount"]))
        .or(schedule.dose_amount);
    let unit = config_string(config, &["unit", "dose_unit"])
        .or_else(|| config_string(defaults, &["unit", "dose_unit"]))
        .or(schedule.dose_unit.as_deref());
    Some(Usage {
        amount,
        unit,
        max,
        cycle: schedule.dose_cycle,
    })
}

fn daily_rate(max: i32, quantity: Decimal, cycle: Option<i32>) -> Decimal {
    let cycle_days = match cycle.and_then(DoseCycle::from_database) {
        Some(DoseCycle::Weekly) => Decimal::from(7),
        Some(DoseCycle::Monthly) => Decimal::new(30_436_875, 6),
        Some(DoseCycle::Daily) | None => Decimal::ONE,
    };
    Decimal::from(max) / cycle_days * quantity
}

fn effective_config(schedule: &schedule::Model, today: NaiveDate) -> &Value {
    if schedule.schedule_type == 5 {
        return covering_step(&schedule.schedule_config, today, parse_date)
            .unwrap_or(&schedule.schedule_config);
    }
    &schedule.schedule_config
}

fn config_decimal(config: &Value, names: &[&str]) -> Option<Decimal> {
    names.iter().find_map(|name| {
        config.get(*name).and_then(|value| {
            let value = value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string());
            Decimal::from_str(&value).ok()
        })
    })
}

fn config_string<'a>(config: &'a Value, names: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find_map(|name| config.get(*name).and_then(Value::as_str))
        .filter(|value| !value.is_empty())
}

fn stock_quantity(amount: Option<Decimal>, unit: Option<&str>) -> Option<Decimal> {
    let amount = amount?;
    if matches!(
        unit,
        Some("tablet" | "capsule" | "gummy" | "sachet" | "spray" | "drop" | "pad" | "ml")
    ) {
        Some(amount)
    } else {
        Some(Decimal::ONE)
    }
}

fn forecast(medication: &medication::Model, daily_rate: Decimal) -> Forecast {
    supply_forecast(
        medication.current_supply,
        medication.reorder_threshold,
        daily_rate,
    )
}

fn supply_forecast(
    current: Option<Decimal>,
    reorder_threshold: Decimal,
    daily_rate: Decimal,
) -> Forecast {
    let Some(current) = current else {
        return Forecast::default();
    };
    if daily_rate <= Decimal::ZERO {
        return Forecast::default();
    }
    Forecast {
        days_until_low_stock: days(current - reorder_threshold, daily_rate),
        days_until_out_of_stock: days(current, daily_rate),
    }
}

fn days(remaining: Decimal, daily_rate: Decimal) -> Option<i64> {
    if remaining <= Decimal::ZERO {
        return Some(0);
    }
    (remaining / daily_rate).ceil().to_string().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn schedule_model(config: Value) -> schedule::Model {
        schedule::Model {
            person_schedule_id: None,
            sharing_approval_id: None,
            canonical_origin: false,
            clinical_revision: None,
            origin_time_zone: None,
            execution_ended_at: None,
            id: 1,
            household_id: 1,
            portable_id: "s1".to_string(),
            person_id: 1,
            medication_id: 1,
            active: true,
            retired_at: None,
            start_date: Some(day(2026, 1, 1)),
            end_date: Some(day(2026, 12, 31)),
            max_daily_doses: None,
            min_hours_between_doses: None,
            source_dosage_option_id: None,
            dose_cycle: None,
            dose_amount: None,
            dose_unit: None,
            schedule_type: 1,
            schedule_config: config,
            frequency: None,
            notes: None,
            created_at: day(2026, 1, 1).and_hms_opt(0, 0, 0).unwrap(),
            updated_at: day(2026, 1, 1).and_hms_opt(0, 0, 0).unwrap(),
        }
    }

    fn medication_model(supply: Option<Decimal>, threshold: Decimal) -> medication::Model {
        medication::Model {
            id: 1,
            household_id: 1,
            created_at: day(2026, 1, 1).and_hms_opt(0, 0, 0).unwrap(),
            created_by_membership_id: None,
            portable_id: "m1".to_string(),
            name: None,
            friendly_name: None,
            category: None,
            description: None,
            barcode: None,
            dmd_code: None,
            dmd_system: None,
            dmd_concept_class: None,
            dose_amount: None,
            dose_unit: None,
            current_supply: supply,
            supply_at_last_restock: None,
            reorder_threshold: threshold,
            reorder_status: None,
            order_supplier: None,
            order_quantity: None,
            expiry_date: None,
            expected_arrival_on: None,
            ordered_at: None,
            reordered_at: None,
            warnings: None,
            default_schedule_type: 1,
            default_schedule_config: json!({}),
            location_id: 1,
            updated_at: day(2026, 1, 1).and_hms_opt(0, 0, 0).unwrap(),
        }
    }

    #[test]
    fn days_rounds_up_and_floors_at_zero() {
        assert_eq!(days(Decimal::from(10), Decimal::from(3)), Some(4));
        assert_eq!(days(Decimal::from(10), Decimal::from(2)), Some(5));
        assert_eq!(days(Decimal::from(0), Decimal::from(3)), Some(0));
        assert_eq!(days(Decimal::from(-5), Decimal::from(3)), Some(0));
    }

    #[test]
    fn stock_quantity_counts_discrete_units_only() {
        let two = Decimal::from(2);
        for unit in [
            "tablet", "capsule", "gummy", "sachet", "spray", "drop", "pad", "ml",
        ] {
            assert_eq!(stock_quantity(Some(two), Some(unit)), Some(two), "{unit}");
        }
        assert_eq!(stock_quantity(Some(two), Some("puff")), Some(Decimal::ONE));
        assert_eq!(stock_quantity(Some(two), None), Some(Decimal::ONE));
        assert_eq!(stock_quantity(None, Some("tablet")), None);
    }

    #[test]
    fn forecast_is_empty_without_supply_or_consumption() {
        let no_supply = medication_model(None, Decimal::from(10));
        assert_eq!(
            forecast(&no_supply, Decimal::from(2)).days_until_out_of_stock,
            None
        );
        let stocked = medication_model(Some(Decimal::from(30)), Decimal::from(10));
        assert_eq!(forecast(&stocked, Decimal::ZERO).days_until_low_stock, None);
    }

    #[test]
    fn forecast_projects_low_and_out_of_stock_days() {
        let stocked = medication_model(Some(Decimal::from(30)), Decimal::from(10));
        let projected = forecast(&stocked, Decimal::from(2));
        assert_eq!(projected.days_until_low_stock, Some(10));
        assert_eq!(projected.days_until_out_of_stock, Some(15));
        let below_threshold = medication_model(Some(Decimal::from(5)), Decimal::from(10));
        let projected = forecast(&below_threshold, Decimal::from(2));
        assert_eq!(projected.days_until_low_stock, Some(0));
        assert_eq!(projected.days_until_out_of_stock, Some(3));
    }

    #[test]
    fn schedule_rate_uses_cycle_length_and_config_amount() {
        let mut schedule = schedule_model(json!({"amount": "2", "unit": "tablet"}));
        schedule.max_daily_doses = Some(3);
        schedule.dose_cycle = Some(1);
        assert_eq!(
            schedule_rate(&schedule, day(2026, 6, 1)),
            Some(Decimal::from(3) / Decimal::from(7) * Decimal::from(2))
        );
        schedule.dose_cycle = Some(2);
        assert_eq!(
            schedule_rate(&schedule, day(2026, 6, 1)),
            Some(Decimal::from(3) / Decimal::from_str("30.436875").unwrap() * Decimal::from(2))
        );
        schedule.dose_cycle = None;
        assert_eq!(
            schedule_rate(&schedule, day(2026, 6, 1)),
            Some(Decimal::from(6))
        );
    }

    #[test]
    fn schedule_rate_falls_back_to_schedule_columns_and_skips_missing_data() {
        let mut schedule = schedule_model(json!({}));
        schedule.dose_amount = Some(Decimal::from(1));
        schedule.dose_unit = Some("tablet".to_string());
        assert_eq!(schedule_rate(&schedule, day(2026, 6, 1)), None);
        schedule.max_daily_doses = Some(2);
        assert_eq!(
            schedule_rate(&schedule, day(2026, 6, 1)),
            Some(Decimal::from(2))
        );
        schedule.dose_amount = None;
        assert_eq!(schedule_rate(&schedule, day(2026, 6, 1)), None);
    }

    #[test]
    fn taper_rate_uses_the_covering_steps_maximum() {
        let mut schedule = schedule_model(json!({"taper_steps": [
            {"start_date": "2026-06-01", "end_date": "2026-06-07", "max_daily_doses": 3},
            {"start_date": "2026-06-08", "end_date": "2026-06-14"},
        ]}));
        schedule.schedule_type = 5;
        schedule.dose_amount = Some(Decimal::from(2));
        schedule.dose_unit = Some("tablet".to_string());
        schedule.max_daily_doses = Some(1);

        assert_eq!(
            schedule_rate(&schedule, day(2026, 6, 3)),
            Some(Decimal::from(6))
        );
        assert_eq!(
            schedule_rate(&schedule, day(2026, 6, 10)),
            Some(Decimal::from(2))
        );

        schedule.max_daily_doses = None;
        assert_eq!(
            schedule_rate(&schedule, day(2026, 6, 3)),
            Some(Decimal::from(6))
        );
        assert_eq!(schedule_rate(&schedule, day(2026, 6, 10)), None);
    }

    #[test]
    fn taper_usage_inherits_the_prescribed_unit_and_limit() {
        let mut schedule = schedule_model(json!({
            "unit": "mg", "max_daily_doses": 2, "taper_steps": [
                {"start_date": "2026-06-01", "end_date": "2026-06-07", "amount": "5"},
            ],
        }));
        schedule.schedule_type = 5;
        schedule.dose_unit = None;
        schedule.max_daily_doses = None;
        let usage = schedule_usage(&schedule, day(2026, 6, 3)).unwrap();
        assert_eq!(usage.amount, Some(Decimal::from(5)));
        assert_eq!(usage.unit, Some("mg"));
        assert_eq!(usage.rate(usage.unit), Some(Decimal::from(2)));
    }

    #[test]
    fn effective_config_prefers_the_covering_taper_step() {
        let step = json!({"start_date": "2026-06-01", "end_date": "2026-06-07", "amount": "1"});
        let mut schedule = schedule_model(json!({"amount": "4", "taper_steps": [step.clone()]}));
        assert_eq!(
            effective_config(&schedule, day(2026, 6, 3)),
            &schedule.schedule_config
        );
        schedule.schedule_type = 5;
        assert_eq!(effective_config(&schedule, day(2026, 6, 3)), &step);
        assert_eq!(
            effective_config(&schedule, day(2026, 6, 10)),
            &schedule.schedule_config
        );
    }

    #[test]
    fn config_decimal_and_string_pick_first_named_value() {
        let config = json!({"amount": "2.5", "unit": "tablet", "empty": ""});
        assert_eq!(
            config_decimal(&config, &["dose_amount", "amount"]),
            Decimal::from_str("2.5").ok()
        );
        assert_eq!(config_decimal(&config, &["missing"]), None);
        assert_eq!(
            config_string(&config, &["dose_unit", "unit"]),
            Some("tablet")
        );
        assert_eq!(config_string(&config, &["empty", "missing"]), None);
        assert_eq!(config_string(&json!({"unit": 5}), &["unit"]), None);
    }

    #[test]
    fn date_in_zone_rejects_unknown_zones() {
        let now = "2026-06-01T14:00:00Z".parse::<DateTime<Utc>>().unwrap();
        assert_eq!(date_in_zone(now, None), Ok(day(2026, 6, 1)));
        assert_eq!(
            date_in_zone(now, Some("Pacific/Auckland")),
            Ok(day(2026, 6, 2))
        );
        assert_eq!(
            date_in_zone(now, Some("Europe/London")),
            Ok(day(2026, 6, 1))
        );
        assert!(date_in_zone(now, Some("Not/AZone")).is_err());
    }
}
