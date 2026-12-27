use super::*;
use chrono::{Days, Months, NaiveDate};
use sea_orm::prelude::Decimal;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Range {
    Week,
    Month,
    Quarter,
    Year,
    Custom,
}

impl HistoryPage {
    pub(super) async fn dates(
        &self,
        page: &Page,
    ) -> DomainResult<(Option<NaiveDate>, Option<NaiveDate>), OperationError> {
        let Some(range) = self.range else {
            return Ok((None, None));
        };
        let today = Utc::now()
            .with_timezone(&household_zone(page.tenant()).await?)
            .date_naive();
        let dates = match range {
            Range::Week => (Some(today - Days::new(6)), Some(today)),
            Range::Month => (Some(today - Days::new(29)), Some(today)),
            Range::Quarter => (Some(today - Days::new(89)), Some(today)),
            Range::Year => (today.checked_sub_months(Months::new(12)), Some(today)),
            Range::Custom => (self.from, self.through),
        };
        if dates.0.is_none() || dates.1.is_none_or(|end| end > today) || dates.0 > dates.1 {
            return Err(weight::invalid());
        }
        Ok(dates)
    }

    pub(super) fn links(&self, from: Option<NaiveDate>, through: Option<NaiveDate>) -> Value {
        let range = self.range.map_or("", |range| match range {
            Range::Week => "week",
            Range::Month => "month",
            Range::Quarter => "quarter",
            Range::Year => "year",
            Range::Custom => "custom",
        });
        json!({"range": range, "from":from, "through":through})
    }
}

pub(super) fn label(kind: Kind, history: bool, labels: &Value) -> &Value {
    if kind == Kind::BodyWeight {
        return &labels["weight"][if history { "history" } else { "weight" }];
    }
    let key = if history {
        format!("{}_history", kind.as_str())
    } else {
        kind.as_str().to_owned()
    };
    &labels["measurements"][key]
}

#[derive(Serialize)]
pub(super) struct Choice<'a> {
    kind: Kind,
    label: &'a Value,
}

pub(super) fn kinds(labels: &Value) -> Vec<Choice<'_>> {
    Kind::ALL
        .into_iter()
        .map(|kind| Choice {
            kind,
            label: label(kind, false, labels),
        })
        .collect()
}

pub(super) fn scalar(
    kind: Kind,
    fields: &Draft,
    value: String,
) -> (Vec<Component>, Option<Context>) {
    let mut context = Context::default();
    let (code, unit) = match kind {
        Kind::Pulse => {
            context.activity = fields.activity;
            ("pulse", "/min")
        }
        Kind::OxygenSaturation => ("oxygen_saturation", "%"),
        Kind::BloodGlucose => {
            context.meal_context = fields.meal_context;
            ("blood_glucose", fields.unit.as_str())
        }
        Kind::Pain | Kind::BodyMeasurement => {
            context.body_location = (!fields.body_location.trim().is_empty())
                .then(|| fields.body_location.trim().into());
            if kind == Kind::Pain {
                ("pain", "1")
            } else {
                context.side = fields.side;
                ("circumference", fields.unit.as_str())
            }
        }
        Kind::BodyWeight | Kind::Height | Kind::Temperature | Kind::BloodPressure => {
            return (Vec::new(), None);
        }
    };
    (
        vec![Component {
            code: code.into(),
            value,
            unit: unit.into(),
        }],
        Some(context),
    )
}

fn unit_name(unit: &str) -> Option<&'static str> {
    Some(match unit {
        "kg" => "kg",
        "[lb_av]" => "lb",
        "[stone_av]" => "st",
        "[ft_i]" => "ft",
        "[in_i]" => "in",
        "cm" => "cm",
        "Cel" => "°C",
        "[degF]" => "°F",
        "mm[Hg]" => "mmHg",
        "/min" => "bpm",
        "%" => "%",
        "1" => "/ 10",
        "mmol/L" => "mmol/L",
        "mg/dL" => "mg/dL",
        _ => return None,
    })
}

