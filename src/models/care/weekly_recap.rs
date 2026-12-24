mod records;
mod rules;
mod worker;

pub use worker::{RecapTask, RecapWorker};

use super::{medications, reports};
use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    entities::{dosage, household, medication, version},
    errors::OperationError,
};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use records::preference;
use sea_orm::prelude::Decimal;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, QuerySelect, Set};
use serde::Serialize;
use std::collections::HashMap;

const SEND_HOUR: u32 = 8;

fn monday_at_eight(date: NaiveDate, zone: Tz) -> Result<DateTime<Utc>, OperationError> {
    date.and_hms_opt(SEND_HOUR, 0, 0)
        .and_then(|local| local.and_local_timezone(zone).earliest())
        .map(|instant| instant.with_timezone(&Utc))
        .ok_or(OperationError::Unavailable)
}

fn due(
    now: DateTime<Utc>,
    zone: Tz,
) -> Result<(DateTime<Utc>, NaiveDate, DateTime<Utc>), OperationError> {
    let local = now.with_timezone(&zone);
    let monday =
        local.date_naive() - Duration::days(i64::from(local.weekday().num_days_from_monday()));
    let this_week = monday_at_eight(monday, zone)?;
    let (send_date, next) = if now >= this_week {
        (monday, monday_at_eight(monday + Duration::weeks(1), zone)?)
    } else {
        (monday - Duration::weeks(1), this_week)
    };
    Ok((
        monday_at_eight(send_date, zone)?,
        send_date - Duration::weeks(1),
        next,
    ))
}

