use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io::{Cursor, Write},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{Days, NaiveDate, Utc};
use sea_orm::{
    ColumnTrait, QueryFilter, QuerySelect, QueryTrait, prelude::Decimal, sea_query::Expr,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::models::{
    access::{self, TenantTransaction},
    care::{
        measurements::{
            Activity, Arm, Component, HistoryQuery, Kind, MealContext, Reading, bmi, store, trends,
        },
        review_prompts::page::adult,
        weekly_recap::household_zone,
    },
    entities::person,
    errors::OperationError,
    identity::browser::BrowserPage,
};

#[derive(Clone, Copy, Serialize)]
pub(crate) struct Range {
    pub start: NaiveDate,
    pub end: NaiveDate,
}

#[derive(Serialize)]
pub struct Report {
    pub(crate) person: String,
    pub(crate) generated_at: chrono::DateTime<chrono::Utc>,
    pub(crate) range: Range,
    pub(crate) show_readings: bool,
    pub(crate) show_summary: bool,
    pub(crate) show_charts: bool,
    pub(crate) series: Vec<Series>,
    pub(crate) units: Units,
    pub(crate) include_bmi: bool,
    pub(crate) bmi: Option<Bmi>,
    pub(crate) weight_average: Option<WeightAverage>,
    pub(crate) weight_hidden: bool,
    pub(crate) reveal_weight: bool,
    pub(crate) photos: Vec<Photo>,
}

impl Report {
    pub(crate) fn localize_groups(&mut self, labels: &serde_json::Value) {
        let measurement_labels = &labels["measurements"];
        for series in &mut self.series {
            for statistic in &mut series.measurements {
                statistic.group_label = statistic.group.label(measurement_labels);
            }
        }
    }

    pub(crate) fn selected_notes(&self) -> Vec<(Uuid, i64)> {
        self.series
            .iter()
            .flat_map(|series| &series.readings)
            .filter(|row| row.reading.note.is_some())
            .map(|row| (row.reading.portable_id, row.reading.version))
            .collect()
    }

    pub(crate) fn weight_access(&self) -> Option<trends::Display> {
        if self.reveal_weight {
            return None;
        }
        if self.bmi.is_some()
            || self
                .series
                .iter()
                .any(|series| series.kind == Kind::BodyWeight)
        {
            return Some(trends::Display::ReadingsAndAverage);
        }
        self.weight_average
            .as_ref()
            .map(|_| trends::Display::AverageOnly)
    }

    fn pressure_readings(&self) -> &[ReportReading] {
        self.series
            .iter()
            .find(|series| self.show_readings && series.kind == Kind::BloodPressure)
            .map_or(&[], |series| series.readings.as_slice())
    }

    pub(crate) async fn has_photos(
        &self,
        tenant: &TenantTransaction,
    ) -> Result<bool, OperationError> {
        let ids: Vec<_> = self
            .pressure_readings()
            .iter()
            .map(|row| row.reading.portable_id)
            .collect();
        if ids.is_empty() {
            return Ok(false);
        }
        Ok(!store::photo::available(tenant, &ids).await?.is_empty())
    }

    pub(crate) async fn include_photos(
        &mut self,
        tenant: &TenantTransaction,
    ) -> Result<(), OperationError> {
        let rows = self.pressure_readings();
        let ids: Vec<_> = rows.iter().map(|row| row.reading.portable_id).collect();
        let mut saved: HashMap<_, _> = store::photo::load(tenant, &ids)
            .await?
            .into_iter()
            .collect();
        self.photos = rows
            .iter()
            .filter_map(|row| {
                let reading = &row.reading;
                Some(Photo {
                    revision: (reading.portable_id, reading.version),
                    observed_at: reading.observed_at,
                    time_zone: reading.time_zone.clone(),
                    components: row.display_components.clone(),
                    jpeg: saved.remove(&reading.portable_id)?,
                })
            })
            .collect();
        Ok(())
    }
}

#[derive(Serialize)]
pub(crate) struct Photo {
    #[serde(skip)]
    revision: (Uuid, i64),
    observed_at: chrono::DateTime<chrono::FixedOffset>,
    time_zone: String,
    components: Vec<Component>,
    #[serde(serialize_with = "photo_source")]
    jpeg: Vec<u8>,
}

fn photo_source<S: serde::Serializer>(jpeg: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)))
}

pub(crate) struct PdfSelection {
    membership: (i64, i64, i32),
    weight: Option<trends::Display>,
    notes: Vec<(Uuid, i64)>,
    photos: Vec<(Uuid, i64)>,
}

