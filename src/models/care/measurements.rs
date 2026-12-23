pub(crate) mod bmi;
pub(crate) mod browser;
mod catalogue;
pub(crate) mod store;
pub(crate) mod trends;
mod vitals;

pub(crate) use vitals::{Activity, Arm, Context, MealContext, Posture, Site, Vitals};

pub(crate) const VITAL_MEASUREMENT_RECORD_TYPE: &str = "VitalMeasurement";

use crate::models::errors::OperationError;
use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, Offset, Utc};
use chrono_tz::Tz;
use sea_orm::prelude::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use store::measurement::Model;
use uuid::Uuid;

pub(crate) fn invalid() -> OperationError {
    OperationError::Validation {
        details: json!({"measurement":["Invalid measurement, date, time zone or unit"]}),
    }
}

pub(crate) fn note_revision(value: &str) -> Option<(Uuid, i64)> {
    let (id, version) = value.split_once(':')?;
    let (id, version) = (Uuid::parse_str(id).ok()?, version.parse::<i64>().ok()?);
    (version > 0).then_some((id, version))
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    #[default]
    BodyWeight,
    Temperature,
    BloodPressure,
    Height,
    Pulse,
    OxygenSaturation,
    BloodGlucose,
    Pain,
    BodyMeasurement,
}

