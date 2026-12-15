use super::*;
use crate::models::care::measurements::trends::{
    self, Coverage, PlottedReading, Projection, RecordedDay,
};
use chrono::{Datelike, Days};
use sea_orm::prelude::Decimal;
use std::{cmp::Ordering, fmt::Write as _};

const LEFT: usize = 67;
const RIGHT: usize = 594;
const TOP: usize = 18;
const BOTTOM: usize = 210;

#[derive(Serialize)]
pub(super) struct Chart {
    selected_range: String,
    title: String,
    summary: String,
    average: Option<String>,
    recorded_days: u32,
    possible_days: u32,
    partial: bool,
    has_data: bool,
    has_readings: bool,
    earlier: Option<String>,
    later: Option<String>,
    line: String,
    points: Vec<Marker>,
    readings: Vec<ReadingMarker>,
    ticks: Vec<Tick>,
    labels: Vec<DateTick>,
    days: Vec<Day>,
}

#[derive(Serialize)]
struct Marker {
    x: usize,
    y: Option<u32>,
    complete: bool,
    selected: bool,
    href: String,
    label: String,
}

#[derive(Serialize)]
struct ReadingMarker {
    x: usize,
    y: u32,
    label: String,
}

#[derive(Serialize)]
struct Tick {
    y: u32,
    label: Option<String>,
}

#[derive(Serialize)]
struct DateTick {
    x: usize,
    label: String,
    align: &'static str,
}

#[derive(Serialize)]
struct Day {
    label: String,
    recorded: bool,
    average: Option<String>,
}

struct Point {
    coverage: Coverage,
    quantity: Option<Decimal>,
}

struct Scale {
    low: Decimal,
    high: Decimal,
    hidden: bool,
}

impl Scale {
    fn for_points(
        points: &[Point],
        extents: (Option<Decimal>, Option<Decimal>),
        hidden: bool,
    ) -> Self {
        let quantities = || points.iter().filter_map(|point| point.quantity);
        let low = quantities().chain(extents.0).min().unwrap_or_default();
        let high = quantities().chain(extents.1).max().unwrap_or(Decimal::ONE);
        let (low, high) = if hidden {
            (low, high)
        } else {
            let precision = Decimal::new(2, 0);
            (
                (low * precision).floor() / precision,
                (high * precision).ceil() / precision,
            )
        };
        let high = high.max(low + Decimal::new(5, 1));
        Self { low, high, hidden }
    }

    fn y(&self, value: Decimal) -> u32 {
        use sea_orm::prelude::Decimal;
        let height = Decimal::from(BOTTOM - TOP);
        let offset = ((self.high - value) / (self.high - self.low) * height)
            .round()
            .clamp(Decimal::ZERO, height);
        u32::try_from(TOP).expect("small chart origin") + u32::try_from(offset).unwrap_or_default()
    }

    fn ticks(&self) -> Vec<Tick> {
        (0..=4)
            .map(|index| {
                let value =
                    self.high - (self.high - self.low) * Decimal::from(index) / Decimal::from(4);
                Tick {
                    y: self.y(value),
                    label: (!self.hidden).then(|| value.round_dp(1).normalize().to_string()),
                }
            })
            .collect()
    }
}

fn matches_date(coverage: &Coverage, period: Period, date: NaiveDate) -> bool {
    match period {
        Period::Rolling => date == coverage.end_date,
        Period::CalendarWeek => (coverage.start_date..=coverage.end_date).contains(&date),
    }
}

fn x(index: usize, count: usize) -> usize {
    LEFT + (RIGHT - LEFT) * index / count.saturating_sub(1).max(1)
}

fn plot_date(coverage: &Coverage, period: Period) -> NaiveDate {
    match period {
        Period::Rolling => coverage.end_date,
        Period::CalendarWeek => coverage.start_date,
    }
}

fn summary(points: &[Point], selected: usize, labels: &Value) -> String {
    let current = points[selected].quantity;
    let previous = points[..selected]
        .iter()
        .rev()
        .map_while(|point| point.quantity)
        .last();
    let key = match current
        .zip(previous)
        .map(|(current, previous)| current.cmp(&previous))
    {
        Some(Ordering::Greater) => "up",
        Some(Ordering::Less) => "down",
        Some(Ordering::Equal) => "steady",
        None => "insufficient",
    };
    label(labels, key).to_owned()
}

fn label<'a>(labels: &'a Value, key: &str) -> &'a str {
    labels["weight"]["trends"][key].as_str().unwrap_or_default()
}

fn marker_label(point: &Point, hidden: bool, labels: &Value) -> String {
    let window = &point.coverage;
    let date = crate::views::local_date(window.end_date, labels);
    let mut description = format!(
        "{date} · {}: {}/{}",
        label(labels, "coverage"),
        window.recorded_days,
        window.possible_days
    );
    if let Some(value) = point.quantity.filter(|_| !hidden) {
        let _ = write!(description, " · {} kg", display_weight(&value.to_string()));
    }
    description
}

fn markers(
    page: &Page,
    points: &[Point],
    selected: usize,
    period: Period,
    scale: &Scale,
    labels: &Value,
) -> (Vec<Marker>, String) {
    let mut line = String::new();
    let mut connected = false;
    let markers = points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let x = x(index, points.len());
            let y = point.quantity.map(|value| scale.y(value));
            if let Some(y) = y {
                let verb = if connected { 'L' } else { 'M' };
                let _ = write!(line, "{verb}{x} {y} ");
            }
            connected = y.is_some();
            Marker {
                x,
                y,
                complete: point.coverage.recorded_days == 7,
                selected: index == selected,
                href: trend_url(page, Some(plot_date(&point.coverage, period))),
                label: marker_label(point, scale.hidden, labels),
            }
        })
        .collect();
    (markers, line)
}