pub(super) fn display(
    reading: &Reading,
) -> DomainResult<(String, &'static str, Option<String>), OperationError> {
    match (reading.kind, reading.components.as_slice()) {
        (Kind::BloodPressure, [systolic, diastolic, rest @ ..]) => Ok((
            format!("{}/{}", systolic.value, diastolic.value),
            "mmHg",
            rest.first().map(|component| component.value.clone()),
        )),
        (Kind::BodyWeight | Kind::Height, [major, minor]) => Ok((
            format!(
                "{} {} {}",
                major.value,
                unit_name(&major.unit).ok_or_else(weight::invalid)?,
                minor.value
            ),
            unit_name(&minor.unit).ok_or_else(weight::invalid)?,
            None,
        )),
        (_, [part]) => Ok((
            part.value.clone(),
            unit_name(&part.unit).ok_or_else(weight::invalid)?,
            None,
        )),
        _ => Err(weight::invalid()),
    }
}

fn choice<T: Serialize>(labels: &Value, group: &str, selection: Option<T>) -> Option<String> {
    let selection = json!(selection);
    labels["measurements"][group][selection.as_str()?]
        .as_str()
        .map(ToOwned::to_owned)
}

pub(super) fn details(context: Option<&Context>, labels: &Value) -> String {
    let Some(context) = context else {
        return String::new();
    };
    [
        choice(labels, "sites", context.site),
        choice(labels, "arms", context.arm),
        choice(labels, "postures", context.posture),
        choice(labels, "activities", context.activity),
        choice(labels, "meal_contexts", context.meal_context),
        context.body_location.as_deref().map(|raw| {
            labels["measurements"]["locations"][raw]
                .as_str()
                .unwrap_or(raw)
                .to_owned()
        }),
        choice(labels, "arms", context.side),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

#[derive(Serialize)]
pub(super) struct Chart {
    key: String,
    unit: &'static str,
    low: String,
    high: String,
    from: String,
    through: String,
    points: Vec<Point>,
}

#[derive(Serialize)]
pub(in crate::controllers::people) struct HealthTile<'a> {
    key: &'static str,
    title: &'a Value,
    latest: Option<(String, &'static str)>,
    charts: Vec<Chart>,
}

#[derive(Serialize)]
pub(in crate::controllers::people) struct DashboardReadings<'a> {
    tiles: Vec<HealthTile<'a>>,
    summary: Vec<SummaryReading<'a>>,
}

#[derive(Serialize)]
struct SummaryReading<'a> {
    key: &'static str,
    title: &'a Value,
    value: String,
    unit: &'static str,
}

fn tile_key(kind: Kind) -> &'static str {
    if kind == Kind::BodyWeight {
        "weight"
    } else {
        kind.as_str()
    }
}

fn tile_value(reading: &Reading) -> DomainResult<(String, &'static str), OperationError> {
    let (value, unit, _) = display(reading)?;
    let value = if reading.kind == Kind::BodyWeight && reading.components.len() == 1 {
        display_weight(&value)
    } else {
        value
    };
    Ok((value, unit))
}

pub(in crate::controllers::people) fn health_tiles(
    readings: Vec<Reading>,
    zone: Tz,
    labels: &Value,
) -> DomainResult<DashboardReadings<'_>, OperationError> {
    let mut summary = Vec::new();
    let mut by_kind = HashMap::<_, Vec<Reading>>::new();
    for mut reading in readings {
        if !by_kind.contains_key(reading.kind.as_str()) {
            let (value, unit) = tile_value(&reading)?;
            summary.push(SummaryReading {
                key: tile_key(reading.kind),
                title: label(reading.kind, false, labels),
                value,
                unit,
            });
        }
        reading.local_date = reading.observed_at.with_timezone(&zone).date_naive();
        by_kind
            .entry(reading.kind.as_str())
            .or_default()
            .push(reading);
    }
    if let Some(index) = summary.iter().position(|sample| sample.key == "weight")
        && index >= 2
    {
        summary[1..=index].rotate_right(1);
    }
    let mut tiles = Vec::new();
    for kind in Kind::ALL {
        let mut group = by_kind.remove(kind.as_str()).unwrap_or_default();
        let latest = group.first().map(tile_value).transpose()?;
        if let Some(latest) = group.first() {
            let context = latest.context.clone();
            group.retain(|reading| reading.context == context);
        }
        let mut plots: Vec<_> = charts(&group, None, None, labels)
            .into_iter()
            .filter(|chart| kind != Kind::BloodPressure || chart.unit == "mmHg")
            .filter(|chart| chart.points.len() > 1 && chart.from != chart.through)
            .collect();
        if kind == Kind::BloodPressure {
            let systolic = labels["measurements"]["systolic"]
                .as_str()
                .unwrap_or_default();
            plots.sort_by_key(|chart| !chart.key.ends_with(systolic));
        }
        tiles.push(HealthTile {
            key: tile_key(kind),
            title: label(kind, false, labels),
            latest,
            charts: plots,
        });
    }
    Ok(DashboardReadings { tiles, summary })
}

