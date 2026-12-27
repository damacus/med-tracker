use std::{cmp::Ordering, collections::BTreeMap};

use chrono::{DateTime, Datelike, Days, FixedOffset, NaiveDate, NaiveDateTime};
use sea_orm::{
    ColumnTrait, DatabaseTransaction, FromQueryResult, QueryOrder, QuerySelect, QueryTrait, Select,
    prelude::Decimal, sea_query::WindowStatement,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::store::{self, measurement};
use crate::models::{access::TenantTransaction, errors::OperationError};

pub(crate) mod personal;
pub(crate) mod preferences;

const MAX_DAYS: i64 = 366;
const MAX_READINGS: u64 = 10_000;
const LOOKBACK: Days = Days::new(6);

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    BodyWeight,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Period {
    #[serde(rename = "rolling_7d")]
    Rolling,
    CalendarWeek,
}

impl Period {
    fn anchor(self, date: NaiveDate) -> NaiveDate {
        match self {
            Self::Rolling => date,
            Self::CalendarWeek => date - Days::new(date.weekday().num_days_from_monday().into()),
        }
    }

    fn edges(self, anchor: NaiveDate) -> (NaiveDate, NaiveDate) {
        match self {
            Self::Rolling => (anchor - LOOKBACK, anchor),
            Self::CalendarWeek => (anchor, anchor + LOOKBACK),
        }
    }
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Display {
    ReadingsAndAverage,
    AverageOnly,
    DirectionOnly,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Filters {
    person_id: String,
    kind: Kind,
    from: NaiveDate,
    until: NaiveDate,
    period: Period,
    display: Display,
}

pub(crate) struct TrendQuery {
    filters: Filters,
    first_anchor: NaiveDate,
    last_anchor: NaiveDate,
    today: NaiveDate,
}

pub(crate) fn invalid_range() -> OperationError {
    OperationError::Validation {
        details: json!({
            "measurement_trends": [
                "Supply a person, measurement kind, period, display and a date range of 1 to 366 days"
            ]
        }),
    }
}

impl Filters {
    pub(crate) fn validate(self, today: NaiveDate) -> Result<TrendQuery, OperationError> {
        let days = (self.until - self.from).num_days();
        let valid_year = |date: NaiveDate| (1..=9999).contains(&date.year());
        if self.person_id.is_empty()
            || !(1..=MAX_DAYS).contains(&days)
            || !valid_year(self.from)
            || !valid_year(self.until)
        {
            return Err(invalid_range());
        }
        let first_anchor = self.period.anchor(self.from);
        let last_anchor = self.period.anchor(self.until - Days::new(1));
        if !valid_year(self.period.edges(first_anchor).0)
            || !valid_year(self.period.edges(last_anchor).1)
        {
            return Err(invalid_range());
        }
        Ok(TrendQuery {
            filters: self,
            first_anchor,
            last_anchor,
            today,
        })
    }
}

impl TrendQuery {
    fn input_dates(&self) -> (NaiveDate, NaiveDate) {
        let first = if self.first_anchor > self.today {
            self.first_anchor
        } else {
            self.filters.period.edges(self.first_anchor).0
        };
        (
            first,
            self.filters
                .period
                .edges(self.last_anchor)
                .1
                .min(self.today),
        )
    }

    fn windows(&self) -> impl Iterator<Item = Coverage> + '_ {
        let step = match self.filters.period {
            Period::Rolling => 1,
            Period::CalendarWeek => 7,
        };
        self.first_anchor
            .iter_days()
            .step_by(step)
            .take_while(|anchor| *anchor <= self.last_anchor)
            .map(|anchor| {
                let (start_date, end_date) = self.filters.period.edges(anchor);
                let in_progress = matches!(self.filters.period, Period::CalendarWeek)
                    && (start_date..=end_date).contains(&self.today);
                let possible_days = if in_progress {
                    self.today.weekday().num_days_from_monday() + 1
                } else {
                    7
                };
                Coverage {
                    start_date,
                    end_date,
                    recorded_days: 0,
                    possible_days,
                    in_progress,
                }
            })
    }

    fn averages<'a>(
        &'a self,
        daily: &'a DailyAverages,
    ) -> impl Iterator<Item = PeriodAverage> + 'a {
        self.windows().map(|window| {
            let is_future = match self.filters.period {
                Period::Rolling => window.end_date > self.today,
                Period::CalendarWeek => window.start_date > self.today,
            };
            PeriodAverage::calculate(window, (!is_future).then_some(daily))
        })
    }
}

