mod records;
mod rules;
mod worker;

pub use worker::{RecapTask, RecapWorker};

use super::{medications, reports};
use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    entities::{household, medication, version},
    errors::OperationError,
};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use records::preference;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, QuerySelect, Set};
use serde::Serialize;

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
    days: Option<i64>,
}

#[derive(Serialize)]
pub struct Recap {
    start: NaiveDate,
    end: NaiveDate,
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

pub async fn report(
    tenant: &TenantTransaction,
    start: NaiveDate,
    now: DateTime<Utc>,
    zone: Tz,
) -> Result<Recap, OperationError> {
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
        + history
            .cycle_summaries
            .iter()
            .map(|cycle| cycle.unexplained_missed)
            .sum::<usize>();
    let db = tenant.transaction();
    let medicines = access::medication_scope(tenant).all(db).await?;
    let forecast = medications::forecast::for_medications_on(
        db,
        &medicines,
        now.with_timezone(&zone).date_naive(),
    )
    .await?;
    let mut refills = medicines
        .iter()
        .filter_map(|item| {
            let current = item.current_supply?;
            let days = if current.is_zero() {
                Some(0)
            } else {
                forecast
                    .get(&item.id)?
                    .days_until_out_of_stock
                    .filter(|days| *days <= 7)
            };
            (current <= item.reorder_threshold || days.is_some()).then(|| Refill {
                name: item
                    .friendly_name
                    .clone()
                    .filter(|name| !name.is_empty())
                    .or_else(|| item.name.clone())
                    .unwrap_or_else(|| "Unnamed medicine".into()),
                days,
            })
        })
        .collect::<Vec<_>>();
    refills.sort_by(|left, right| {
        left.days
            .unwrap_or(i64::MAX)
            .cmp(&right.days.unwrap_or(i64::MAX))
            .then(left.name.cmp(&right.name))
    });

    let midnight = |date: NaiveDate| {
        date.and_hms_opt(0, 0, 0)
            .and_then(|local| local.and_local_timezone(zone).earliest())
            .map(|instant| instant.naive_utc())
            .ok_or(OperationError::Unavailable)
    };
    let changes: Vec<Option<String>> = version::Entity::find()
        .filter(version::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(version::Column::ItemType.eq("Medication"))
        .filter(
            version::Column::ItemId.is_in(medicines.iter().map(|item: &medication::Model| item.id)),
        )
        .filter(version::Column::CreatedAt.gte(midnight(start)?))
        .filter(version::Column::CreatedAt.lt(midnight(end + Duration::days(1))?))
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
    Ok(Recap {
        start,
        end,
        recorded: history.medication_takes.len(),
        missed,
        stock_changes,
        refills,
    })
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
}