#[derive(Serialize)]
struct Point {
    x: i64,
    y: u32,
    label: String,
}

pub(super) fn charts(
    readings: &[Reading],
    from: Option<NaiveDate>,
    through: Option<NaiveDate>,
    labels: &Value,
) -> Vec<Chart> {
    type Sample = (NaiveDate, Decimal);
    let mut groups: BTreeMap<(String, &'static str), Vec<Sample>> = BTreeMap::new();
    for reading in readings {
        let detail = details(reading.context.as_ref(), labels);
        for component in &reading.normalised_components {
            if let (Ok(value), Some(unit)) = (component.value.parse(), unit_name(&component.unit)) {
                let series = if reading.kind == Kind::BloodPressure {
                    let name = labels["measurements"][&component.code]
                        .as_str()
                        .unwrap_or_default();
                    if detail.is_empty() {
                        name.to_owned()
                    } else {
                        format!("{detail} · {name}")
                    }
                } else {
                    detail.clone()
                };
                groups
                    .entry((series, unit))
                    .or_default()
                    .push((reading.local_date, value));
            }
        }
    }
    groups
        .into_iter()
        .filter_map(|((key, unit), samples)| {
            let first = from.or_else(|| samples.iter().map(|(date, _)| *date).min())?;
            let last = through.or_else(|| samples.iter().map(|(date, _)| *date).max())?;
            let low = samples.iter().map(|(_, value)| *value).min()?;
            let high = samples.iter().map(|(_, value)| *value).max()?;
            let step = if high - low >= Decimal::from(10) {
                Decimal::ONE
            } else {
                Decimal::new(1, 1)
            };
            let mut floor = (low / step).floor() * step;
            let mut ceiling = (high / step).ceil() * step;
            if floor == ceiling {
                floor -= step;
                ceiling += step;
            }
            let duration = (last - first).num_days();
            let points = samples
                .into_iter()
                .map(|(date, value)| Point {
                    x: if duration == 0 {
                        310
                    } else {
                        16 + (date - first).num_days() * 588 / duration
                    },
                    y: 18
                        + u32::try_from(
                            ((ceiling - value) / (ceiling - floor) * Decimal::from(112)).round(),
                        )
                        .unwrap_or_default(),
                    label: format!(
                        "{} · {} {unit}",
                        crate::views::local_date(date, labels),
                        value.normalize()
                    ),
                })
                .collect();
            Some(Chart {
                key,
                unit,
                low: floor.normalize().to_string(),
                high: ceiling.normalize().to_string(),
                from: crate::views::local_date(first, labels),
                through: crate::views::local_date(last, labels),
                points,
            })
        })
        .collect()
}

#[derive(Serialize)]
struct Latest<'a> {
    kind: Kind,
    label: &'a Value,
    date: Option<String>,
    value: Option<String>,
}

pub(super) async fn overview(
    page: &Page,
    query: &HistoryPage,
    data: &mut Value,
) -> DomainResult<(), OperationError> {
    let latest = query.latest;
    let labels = &data["labels"];
    let mut rows = Vec::with_capacity(Kind::ALL.len());
    let Admission::Read(read, _) = &page.admission else {
        return Err(OperationError::Unavailable);
    };
    let choices = read.choices;
    let mut readings = read
        .latest()
        .await?
        .into_iter()
        .map(|row| (row.kind.clone(), row))
        .collect::<HashMap<_, _>>();
    let show_weight = latest && choices.display == weight::trends::Display::ReadingsAndAverage;
    for kind in Kind::ALL {
        let reading = readings
            .remove(kind.as_str())
            .map(Reading::try_from)
            .transpose()?;
        let ordering = reading.as_ref().map(|value| value.observed_at);
        let preview = reading
            .as_ref()
            .filter(|_| latest && (kind != Kind::BodyWeight || show_weight));
        let value = preview
            .map(display)
            .transpose()?
            .map(|(value, unit, _)| format!("{value} {unit}"));
        let date = preview.map(|value| crate::views::local_date(value.local_date, labels));
        rows.push((
            ordering,
            Latest {
                kind,
                label: label(kind, false, labels),
                date,
                value,
            },
        ));
    }
    rows.sort_by_key(|(observed, _)| std::cmp::Reverse(*observed));
    let bmi = if query.bmi {
        bmi(page, labels).await?
    } else {
        None
    };
    let catalogue = json!(
        rows.into_iter()
            .map(|(_, choice)| choice)
            .collect::<Vec<_>>()
    );
    data["latest"] = json!(latest);
    data["bmi_selected"] = json!(query.bmi);
    data["bmi"] = json!(bmi);
    data["catalogue"] = catalogue;
    Ok(())
}

