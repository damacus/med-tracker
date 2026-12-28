use super::{Display, MAX_READINGS, OperationError, measurement};
use crate::models::care::measurements::browser::Read;
use chrono::{Duration, NaiveDateTime};
use sea_orm::{FromQueryResult, QueryOrder, QuerySelect, prelude::Decimal};
use serde::Serialize;

#[derive(Clone, FromQueryResult)]
struct Sample {
    internal_id: i64,
    version: i64,
    observed_at: NaiveDateTime,
    offset_seconds: i32,
    kg: Decimal,
}

#[derive(Serialize)]
pub(crate) struct Point {
    at: i64,
    date: String,
    average: String,
    weight: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct History {
    points: Vec<Point>,
    latest: Option<String>,
    dense: bool,
    individual: bool,
}

fn project(rows: &[Sample], individual: bool) -> Result<History, OperationError> {
    let dense = rows.len() as u64 > MAX_READINGS;
    let mut points = Vec::new();
    if !dense {
        for (index, row) in rows.iter().enumerate() {
            let window = &rows[index.saturating_sub(2)..=index];
            if !individual && window.len() < 3 {
                continue;
            }
            let total: Decimal = window.iter().map(|sample| sample.kg).sum();
            let average = total / Decimal::from(window.len());
            let local = row
                .observed_at
                .checked_add_signed(Duration::seconds(row.offset_seconds.into()))
                .ok_or(OperationError::Unavailable)?;
            points.push(Point {
                at: row.observed_at.and_utc().timestamp_millis(),
                date: local.format("%Y-%m-%d %H:%M").to_string(),
                average: format!("{:.2}", average.round_dp(2)),
                weight: individual.then(|| format!("{:.2}", row.kg.round_dp(2))),
            });
        }
    }
    let latest = points
        .last()
        .map(|point| point.weight.as_ref().unwrap_or(&point.average).clone());
    Ok(History {
        points,
        latest,
        dense,
        individual,
    })
}

pub(crate) async fn load(read: &Read, person: &str) -> Result<History, OperationError> {
    use measurement::Column;
    if read.choices.display == Display::DirectionOnly {
        return Err(OperationError::Forbidden);
    }
    let rows = read
        .weight_query(person)?
        .select_only()
        .columns([
            Column::InternalId,
            Column::Version,
            Column::ObservedAt,
            Column::OffsetSeconds,
            Column::Kg,
        ])
        .order_by_asc(Column::ObservedAt)
        .order_by_asc(Column::Id)
        .limit(MAX_READINGS + 1)
        .into_model::<Sample>()
        .all(read.page.tenant.transaction())
        .await?;
    if rows.len() as u64 <= MAX_READINGS {
        read.remember_trend(rows.iter().map(|row| (row.internal_id, row.version)))?;
    }
    project(&rows, read.choices.display == Display::ReadingsAndAverage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_weight_projects_local_dates_and_complete_private_windows() {
        let sample = Sample {
            internal_id: 1,
            version: 1,
            observed_at: "2026-07-01T23:15:00".parse().unwrap(),
            offset_seconds: 3600,
            kg: Decimal::new(5216, 3),
        };
        let one = project(std::slice::from_ref(&sample), true).unwrap();
        assert_eq!(one.latest.as_deref(), Some("5.22"));
        assert_eq!(one.points[0].date, "2026-07-02 00:15");
        assert_eq!(
            one.points[0].at,
            sample.observed_at.and_utc().timestamp_millis()
        );
        assert!(project(&[], true).unwrap().points.is_empty());
        assert!(
            project(&[sample.clone(), sample.clone()], false)
                .unwrap()
                .points
                .is_empty()
        );
        let rollback = project(
            &[
                Sample {
                    observed_at: "2026-10-25T00:45:00".parse().unwrap(),
                    ..sample.clone()
                },
                Sample {
                    observed_at: "2026-10-25T01:15:00".parse().unwrap(),
                    offset_seconds: 0,
                    ..sample.clone()
                },
            ],
            true,
        )
        .unwrap();
        assert_eq!(rollback.points[0].date, "2026-10-25 01:45");
        assert_eq!(rollback.points[1].date, "2026-10-25 01:15");
        assert_eq!(rollback.points[1].at - rollback.points[0].at, 1_800_000);
        let large = project(&vec![sample; 10_001], true).unwrap();
        assert!(large.dense && large.latest.is_none() && large.points.is_empty());
    }
}