impl PdfSelection {
    pub(crate) fn new(tenant: &TenantTransaction, report: &Report) -> Self {
        Self {
            membership: Self::membership(tenant),
            weight: report.weight_access(),
            notes: report.selected_notes(),
            photos: report.photos.iter().map(|photo| photo.revision).collect(),
        }
    }

    fn membership(tenant: &TenantTransaction) -> (i64, i64, i32) {
        (
            tenant.scope().household_id,
            tenant.membership().id,
            tenant.membership().permissions_version,
        )
    }

    pub(crate) async fn verify(
        &self,
        page: &BrowserPage,
        people: &[i64],
    ) -> Result<(), OperationError> {
        let tenant = &page.tenant;
        use sea_orm::sea_query::ExprTrait;
        let [person_id] = *people else {
            return Err(OperationError::Forbidden);
        };
        if Self::membership(tenant) != self.membership {
            return Err(OperationError::Forbidden);
        }
        let subject = access::person_queries::household_people(tenant.scope())
            .filter(person::Column::Id.eq(person_id));
        if self.weight.is_some() || !self.notes.is_empty() {
            let current = subject
                .clone()
                .one(tenant.transaction())
                .await?
                .ok_or(OperationError::Forbidden)?;
            require_weight_access(tenant, &current.portable_id, self.weight).await?;
            require_current_notes(tenant, &current.portable_id, &self.notes).await?;
        }
        let mut allowed = Expr::exists(
            subject
                .select_only()
                .column(person::Column::Id)
                .into_query(),
        )
        .and(store::photo::current(tenant, person_id, &self.photos)?);
        if !access::can_manage_household(tenant) {
            let today = Utc::now()
                .with_timezone(&household_zone(tenant).await?)
                .date_naive();
            allowed = allowed.and(adult(tenant, today)?);
        }
        page.finish_query(allowed).await
    }
}

pub(crate) async fn require_current_notes(
    tenant: &TenantTransaction,
    person: &str,
    revisions: &[(Uuid, i64)],
) -> Result<(), OperationError> {
    if revisions.is_empty() {
        return Ok(());
    }
    let current =
        store::current_note_revisions(tenant, person, revisions.iter().map(|(id, _)| *id)).await?;
    let current: HashMap<_, _> = current.into_iter().collect();
    if revisions
        .iter()
        .any(|(id, version)| current.get(id) != Some(version))
    {
        return Err(OperationError::Conflict {
            code: "measurement_report_stale_note".into(),
            details: json!({"report":["A selected note changed. Preview the report and select notes again."]}),
        });
    }
    Ok(())
}