#[derive(Serialize)]
pub(crate) struct Coverage {
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub recorded_days: u32,
    pub possible_days: u32,
    pub in_progress: bool,
}

#[derive(Serialize)]
pub(crate) struct AveragePoint {
    #[serde(flatten)]
    pub coverage: Coverage,
    pub average: Option<String>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Direction {
    Up,
    Down,
    Steady,
}

#[derive(Serialize)]
pub(crate) struct DirectionPoint {
    #[serde(flatten)]
    pub coverage: Coverage,
    pub direction: Option<Direction>,
    pub position: Option<usize>,
}

#[derive(Serialize)]
pub(crate) struct PlottedReading {
    pub observed_at: DateTime<FixedOffset>,
    pub local_date: NaiveDate,
    pub value: String,
}

#[derive(Serialize)]
#[serde(tag = "display", rename_all = "snake_case")]
pub(crate) enum Projection {
    ReadingsAndAverage {
        unit: &'static str,
        points: Vec<AveragePoint>,
        readings: Vec<PlottedReading>,
    },
    AverageOnly {
        unit: &'static str,
        points: Vec<AveragePoint>,
    },
    DirectionOnly {
        points: Vec<DirectionPoint>,
    },
}

#[derive(Serialize)]
struct TrendData {
    kind: Kind,
    period: Period,
    #[serde(flatten)]
    projection: Projection,
}

impl Filters {
    pub(crate) fn weight(
        person_id: String,
        from: NaiveDate,
        until: NaiveDate,
        period: Period,
        display: Display,
    ) -> Self {
        Self {
            person_id,
            kind: Kind::BodyWeight,
            from,
            until,
            period,
            display,
        }
    }
}

impl TrendResponse {
    pub(crate) fn into_projection(self) -> Projection {
        self.data.projection
    }
}

pub(crate) async fn chart_extents(
    read: &super::browser::Read,
    query: &TrendQuery,
) -> Result<(Option<Decimal>, Option<Decimal>), OperationError> {
    use measurement::Column;
    let filters = &query.filters;
    let last = (filters.until - Days::new(1)).min(query.today);
    let tenant = &read.page.tenant;
    let select = read.trend_query(&filters.person_id, filters.from, last)?;
    Ok(select
        .select_only()
        .column_as(Column::Kg.min(), "minimum")
        .column_as(Column::Kg.max(), "maximum")
        .into_tuple()
        .one(tenant.transaction())
        .await?
        .unwrap_or_default())
}

#[derive(Serialize)]
pub(crate) struct TrendResponse {
    data: TrendData,
}

type DailyAverages = BTreeMap<NaiveDate, Decimal>;

struct PeriodAverage {
    coverage: Coverage,
    average: Option<Decimal>,
    first_day: Option<NaiveDate>,
}

impl PeriodAverage {
    fn calculate(mut coverage: Coverage, daily: Option<&DailyAverages>) -> Self {
        let mut sum = Decimal::ZERO;
        let mut first_day = None;
        if let Some(daily) = daily {
            for (&date, &average) in daily.range(coverage.start_date..=coverage.end_date) {
                first_day.get_or_insert(date);
                sum += average;
                coverage.recorded_days += 1;
            }
        }
        let average = sum.checked_div(Decimal::from(coverage.recorded_days));
        Self {
            coverage,
            average,
            first_day,
        }
    }