pub async fn household_zone(tenant: &TenantTransaction) -> Result<Tz, OperationError> {
    let household = household::Entity::find_by_id(tenant.scope().household_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    household
        .timezone
        .parse()
        .map_err(|_| OperationError::Unavailable)
}

pub async fn enabled(tenant: &TenantTransaction) -> Result<bool, OperationError> {
    Ok(preference::Entity::find_by_id(tenant.membership().id)
        .one(tenant.transaction())
        .await?
        .and_then(|row| consent(&row, tenant))
        .is_some())
}

fn consent(row: &preference::Model, tenant: &TenantTransaction) -> Option<DateTime<Utc>> {
    if row.membership_joined_at == tenant.membership().joined_at {
        row.enabled_at
    } else {
        None
    }
}

pub async fn set_enabled(tenant: &TenantTransaction, enabled: bool) -> Result<(), OperationError> {
    access::recheck(tenant).await?;
    let now = Utc::now();
    let (_, _, next) = due(now, household_zone(tenant).await?)?;
    let scope = tenant.scope();
    let db = tenant.transaction();
    let id = tenant.membership().id;
    if let Some(row) = preference::Entity::find_by_id(id)
        .lock_exclusive()
        .one(db)
        .await?
    {
        if consent(&row, tenant).is_some() != enabled {
            let mut update: preference::ActiveModel = row.into();
            update.enabled_at = Set(enabled.then_some(now));
            update.membership_joined_at = Set(tenant.membership().joined_at);
            update.next_check_at = Set(next);
            update.update(db).await?;
        }
    } else if enabled {
        preference::Entity::insert(preference::ActiveModel {
            membership_id: Set(id),
            account_id: Set(scope.actor.account_id),
            membership_joined_at: Set(tenant.membership().joined_at),
            household_id: Set(scope.household_id),
            enabled_at: Set(Some(now)),
            next_check_at: Set(next),
            ..Default::default()
        })
        .on_conflict_do_nothing_on([preference::Column::MembershipId])
        .exec(db)
        .await?;
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Refill {
    name: String,
    option: Option<String>,
    days: Option<i64>,
}

fn refill(
    name: &str,
    option: Option<String>,
    supply: Option<Decimal>,
    threshold: Decimal,
    forecast: &medications::forecast::Forecast,
) -> Option<Refill> {
    let supply = supply?;
    let days = if supply.is_zero() {
        Some(0)
    } else {
        forecast.days_until_out_of_stock.filter(|days| *days <= 7)
    };
    (supply <= threshold || days.is_some()).then(|| Refill {
        name: name.to_owned(),
        option,
        days,
    })
}

async fn refills(
    tenant: &TenantTransaction,
    medicines: &[medication::Model],
    today: NaiveDate,
) -> Result<Vec<Refill>, OperationError> {
    let db = tenant.transaction();
    let options = dosage::Entity::find()
        .filter(dosage::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(dosage::Column::MedicationId.is_in(medicines.iter().map(|medicine| medicine.id)))
        .all(db)
        .await?
        .into_iter()
        .fold(HashMap::<i64, Vec<_>>::new(), |mut grouped, option| {
            grouped
                .entry(option.medication_id)
                .or_default()
                .push(option);
            grouped
        });
    let forecast = medications::forecast::for_recap(db, medicines, &options, today).await?;
    let mut refills = Vec::new();
    for medicine in medicines {
        let name = medicine
            .friendly_name
            .as_deref()
            .filter(|name| !name.is_empty())
            .or(medicine.name.as_deref())
            .unwrap_or("Unnamed medicine");
        if let Some(forecast) = forecast.medicines.get(&medicine.id) {
            refills.extend(refill(
                name,
                None,
                medicine.current_supply,
                medicine.reorder_threshold,
                forecast,
            ));
        } else if let Some(options) = options.get(&medicine.id) {
            for option in options {
                if let Some(forecast) = forecast.options.get(&option.id) {
                    refills.extend(refill(
                        name,
                        Some(format!("{} {}", option.amount.normalize(), option.unit)),
                        option.current_supply,
                        option.reorder_threshold.unwrap_or_default(),
                        forecast,
                    ));
                }
            }
        }
    }
    refills.sort_by(|left, right| {
        left.days
            .unwrap_or(i64::MAX)
            .cmp(&right.days.unwrap_or(i64::MAX))
            .then(left.name.cmp(&right.name))
            .then(left.option.cmp(&right.option))
    });
    Ok(refills)
}

#[derive(Serialize)]
pub struct Recap {
    pub(crate) start: NaiveDate,
    pub(crate) end: NaiveDate,
    recorded: usize,
    missed: usize,
    stock_changes: usize,
    refills: Vec<Refill>,
}

impl Recap {
    fn has_content(&self) -> bool {
        self.recorded > 0 || self.missed > 0 || self.stock_changes > 0 || !self.refills.is_empty()
    }
}

fn missed_cycles(cycles: &[reports::CycleSummary], start: NaiveDate, end: NaiveDate) -> usize {
    cycles
        .iter()
        .filter(|cycle| (start..=end).contains(&cycle.window_ends_on))
        .map(|cycle| cycle.unexplained_missed)
        .sum()
}

pub async fn report(
    tenant: &TenantTransaction,
    start: NaiveDate,
    now: DateTime<Utc>,
    zone: Tz,
) -> Result<Recap, OperationError> {
    Ok(report_with_people(tenant, start, now, zone).await?.0)
}

pub(crate) async fn report_with_people(
    tenant: &TenantTransaction,
    start: NaiveDate,
    now: DateTime<Utc>,
    zone: Tz,
) -> Result<(Recap, Vec<crate::models::entities::person::Model>), OperationError> {
    if start.weekday() != chrono::Weekday::Mon || start > due(now, zone)?.1 {
        return Err(OperationError::NotFound);
    }
    reports::require_ordinary_report_access(tenant, now.with_timezone(&zone).date_naive()).await?;
    let end = start + Duration::days(6);
    let people = reports::accessible_people(tenant, PersonAccess::View).await?;
    let history = reports::ordinary_history(tenant, &people, start, end, now, zone).await?;
    let missed = history
        .daily_outcomes
        .iter()
        .map(|day| day.unexplained_missed)
        .sum::<usize>()
        + missed_cycles(&history.cycle_summaries, start, end);
    let db = tenant.transaction();
    let medicines = access::medication_scope(tenant).all(db).await?;
    let refills = refills(tenant, &medicines, now.with_timezone(&zone).date_naive()).await?;

    let midnight = |date: NaiveDate| {
        date.and_hms_opt(0, 0, 0)
            .and_then(|local| local.and_local_timezone(zone).earliest())
            .map(|instant| instant.naive_utc())
            .ok_or(OperationError::Unavailable)
    };
    let mut stock_history = version::Entity::find()
        .filter(version::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(version::Column::ItemType.eq("Medication"))
        .filter(version::Column::CreatedAt.gte(midnight(start)?))
        .filter(version::Column::CreatedAt.lt(midnight(end + Duration::days(1))?));
    if !access::can_manage_household(tenant) {
        stock_history = stock_history
            .filter(version::Column::ItemId.is_in(medicines.iter().map(|item| item.id)));
    }
    let changes: Vec<Option<String>> = stock_history
        .select_only()
        .column(version::Column::ObjectChanges)
        .into_tuple()
        .all(db)
        .await?;
    let stock_changes = changes
        .iter()
        .flatten()
        .filter_map(|change| serde_json::from_str::<serde_json::Value>(change).ok())
        .filter(|change| change.get("current_supply").is_some())
        .count();
    access::recheck(tenant).await?;
    reports::require_ordinary_report_access(tenant, now.with_timezone(&zone).date_naive()).await?;
    Ok((
        Recap {
            start,
            end,
            recorded: history.medication_takes.len(),
            missed,
            stock_changes,
            refills,
        },
        people,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recap_follows_household_monday_across_dst() {
        let zone = chrono_tz::Europe::London;
        let before = "2026-03-30T06:59:00Z".parse().unwrap();
        let (_, old, next) = due(before, zone).unwrap();
        assert_eq!(old.to_string(), "2026-03-16");
        assert_eq!(next.to_rfc3339(), "2026-03-30T07:00:00+00:00");
        let (_, current, _) = due(next, zone).unwrap();
        assert_eq!(current.to_string(), "2026-03-23");
    }

    #[test]
    fn monthly_miss_only_counts_in_the_week_the_cycle_ends() {
        let date = |day| NaiveDate::from_ymd_opt(2026, 7, day).unwrap();
        let cycles = [reports::CycleSummary {
            window_starts_on: date(1),
            window_ends_on: date(31),
            source_id: 1,
            person_name: "Synthetic person".into(),
            medication_name: "Synthetic medicine".into(),
            expected: 1,
            actual: 0,
            not_taken: 0,
            unexplained_missed: 1,
        }];
        assert_eq!(missed_cycles(&cycles, date(20), date(26)), 0);
        assert_eq!(
            missed_cycles(&cycles, date(27), date(27) + Duration::days(6)),
            1
        );
    }
}