pub(crate) async fn require_weight_access(
    tenant: &TenantTransaction,
    person: &str,
    required: Option<trends::Display>,
) -> Result<(), OperationError> {
    if let Some(required) = required {
        let current = trends::preferences::read(tenant, person).await?.display;
        if current == trends::Display::DirectionOnly
            || (current == trends::Display::AverageOnly
                && required == trends::Display::ReadingsAndAverage)
        {
            return Err(OperationError::Forbidden);
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Units {
    #[default]
    Entered,
    Metric,
    Imperial,
}

#[derive(Serialize)]
pub(crate) struct Bmi {
    value: String,
    weight_value: String,
    weight_unit: String,
    weight_day: NaiveDate,
    height_value: String,
    height_unit: String,
    height_day: NaiveDate,
}

impl Bmi {
    pub(crate) fn from_readings(value: bmi::Bmi, units: Units) -> Result<Self, OperationError> {
        let source = |reading: &Reading| {
            let (value, unit) = display_component(
                reading
                    .normalised_components
                    .first()
                    .ok_or_else(|| OperationError::unavailable("measurement_bmi_source"))?,
                units,
            )?;
            Ok::<_, OperationError>((value.to_string(), unit_label(&unit).to_owned()))
        };
        let (weight_value, weight_unit) = source(&value.weight)?;
        let (height_value, height_unit) = source(&value.height)?;
        Ok(Self {
            value: value.value.to_string(),
            weight_value,
            weight_unit,
            weight_day: value.weight.local_date,
            height_value,
            height_unit,
            height_day: value.height.local_date,
        })
    }
}

#[derive(Serialize)]
pub(crate) struct WeightAverage {
    pub(crate) period: trends::Period,
    pub(crate) points: Vec<trends::AveragePoint>,
    chart: Option<WeightChart>,
}

#[derive(Serialize)]
struct WeightChart {
    range: Range,
    minimum: String,
    maximum: String,
    points: Vec<Point>,
}

impl WeightAverage {
    pub(crate) fn new(
        period: trends::Period,
        points: Vec<trends::AveragePoint>,
    ) -> Result<Self, OperationError> {
        let values = points
            .iter()
            .filter_map(|point| point.average.as_ref().map(|value| (point, value)))
            .map(|(point, value)| {
                let date = match period {
                    trends::Period::Rolling => point.coverage.end_date,
                    trends::Period::CalendarWeek => point.coverage.start_date,
                };
                let value = value
                    .parse::<Decimal>()
                    .map_err(|_| OperationError::unavailable("measurement_report_average"))?;
                Ok((date, value))
            })
            .collect::<Result<Vec<_>, OperationError>>()?;
        let chart = if let (Some(first), Some(last), Some(minimum), Some(maximum)) = (
            points.first(),
            points.last(),
            values.iter().map(|sample| sample.1).min(),
            values.iter().map(|sample| sample.1).max(),
        ) {
            let range = Range {
                start: first.coverage.start_date,
                end: last.coverage.end_date,
            };
            Some(WeightChart {
                range,
                minimum: minimum.to_string(),
                maximum: maximum.to_string(),
                points: plot(&values, range, minimum, maximum),
            })
        } else {
            None
        };
        Ok(Self {
            period,
            points,
            chart,
        })
    }
}

#[derive(Serialize)]
pub(crate) struct Series {
    pub kind: Kind,
    pub count: usize,
    pub days: usize,
    pub readings: Vec<ReportReading>,
    pub measurements: Vec<Statistic>,
}

#[derive(Serialize)]
pub(crate) struct ReportReading {
    #[serde(flatten)]
    pub reading: Reading,
    pub has_note: bool,
    display_components: Vec<Component>,
}

#[derive(Serialize)]
pub(crate) struct Statistic {
    pub component: String,
    pub unit: String,
    #[serde(skip)]
    group: Group,
    #[serde(rename = "group")]
    group_label: String,
    pub minimum: String,
    pub maximum: String,
    pub average: String,
    pub latest: String,
    pub latest_day: NaiveDate,
    pub points: Vec<Point>,
}

#[derive(Serialize)]
pub(crate) struct Point {
    day: NaiveDate,
    value: String,
    x: i64,
    y: u32,
}

pub(crate) fn invalid() -> OperationError {
    OperationError::Validation {
        details: json!({"report":["Choose one person, a date range and at least one measurement type"]}),
    }
}

pub(crate) async fn series(
    tenant: &TenantTransaction,
    person: &str,
    kind: Kind,
    range: Range,
    notes: &HashMap<Uuid, i64>,
    units: Units,
) -> Result<Series, OperationError> {
    let mut query = HistoryQuery {
        kind,
        from: Some(range.start),
        until: Some(
            range
                .end
                .checked_add_days(Days::new(1))
                .ok_or_else(invalid)?,
        ),
        before: None,
        limit: 100,
    };
    let mut readings = Vec::new();
    loop {
        let mut page = store::list(tenant, person, &query).await?;
        let more = page.len() > query.limit as usize;
        page.truncate(query.limit as usize);
        for row in page {
            let mut reading = Reading::try_from(row)?;
            let has_note = reading.note.as_ref().is_some_and(|note| !note.is_empty());
            if notes.get(&reading.portable_id) != Some(&reading.version) {
                reading.note.take();
            }
            let display_components = display_reading(&reading, units)?;
            readings.push(ReportReading {
                reading,
                has_note,
                display_components,
            });
        }
        if !more {
            break;
        }
        if readings.len() >= 10_000 {
            return Err(OperationError::Validation {
                details: json!({"report":["Choose a shorter date range to include fewer readings"]}),
            });
        }
        query.before = readings
            .last()
            .map(|row| (row.reading.observed_at.naive_utc(), row.reading.portable_id));
    }
    let days = readings
        .iter()
        .map(|row| row.reading.local_date)
        .collect::<BTreeSet<_>>()
        .len();
    let measurements = statistics(kind, range, &readings, units)?;
    Ok(Series {
        kind,
        count: readings.len(),
        days,
        readings,
        measurements,
    })
}

type Samples = BTreeMap<(String, String, Group), Vec<(NaiveDate, Decimal)>>;

fn statistics(
    kind: Kind,
    range: Range,
    readings: &[ReportReading],
    units: Units,
) -> Result<Vec<Statistic>, OperationError> {
    let mut samples = Samples::new();
    for row in readings.iter().rev() {
        let group = group_for(kind, &row.reading);
        for component in &row.reading.normalised_components {
            let (value, unit) = display_component(component, units)?;
            samples
                .entry((component.code.clone(), unit, group.clone()))
                .or_default()
                .push((row.reading.local_date, value));
        }
    }
    samples
        .into_iter()
        .map(|((component, unit, group), samples)| {
            let latest = samples.last().ok_or_else(invalid)?;
            let minimum = samples
                .iter()
                .map(|sample| sample.1)
                .min()
                .ok_or_else(invalid)?;
            let maximum = samples
                .iter()
                .map(|sample| sample.1)
                .max()
                .ok_or_else(invalid)?;
            let total = samples
                .iter()
                .try_fold(Decimal::ZERO, |total, sample| total.checked_add(sample.1))
                .ok_or_else(|| OperationError::unavailable("measurement_report_sum"))?;
            let average = total / Decimal::from(samples.len() as u64);
            let points = plot(&samples, range, minimum, maximum);
            Ok(Statistic {
                component,
                unit: unit_label(&unit).to_owned(),
                group,
                group_label: String::new(),
                minimum: minimum.to_string(),
                maximum: maximum.to_string(),
                average: average.round_dp(4).normalize().to_string(),
                latest: latest.1.to_string(),
                latest_day: latest.0,
                points,
            })
        })
        .collect()
}

fn plot(
    samples: &[(NaiveDate, Decimal)],
    range: Range,
    minimum: Decimal,
    maximum: Decimal,
) -> Vec<Point> {
    let period = (range.end - range.start).num_days().max(1);
    let spread = maximum - minimum;
    samples
        .iter()
        .map(|(day, value)| Point {
            day: *day,
            value: value.to_string(),
            x: 15 + ((day.signed_duration_since(range.start).num_days() * 470) / period),
            y: if spread.is_zero() {
                72
            } else {
                130 - ((value - minimum) * Decimal::from(115) / spread)
                    .round()
                    .to_string()
                    .parse::<u32>()
                    .unwrap_or_default()
            },
        })
        .collect()
}

fn unit_label(unit: &str) -> &str {
    match unit {
        "[lb_av]" => "lb",
        "[stone_av]" => "st",
        "[ft_i]" => "ft",
        "[in_i]" => "in",
        "Cel" => "°C",
        "[degF]" => "°F",
        "mm[Hg]" => "mmHg",
        "/min" => "bpm",
        "1" => "/ 10",
        _ => unit,
    }
}

fn display_reading(reading: &Reading, units: Units) -> Result<Vec<Component>, OperationError> {
    if matches!(units, Units::Entered) {
        return Ok(reading
            .components
            .iter()
            .cloned()
            .map(|mut component| {
                component.unit = unit_label(&component.unit).to_owned();
                component
            })
            .collect());
    }
    reading
        .normalised_components
        .iter()
        .map(|component| {
            let (value, unit) = display_component(component, units)?;
            Ok(Component {
                code: component.code.clone(),
                value: value.to_string(),
                unit: unit_label(&unit).to_owned(),
            })
        })
        .collect()
}

fn display_component(
    component: &Component,
    units: Units,
) -> Result<(Decimal, String), OperationError> {
    let value = component
        .value
        .parse::<Decimal>()
        .map_err(|_| OperationError::unavailable("measurement_report_decimal"))?;
    if let Units::Imperial = units {
        let (value, unit) = match component.unit.as_str() {
            "kg" => (value / Decimal::new(45_359_237, 8), "[lb_av]"),
            "cm" => (value / Decimal::new(254, 2), "[in_i]"),
            "Cel" => (value * Decimal::new(18, 1) + Decimal::from(32), "[degF]"),
            "mmol/L" => (value * Decimal::new(180_156, 4), "mg/dL"),
            _ => return Ok((value, component.unit.clone())),
        };
        return Ok((value.round_dp(3).normalize(), unit.into()));
    }
    Ok((value, component.unit.clone()))
}

#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
enum Group {
    None,
    Activity(Option<&'static str>),
    Meal(Option<&'static str>),
    Location(Option<String>, Option<&'static str>),
}

impl Group {
    fn label(&self, labels: &serde_json::Value) -> String {
        let unspecified = labels["unspecified"].as_str().unwrap_or_default();
        let translated = |family: &str, value: Option<&str>| {
            value.map_or_else(
                || unspecified.to_owned(),
                |value| labels[family][value].as_str().unwrap_or(value).to_owned(),
            )
        };
        match self {
            Self::None => String::new(),
            Self::Activity(value) => translated("activities", *value),
            Self::Meal(value) => translated("meal_contexts", *value),
            Self::Location(location, side) => {
                let location = translated("locations", location.as_deref());
                match side {
                    Some(side) => format!("{location} · {}", translated("arms", Some(side))),
                    None => location,
                }
            }
        }
    }
}

fn group_for(kind: Kind, reading: &Reading) -> Group {
    let context = reading.context.as_ref();
    match kind {
        Kind::Pulse => {
            Group::Activity(
                context
                    .and_then(|context| context.activity)
                    .map(|value| match value {
                        Activity::Resting => "resting",
                        Activity::Standing => "standing",
                        Activity::Exercising => "exercising",
                    }),
            )
        }
        Kind::BloodGlucose => Group::Meal(context.and_then(|context| context.meal_context).map(
            |value| match value {
                MealContext::Fasting => "fasting",
                MealContext::BeforeMeal => "before_meal",
                MealContext::AfterMeal => "after_meal",
            },
        )),
        Kind::Pain | Kind::BodyMeasurement => Group::Location(
            context.and_then(|context| context.body_location.clone()),
            context
                .and_then(|context| context.side)
                .map(|side| match side {
                    Arm::Left => "left",
                    Arm::Right => "right",
                }),
        ),
        _ => Group::None,
    }
}

fn cell(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn text_cell(value: &str) -> String {
    if value
        .trim_start_matches(' ')
        .starts_with(['=', '+', '-', '@', '\t', '\r', '\n'])
    {
        cell(&format!("'{value}"))
    } else {
        cell(value)
    }
}

fn components_csv(
    fields: &mut Vec<String>,
    components: &[crate::models::care::measurements::Component],
) {
    for position in 0..3 {
        if let Some(component) = components.get(position) {
            fields.extend([
                cell(&component.code),
                cell(&component.value),
                cell(&component.unit),
            ]);
        } else {
            fields.extend([cell(""), cell(""), cell("")]);
        }
    }
}

fn csv(series: &Series) -> Result<String, OperationError> {
    let mut csv = String::from(
        "reading_id,person_id,kind,observed_at,local_date,offset,time_zone,entered_1_code,entered_1_value,entered_1_unit,entered_2_code,entered_2_value,entered_2_unit,entered_3_code,entered_3_value,entered_3_unit,normalised_1_code,normalised_1_value,normalised_1_unit,normalised_2_code,normalised_2_value,normalised_2_unit,normalised_3_code,normalised_3_value,normalised_3_unit,context,source,created_by,created_at,updated_by,updated_at,note\r\n",
    );
    for row in &series.readings {
        let reading = &row.reading;
        let mut fields = vec![
            cell(&reading.portable_id.to_string()),
            cell(&reading.person_id),
            cell(reading.kind.as_str()),
            cell(&reading.observed_at.to_rfc3339()),
            cell(&reading.local_date.to_string()),
            cell(&reading.observed_at.offset().to_string()),
            cell(&reading.time_zone),
        ];
        components_csv(&mut fields, &reading.components);
        components_csv(&mut fields, &reading.normalised_components);
        let context = serde_json::to_string(&reading.context)
            .map_err(|_| OperationError::unavailable("measurement_csv_encode"))?;
        fields.extend([
            cell(&context),
            cell(reading.source),
            text_cell(&reading.created_by),
            cell(&reading.created_at.to_rfc3339()),
            text_cell(&reading.updated_by),
            cell(&reading.updated_at.to_rfc3339()),
            text_cell(reading.note.as_deref().unwrap_or_default()),
        ]);
        csv.push_str(&fields.join(","));
        csv.push_str("\r\n");
    }
    Ok(csv)
}

pub(crate) fn export(
    report: &Report,
) -> Result<(&'static str, &'static str, Vec<u8>), OperationError> {
    if let [series] = report.series.as_slice() {
        return Ok((
            "text/csv; charset=utf-8",
            "measurements.csv",
            csv(series)?.into_bytes(),
        ));
    }
    let failed = || OperationError::unavailable("measurement_zip_encode");
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for series in &report.series {
        archive
            .start_file(
                format!("{}.csv", series.kind.as_str()),
                zip::write::SimpleFileOptions::default(),
            )
            .map_err(|_| failed())?;
        archive
            .write_all(csv(series)?.as_bytes())
            .map_err(|_| failed())?;
    }
    Ok((
        "application/zip",
        "measurements.zip",
        archive.finish().map_err(|_| failed())?.into_inner(),
    ))
}