    fn numeric(self) -> AveragePoint {
        AveragePoint {
            coverage: self.coverage,
            average: self.average.map(|average| average.normalize().to_string()),
        }
    }

    fn direction_from(&self, previous: &Self) -> Option<Direction> {
        if self.coverage.recorded_days == 1
            && previous.coverage.recorded_days == 1
            && self.first_day == previous.first_day
        {
            return None;
        }
        Some(match self.average?.cmp(&previous.average?) {
            Ordering::Less => Direction::Down,
            Ordering::Equal => Direction::Steady,
            Ordering::Greater => Direction::Up,
        })
    }
}

fn direction_points(points: Vec<PeriodAverage>) -> Vec<DirectionPoint> {
    let directions: Vec<_> = std::iter::once(None)
        .chain(
            points
                .windows(2)
                .map(|pair| pair[1].direction_from(&pair[0])),
        )
        .collect();
    let visible_at = |index: usize| {
        directions[index].is_some() || directions.get(index + 1).is_some_and(Option::is_some)
    };
    let mut ranked: Vec<_> = points
        .iter()
        .enumerate()
        .filter_map(|(index, point)| point.average.filter(|_| visible_at(index)))
        .collect();
    ranked.sort_unstable();
    ranked.dedup();

    points
        .into_iter()
        .enumerate()
        .map(|(index, point)| DirectionPoint {
            coverage: point.coverage,
            direction: directions[index],
            position: point
                .average
                .filter(|_| visible_at(index))
                .and_then(|average| ranked.binary_search(&average).ok()),
        })
        .collect()
}

#[derive(FromQueryResult)]
struct ObservedPoint {
    local_date: NaiveDate,
    observed_at: NaiveDateTime,
    offset_seconds: i32,
    kg: Decimal,
    day_average: Decimal,
}

async fn readings_and_daily(
    query: Select<measurement::Entity>,
    db: &DatabaseTransaction,
    filters: &Filters,
) -> Result<(Vec<PlottedReading>, DailyAverages), OperationError> {
    use measurement::Column;

    let mut query = query
        .select_only()
        .columns([
            Column::LocalDate,
            Column::ObservedAt,
            Column::OffsetSeconds,
            Column::Kg,
        ])
        .order_by_asc(Column::ObservedAt)
        .order_by_asc(Column::Id)
        .limit(MAX_READINGS + 1);
    QueryTrait::query(&mut query).expr_window_as(
        Column::Kg.avg(),
        WindowStatement::partition_by(Column::LocalDate),
        "day_average",
    );
    let rows = query.into_model::<ObservedPoint>().all(db).await?;
    if rows.len() as u64 > MAX_READINGS {
        return Err(OperationError::Validation {
            details: json!({
                "measurement_trends": [
                    "Too many readings to plot. Choose a shorter range or show averages only"
                ]
            }),
        });
    }

    let mut readings = Vec::new();
    let mut daily = DailyAverages::new();
    for row in rows {
        daily.insert(row.local_date, row.day_average);
        if (filters.from..filters.until).contains(&row.local_date) {
            let offset = FixedOffset::east_opt(row.offset_seconds)
                .ok_or_else(|| OperationError::unavailable("measurement_offset"))?;
            readings.push(PlottedReading {
                observed_at: row.observed_at.and_utc().with_timezone(&offset),
                local_date: row.local_date,
                value: row.kg.normalize().to_string(),
            });
        }
    }
    Ok((readings, daily))
}

async fn daily_averages(
    query: Select<measurement::Entity>,
    db: &DatabaseTransaction,
) -> Result<DailyAverages, OperationError> {
    use measurement::Column;

    Ok(query
        .select_only()
        .column(Column::LocalDate)
        .column_as(Column::Kg.avg(), "day_average")
        .group_by(Column::LocalDate)
        .into_tuple::<(NaiveDate, Decimal)>()
        .all(db)
        .await?
        .into_iter()
        .collect())
}

#[derive(Serialize)]
pub(crate) struct ReportWeek {
    #[serde(skip)]
    pub(crate) start_date: NaiveDate,
    #[serde(skip)]
    pub(crate) end_date: NaiveDate,
    pub(crate) period_label: Option<String>,
    pub(crate) recorded_days: u32,
    pub(crate) possible_days: u32,
    pub(crate) average_kg: Option<String>,
}

pub(crate) async fn report_weeks(
    tenant: &TenantTransaction,
    person: &str,
    start: NaiveDate,
    end: NaiveDate,
    today: NaiveDate,
) -> Result<Vec<ReportWeek>, OperationError> {
    let last = end.min(today);
    let select = store::trend_query(tenant, person, start, last).await?;
    let daily = if start <= last {
        daily_averages(select, tenant.transaction()).await?
    } else {
        DailyAverages::new()
    };
    Ok(report_week_rows(start, end, today, &daily))
}

fn report_week_rows(
    mut start: NaiveDate,
    end: NaiveDate,
    today: NaiveDate,
    daily: &DailyAverages,
) -> Vec<ReportWeek> {
    let end = end.min(today);
    let mut weeks = Vec::new();
    while start <= end {
        let remaining = (end - start).num_days() as u64;
        let span = remaining.min(u64::from(6 - start.weekday().num_days_from_monday()));
        let last = start + Days::new(span);
        let average = PeriodAverage::calculate(
            Coverage {
                start_date: start,
                end_date: last,
                recorded_days: 0,
                possible_days: span as u32 + 1,
                in_progress: false,
            },
            Some(daily),
        );
        weeks.push(ReportWeek {
            start_date: start,
            end_date: last,
            period_label: None,
            recorded_days: average.coverage.recorded_days,
            possible_days: average.coverage.possible_days,
            average_kg: average
                .average
                .map(|value| format!("{:.2}", value.round_dp(2))),
        });
        if last == end {
            break;
        }
        start = last + Days::new(1);
    }
    weeks
}

pub(crate) async fn read(
    tenant: &TenantTransaction,
    query: &TrendQuery,
) -> Result<TrendResponse, OperationError> {
    let (first, last) = query.input_dates();
    let select = store::trend_query(tenant, &query.filters.person_id, first, last).await?;
    Ok(coverage(tenant.transaction(), query, select).await?.0)
}

pub(crate) async fn read_with_coverage(
    read: &super::browser::Read,
    query: &TrendQuery,
) -> Result<(TrendResponse, Vec<RecordedDay>), OperationError> {
    let filters = &query.filters;
    let (first, last) = query.input_dates();
    let select = read.trend_query(&filters.person_id, first, last)?;
    coverage(read.page.tenant.transaction(), query, select).await
}

async fn coverage(
    db: &DatabaseTransaction,
    query: &TrendQuery,
    select: Select<measurement::Entity>,
) -> Result<(TrendResponse, Vec<RecordedDay>), OperationError> {
    let filters = &query.filters;
    let (readings, daily) = match filters.display {
        Display::ReadingsAndAverage => readings_and_daily(select, db, filters).await?,
        _ => (Vec::new(), daily_averages(select, db).await?),
    };
    let points = query.averages(&daily);
    let projection = match filters.display {
        Display::ReadingsAndAverage => Projection::ReadingsAndAverage {
            unit: "kg",
            points: points.map(PeriodAverage::numeric).collect(),
            readings,
        },
        Display::AverageOnly => Projection::AverageOnly {
            unit: "kg",
            points: points.map(PeriodAverage::numeric).collect(),
        },
        Display::DirectionOnly => Projection::DirectionOnly {
            points: direction_points(points.collect()),
        },
    };
    Ok((
        TrendResponse {
            data: TrendData {
                kind: filters.kind,
                period: filters.period,
                projection,
            },
        },
        daily
            .into_iter()
            .map(|(date, average)| RecordedDay {
                date,
                average: matches!(filters.display, Display::ReadingsAndAverage).then_some(average),
            })
            .collect(),
    ))
}

pub(crate) struct RecordedDay {
    pub date: NaiveDate,
    pub average: Option<Decimal>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gp_weekly_weight_rows_give_each_recorded_day_equal_weight_and_clip_dates() {
        let day = |year, month, day| NaiveDate::from_ymd_opt(year, month, day).unwrap();
        let daily = DailyAverages::from([
            (day(2025, 12, 29), Decimal::new(13051, 2)),
            (day(2025, 12, 30), Decimal::new(75, 0)),
            (day(2025, 12, 31), Decimal::new(8562, 2)),
            (day(2026, 1, 12), Decimal::new(8143, 2)),
            (day(2026, 1, 14), Decimal::new(12017, 2)),
        ]);
        let today = day(2026, 1, 13);
        let rows = report_week_rows(day(2025, 12, 30), day(2026, 1, 16), today, &daily);
        let actual = rows
            .iter()
            .map(|week| {
                (
                    week.start_date,
                    week.end_date,
                    week.recorded_days,
                    week.possible_days,
                    week.average_kg.as_deref(),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            actual,
            [
                (day(2025, 12, 30), day(2026, 1, 4), 2, 6, Some("80.31")),
                (day(2026, 1, 5), day(2026, 1, 11), 0, 7, None),
                (day(2026, 1, 12), day(2026, 1, 13), 1, 2, Some("81.43")),
            ]
        );
        assert!(report_week_rows(day(2026, 1, 14), day(2026, 1, 16), today, &daily).is_empty());
        let long = report_week_rows(day(2024, 1, 1), day(2025, 1, 1), today, &daily);
        assert_eq!(long.iter().map(|week| week.possible_days).sum::<u32>(), 367);
    }

    #[test]
    fn measurement_trend_calendar_week_counts_elapsed_days_through_sunday() {
        let date = |day| NaiveDate::from_ymd_opt(2020, 10, day).unwrap();
        for (today, possible_days, in_progress, last_input) in [
            (date(18), 7, false, date(18)),
            (date(19), 1, true, date(19)),
            (date(25), 7, true, date(25)),
            (date(26), 7, false, date(25)),
        ] {
            let query = Filters {
                person_id: "synthetic".into(),
                kind: Kind::BodyWeight,
                from: date(22),
                until: date(23),
                period: Period::CalendarWeek,
                display: Display::AverageOnly,
            }
            .validate(today)
            .unwrap();
            let window = query.windows().next().unwrap();
            assert_eq!(window.start_date, date(19));
            assert_eq!(window.end_date, date(25));
            assert_eq!(window.possible_days, possible_days);
            assert_eq!(window.in_progress, in_progress);
            assert_eq!(query.input_dates(), (date(19), last_input));
        }
    }

    #[test]
    fn measurement_trend_future_rolling_point_does_not_reuse_past_readings() {
        let date = |day| NaiveDate::from_ymd_opt(2020, 10, day).unwrap();
        let today = date(20);
        let query = Filters {
            person_id: "synthetic".into(),
            kind: Kind::BodyWeight,
            from: today,
            until: date(22),
            period: Period::Rolling,
            display: Display::AverageOnly,
        }
        .validate(today)
        .unwrap();
        let daily = [(today, Decimal::new(82, 0))].into_iter().collect();
        let points: Vec<_> = query.averages(&daily).collect();
        assert_eq!(query.input_dates(), (date(14), today));
        assert_eq!(points[0].average, Some(Decimal::new(82, 0)));
        assert_eq!(points[1].average, None);
        assert_eq!(points[1].coverage.recorded_days, 0);
    }
}