impl Kind {
    pub(crate) const ALL: [Self; 9] = [
        Self::BodyWeight,
        Self::Height,
        Self::Temperature,
        Self::BloodPressure,
        Self::Pulse,
        Self::OxygenSaturation,
        Self::BloodGlucose,
        Self::Pain,
        Self::BodyMeasurement,
    ];

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::BodyWeight => "body_weight",
            Self::Temperature => "temperature",
            Self::BloodPressure => "blood_pressure",
            Self::Height => "height",
            Self::Pulse => "pulse",
            Self::OxygenSaturation => "oxygen_saturation",
            Self::BloodGlucose => "blood_glucose",
            Self::Pain => "pain",
            Self::BodyMeasurement => "body_measurement",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Unit {
    Kg,
    Pound,
}
impl Unit {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Kg => "kg",
            Self::Pound => "[lb_av]",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Component {
    pub code: String,
    pub value: String,
    pub unit: String,
}

impl Component {
    fn new(code: &str, value: Decimal, unit: &str) -> Self {
        Self {
            code: code.into(),
            value: value.to_string(),
            unit: unit.into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Attributes {
    pub person_id: String,
    #[serde(flatten)]
    pub observation: Correction,
}
impl Attributes {
    pub(crate) fn validate(self) -> Result<(String, Input), OperationError> {
        if self.person_id.is_empty() {
            return Err(invalid());
        }
        Ok((self.person_id, self.observation.validate()?))
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Correction {
    pub kind: Kind,
    pub observed_at: String,
    pub time_zone: String,
    pub components: Vec<Component>,
    pub context: Option<Context>,
    pub note: Option<String>,
}

#[derive(Debug)]
pub(crate) struct Input {
    pub observed_at: DateTime<FixedOffset>,
    pub time_zone: Tz,
    pub payload: Payload,
    pub note: Option<String>,
}

#[derive(Debug)]
pub(crate) enum Payload {
    Weight {
        value: Decimal,
        unit: Unit,
        kg: Decimal,
        compound: Option<Vitals>,
    },
    Vitals(Vitals),
}

impl Payload {
    pub(super) fn kind(&self) -> Kind {
        match self {
            Self::Weight { .. } => Kind::BodyWeight,
            Self::Vitals(vitals) => vitals.kind(),
        }
    }

    fn weight(components: &[Component]) -> Result<Self, OperationError> {
        if let [stones, pounds] = components
            && (stones.code.as_str(), stones.unit.as_str()) == ("mass", "[stone_av]")
            && (pounds.code.as_str(), pounds.unit.as_str()) == ("pounds", "[lb_av]")
        {
            let (stones, pounds, value) = catalogue::compound(stones, pounds, 14)?;
            let value = decimal(&value.normalize().to_string(), false)?;
            let kg = value
                .checked_mul(Decimal::new(45359237, 8))
                .ok_or_else(invalid)?;
            return Ok(Self::Weight {
                value,
                unit: Unit::Pound,
                kg,
                compound: Some(Vitals::WeightImperial { stones, pounds }),
            });
        }
        let [mass] = components else {
            return Err(invalid());
        };
        if mass.code != "mass" {
            return Err(invalid());
        }
        let value = decimal(&mass.value, false)?;
        let (unit, kg) = match mass.unit.as_str() {
            "kg" => (Unit::Kg, value),
            "[lb_av]" => (
                Unit::Pound,
                value
                    .checked_mul(Decimal::new(45359237, 8))
                    .ok_or_else(invalid)?,
            ),
            _ => return Err(invalid()),
        };
        Ok(Self::Weight {
            value,
            unit,
            kg,
            compound: None,
        })
    }
}

fn decimal(raw: &str, signed: bool) -> Result<Decimal, OperationError> {
    let digits = if signed {
        raw.strip_prefix('-').unwrap_or(raw)
    } else {
        raw
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    if whole.is_empty()
        || fraction.is_empty()
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
        || fraction.len() > 8
        || whole.len()
            + digits
                .split_once('.')
                .map_or(0, |(_, fraction)| fraction.len())
            > 16
    {
        return Err(invalid());
    }
    let value = Decimal::from_str_exact(raw).map_err(|_| invalid())?;
    if !signed && value <= Decimal::ZERO {
        return Err(invalid());
    }
    Ok(value)
}

impl Correction {
    pub(crate) fn validate(self) -> Result<Input, OperationError> {
        let payload = match self.kind {
            Kind::BodyWeight if self.context.is_none() => Payload::weight(&self.components)?,
            Kind::BodyWeight => return Err(invalid()),
            Kind::Temperature => Payload::Vitals(Vitals::temperature(
                &self.components,
                self.context.unwrap_or_default(),
            )?),
            Kind::BloodPressure => Payload::Vitals(Vitals::blood_pressure(
                &self.components,
                self.context.unwrap_or_default(),
            )?),
            kind => Payload::Vitals(catalogue::validate(
                kind,
                &self.components,
                self.context.unwrap_or_default(),
            )?),
        };
        let observed_at = DateTime::parse_from_rfc3339(&self.observed_at).map_err(|_| invalid())?;
        let time_zone = self.time_zone.parse::<Tz>().map_err(|_| invalid())?;
        if observed_at.with_timezone(&time_zone).offset().fix() != *observed_at.offset()
            || !observed_at.timestamp_subsec_nanos().is_multiple_of(1000)
            || observed_at.timestamp_subsec_nanos() >= 1_000_000_000
            || (self.kind != Kind::BodyWeight
                && observed_at.date_naive() > Utc::now().with_timezone(&time_zone).date_naive())
            || self
                .note
                .as_ref()
                .is_some_and(|note| note.chars().count() > 1000 || note.contains('\0'))
        {
            return Err(invalid());
        }
        Ok(Input {
            observed_at,
            time_zone,
            payload,
            note: self.note,
        })
    }
}

pub(crate) fn etag(id: Uuid, version: i64) -> String {
    format!("\"{id}:{version}\"")
}

pub(crate) fn parse_etag(id: Uuid, tag: &str) -> Result<i64, OperationError> {
    tag.strip_prefix(&format!("\"{id}:"))
        .and_then(|v| v.strip_suffix('"'))
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v > 0 && etag(id, *v) == tag)
        .ok_or_else(|| OperationError::Conflict {
            code: "stale_version".into(),
            details: json!({}),
        })
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Reading {
    pub portable_id: Uuid,
    pub person_id: String,
    pub kind: Kind,
    pub observed_at: DateTime<FixedOffset>,
    pub time_zone: String,
    pub local_date: NaiveDate,
    pub components: Vec<Component>,
    pub normalised_components: Vec<Component>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<Context>,
    pub note: Option<String>,
    pub source: &'static str,
    pub version: i64,
    pub etag: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub created_by: String,
    pub updated_by: String,
}

impl TryFrom<Model> for Reading {
    type Error = OperationError;

    fn try_from(row: Model) -> Result<Self, OperationError> {
        Self::from_row(row, true)
    }
}

impl Reading {
    pub(crate) fn from_row(row: Model, catalogue: bool) -> Result<Self, OperationError> {
        let bad_row = || OperationError::unavailable("measurement_observation");
        let offset = row
            .offset_seconds
            .and_then(FixedOffset::east_opt)
            .ok_or_else(bad_row)?;
        let observed_at = row
            .observed_at
            .ok_or_else(bad_row)?
            .and_utc()
            .with_timezone(&offset);
        let (kind, components, normalised_components, context) = if let Some(vitals) = row.vitals
            && (catalogue || vitals.kind() != Kind::BodyWeight)
        {
            let (components, normalised, context) = vitals.components();
            let kind = vitals.kind();
            (
                kind,
                components,
                normalised,
                (kind != Kind::BodyWeight).then_some(context),
            )
        } else {
            let value = row.value.ok_or_else(bad_row)?;
            let unit = row.unit.ok_or_else(bad_row)?;
            let kg = row.kg.ok_or_else(bad_row)?;
            (
                Kind::BodyWeight,
                vec![Component::new("mass", value, &unit)],
                vec![Component::new("mass", kg.normalize(), "kg")],
                None,
            )
        };
        Ok(Self {
            portable_id: row.id,
            person_id: row.person_portable_id,
            kind,
            observed_at,
            time_zone: row.time_zone.ok_or_else(bad_row)?,
            local_date: row.local_date.ok_or_else(bad_row)?,
            components,
            normalised_components,
            context,
            note: row.note,
            source: "manual",
            version: row.version,
            etag: etag(row.id, row.version),
            created_at: row.created_at.and_utc(),
            updated_at: row.updated_at.and_utc(),
            created_by: row.created_by,
            updated_by: row.updated_by,
        })
    }
}

#[derive(Default, Deserialize)]
pub(crate) struct Filters {
    pub from: Option<NaiveDate>,
    pub until: Option<NaiveDate>,
    pub kind: Option<Kind>,
    pub limit: Option<u64>,
    pub cursor: Option<String>,
}

pub(crate) struct HistoryQuery {
    pub kind: Kind,
    pub from: Option<NaiveDate>,
    pub until: Option<NaiveDate>,
    pub before: Option<(NaiveDateTime, Uuid)>,
    pub limit: u64,
}

impl HistoryQuery {
    fn prefix(&self, scope: &str) -> String {
        let scope = if self.kind == Kind::BodyWeight {
            scope.to_owned()
        } else {
            format!("{scope}/{}", self.kind.as_str())
        };
        hex::encode(Sha256::digest(format!(
            "{scope}/{:?}/{:?}",
            self.from, self.until
        )))
    }
}

impl Filters {
    pub(crate) fn query(&self, scope: &str) -> Result<HistoryQuery, OperationError> {
        let mut query = HistoryQuery {
            kind: self.kind.unwrap_or_default(),
            from: self.from,
            until: self.until,
            before: None,
            limit: self.limit.unwrap_or(20),
        };
        if matches!((self.from,self.until),(Some(a),Some(b)) if a>=b)
            || !(1..=100).contains(&query.limit)
        {
            return Err(invalid());
        }
        if let Some(cursor) = self.cursor.as_deref().filter(|v| !v.is_empty()) {
            let bytes = hex::decode(cursor).map_err(|_| invalid())?;
            let text = std::str::from_utf8(&bytes).map_err(|_| invalid())?;
            let mut parts = text.split('/');
            if parts.next() != Some(query.prefix(scope).as_str()) {
                return Err(invalid());
            }
            let micros = parts
                .next()
                .and_then(|v| v.parse().ok())
                .and_then(DateTime::from_timestamp_micros)
                .ok_or_else(invalid)?;
            let id = parts
                .next()
                .and_then(|v| Uuid::parse_str(v).ok())
                .ok_or_else(invalid)?;
            if parts.next().is_some() {
                return Err(invalid());
            }
            query.before = Some((micros.naive_utc(), id));
        }
        Ok(query)
    }
}

#[derive(Serialize)]
pub(crate) struct History {
    pub data: Vec<Reading>,
    pub next_cursor: Option<String>,
}

pub(crate) fn history(
    rows: Vec<Model>,
    query: &HistoryQuery,
    scope: &str,
) -> Result<History, OperationError> {
    history_projected(rows, query, scope, true)
}

pub(crate) fn history_projected(
    mut rows: Vec<Model>,
    query: &HistoryQuery,
    scope: &str,
    catalogue: bool,
) -> Result<History, OperationError> {
    let more = rows.len() > query.limit as usize;
    rows.truncate(query.limit as usize);
    let data = rows
        .into_iter()
        .map(|row| Reading::from_row(row, catalogue))
        .collect::<Result<Vec<_>, _>>()?;
    let next_cursor = data.last().filter(|_| more).map(|reading| {
        hex::encode(format!(
            "{}/{}/{}",
            query.prefix(scope),
            reading.observed_at.timestamp_micros(),
            reading.portable_id,
        ))
    });
    Ok(History { data, next_cursor })
}

pub(crate) fn scope(tenant: &crate::models::access::TenantTransaction, person: &str) -> String {
    format!(
        "household:{}:{}:{person}",
        tenant.scope().actor.account_id,
        tenant.scope().household_id
    )
}