fn reading_markers(
    readings: Vec<PlottedReading>,
    points: &[Point],
    period: Period,
    scale: &Scale,
    labels: &Value,
) -> Vec<ReadingMarker> {
    readings
        .into_iter()
        .filter_map(|reading| {
            let index = points
                .iter()
                .position(|point| matches_date(&point.coverage, period, reading.local_date))?;
            let value = reading.value.parse::<Decimal>().ok()?;
            Some(ReadingMarker {
                x: x(index, points.len()),
                y: scale.y(value),
                label: format!(
                    "{} · {} · {} kg",
                    crate::views::local_date(reading.local_date, labels),
                    reading.observed_at.format("%H:%M"),
                    display_weight(&reading.value)
                ),
            })
        })
        .collect()
}

fn days(selected: &Coverage, recorded: &[RecordedDay], labels: &Value) -> Vec<Day> {
    selected
        .start_date
        .iter_days()
        .take(selected.possible_days as usize)
        .map(|date| {
            let match_day = recorded.iter().find(|day| day.date == date);
            Day {
                label: crate::views::local_date(date, labels),
                recorded: match_day.is_some(),
                average: match_day
                    .and_then(|day| day.average)
                    .map(|mass| display_weight(&mass.to_string())),
            }
        })
        .collect()
}

pub(super) async fn load(
    page: &Page,
    choices: Choices,
    today: NaiveDate,
    requested: Option<NaiveDate>,
    labels: &Value,
) -> DomainResult<Chart, OperationError> {
    let period = choices.period;
    let lookback = if period == Period::Rolling {
        13
    } else {
        21 + u64::from(today.weekday().num_days_from_monday())
    };
    let query = trends::Filters::weight(
        page.person.portable_id.clone(),
        today - Days::new(lookback),
        today + Days::new(1),
        period,
        choices.display,
    )
    .validate(today)?;
    let (response, recorded) = trends::read_with_coverage(&page.tenant, &query).await?;
    let hidden = choices.display == Display::DirectionOnly;
    let (points, readings): (Vec<_>, _) = match response.into_projection() {
        Projection::DirectionOnly { points } => (
            points
                .into_iter()
                .map(|point| Point {
                    coverage: point.coverage,
                    quantity: point.position.map(Decimal::from),
                })
                .collect(),
            Vec::new(),
        ),
        Projection::ReadingsAndAverage {
            points, readings, ..
        } => (numeric(points), readings),
        Projection::AverageOnly { points, .. } => (numeric(points), Vec::new()),
    };
    let extents = if hidden {
        Default::default()
    } else {
        trends::chart_extents(&page.tenant, &query).await?
    };
    let scale = Scale::for_points(&points, extents, hidden);
    let last = points
        .len()
        .checked_sub(1)
        .ok_or(OperationError::Unavailable)?;
    let selected = requested
        .and_then(|date| {
            points
                .iter()
                .position(|point| matches_date(&point.coverage, period, date))
        })
        .unwrap_or(last);
    let selected_point = &points[selected];
    let coverage = &selected_point.coverage;
    let nav = |index: usize| trend_url(page, Some(plot_date(&points[index].coverage, period)));
    let (markers, line) = markers(page, &points, selected, period, &scale, labels);
    let readings = reading_markers(readings, &points, period, &scale, labels);
    Ok(Chart {
        selected_range: format!(
            "{} – {}",
            crate::views::local_date(coverage.start_date, labels),
            crate::views::local_date(coverage.end_date, labels)
        ),
        title: label(
            labels,
            if period == Period::Rolling {
                "rolling"
            } else {
                "calendar"
            },
        )
        .into(),
        summary: if hidden {
            summary(&points, selected, labels)
        } else {
            String::new()
        },
        average: selected_point
            .quantity
            .filter(|_| !hidden)
            .map(|mass| display_weight(&mass.to_string())),
        recorded_days: coverage.recorded_days,
        possible_days: coverage.possible_days,
        partial: coverage.in_progress,
        has_data: points.iter().any(|point| point.coverage.recorded_days > 0),
        has_readings: !readings.is_empty(),
        earlier: selected.checked_sub(1).map(nav),
        later: (selected < last).then(|| nav(selected + 1)),
        line,
        points: markers,
        readings,
        ticks: scale.ticks(),
        labels: [0, last / 2, last]
            .into_iter()
            .enumerate()
            .map(|(label_index, point)| DateTick {
                x: x(point, points.len()),
                label: short_date(plot_date(&points[point].coverage, period), labels),
                align: ["start", "middle", "end"][label_index],
            })
            .collect(),
        days: days(coverage, &recorded, labels),
    })
}

fn numeric(points: Vec<trends::AveragePoint>) -> Vec<Point> {
    points
        .into_iter()
        .map(|point| Point {
            coverage: point.coverage,
            quantity: point.average.and_then(|weight| weight.parse().ok()),
        })
        .collect()
}

fn short_date(date: NaiveDate, labels: &Value) -> String {
    let month = labels["reports"]["medication_review"]["months"][date.month0() as usize]
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(3)
        .collect::<String>();
    format!("{} {month}", date.day())
}