#[derive(Serialize)]
struct Bmi {
    value: String,
    height: String,
    mass: String,
}

async fn bmi(page: &Page, labels: &Value) -> DomainResult<Option<Bmi>, OperationError> {
    let Some(result) = weight::bmi::latest(
        page.tenant(),
        &page.person.portable_id,
        page.person
            .date_of_birth
            .as_deref()
            .and_then(|birth| birth.parse().ok()),
    )
    .await?
    else {
        return Ok(None);
    };
    let description = |reading: &Reading| -> DomainResult<String, OperationError> {
        let (value, unit, _) = display(reading)?;
        Ok(format!(
            "{value} {unit} · {}",
            crate::views::local_date(reading.local_date, labels)
        ))
    };
    Ok(Some(Bmi {
        value: result.value.to_string(),
        height: description(&result.height)?,
        mass: description(&result.weight)?,
    }))
}

#[derive(Serialize)]
pub(super) struct WeightCheck {
    entered: String,
}

pub(super) async fn weight_check(
    page: &Page,
    fields: &Draft,
    input: &weight::Input,
) -> DomainResult<Option<WeightCheck>, OperationError> {
    if !fields.standalone {
        return Ok(None);
    }
    let weight::Payload::Weight { kg, .. } = &input.payload else {
        return Ok(None);
    };
    let first = input
        .observed_at
        .date_naive()
        .checked_sub_months(Months::new(1));
    let scope = weight::scope(page.tenant(), &page.person.portable_id);
    let mut query = Filters {
        kind: Some(Kind::BodyWeight),
        from: first,
        until: input.observed_at.date_naive().succ_opt(),
        limit: Some(1),
        ..Default::default()
    }
    .query(&scope)?;
    query.before = Some((input.observed_at.naive_utc(), Uuid::nil()));
    let rows = store::list(page.tenant(), &page.person.portable_id, &query).await?;
    let Some(previous) = rows.into_iter().next() else {
        return Ok(None);
    };
    if previous
        .kg
        .is_none_or(|prior| (*kg - prior).abs() < prior / Decimal::from(10))
    {
        return Ok(None);
    }
    let entered = if fields.unit == "[stone_av]" {
        format!("{} st {} lb", fields.value.trim(), fields.secondary.trim())
    } else {
        format!(
            "{} {}",
            fields.value.trim(),
            unit_name(&fields.unit).ok_or_else(weight::invalid)?
        )
    };
    Ok(Some(WeightCheck { entered }))
}

#[derive(Serialize)]
pub(super) struct ChartRange {
    pub(super) charts: Vec<Chart>,
    pub(super) dense: bool,
}

pub(super) async fn chart_range(
    page: &Page,
    kind: Kind,
    dates: Option<(NaiveDate, NaiveDate)>,
    labels: &Value,
) -> DomainResult<ChartRange, OperationError> {
    const LIMIT: u64 = 1_000;
    let (from, through) = if let Some(dates) = dates {
        dates
    } else {
        let today = Utc::now()
            .with_timezone(&household_zone(page.tenant()).await?)
            .date_naive();
        (today - Days::new(29), today)
    };
    let scope = weight::scope(page.tenant(), &page.person.portable_id);
    let query = weight::HistoryQuery {
        kind,
        from: Some(from),
        until: through.succ_opt(),
        before: None,
        limit: LIMIT,
    };
    let rows = match &page.admission {
        Admission::Read(read, _) => read.chart(&query).await?,
        Admission::Write(_) => store::list(page.tenant(), &page.person.portable_id, &query).await?,
    };
    let history = weight::history(rows, &query, &scope)?;
    let dense = history.next_cursor.is_some();
    Ok(ChartRange {
        charts: if dense {
            Vec::new()
        } else {
            charts(&history.data, Some(from), Some(through), labels)
        },
        dense,
    })
}
