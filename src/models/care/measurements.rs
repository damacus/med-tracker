pub(crate) mod store;
pub(crate) mod trends;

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
        details: json!({"measurement":["Invalid weight, date, time zone or unit"]}),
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

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Attributes {
    pub person_id: String,
    #[serde(flatten)]
    pub observation: Correction,
}
impl Attributes {
    pub(crate) fn validate(self) -> Result<(String, WeightInput), OperationError> {
        if self.person_id.is_empty() {
            return Err(invalid());
        }
        Ok((self.person_id, self.observation.validate()?))
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Correction {
    pub kind: String,
    pub observed_at: String,
    pub time_zone: String,
    pub components: Vec<Component>,
    pub note: Option<String>,
}

#[derive(Debug)]
pub(crate) struct WeightInput {
    pub observed_at: DateTime<FixedOffset>,
    pub time_zone: Tz,
    pub value: Decimal,
    pub unit: Unit,
    pub kg: Decimal,
    pub note: Option<String>,
}

impl Correction {
    pub(crate) fn validate(self) -> Result<WeightInput, OperationError> {
        let [mass] = self.components.as_slice() else {
            return Err(invalid());
        };
        let (whole, fraction) = mass.value.split_once('.').unwrap_or((&mass.value, "0"));
        if self.kind != "body_weight"
            || mass.code != "mass"
            || whole.is_empty()
            || fraction.is_empty()
            || !whole
                .bytes()
                .chain(fraction.bytes())
                .all(|b| b.is_ascii_digit())
            || fraction.len() > 8
            || mass.value.replace('.', "").len() > 16
            || self
                .note
                .as_ref()
                .is_some_and(|n| n.chars().count() > 1000 || n.contains('\0'))
        {
            return Err(invalid());
        }
        let value = Decimal::from_str_exact(&mass.value).map_err(|_| invalid())?;
        if value <= Decimal::ZERO {
            return Err(invalid());
        }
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
        let observed_at = DateTime::parse_from_rfc3339(&self.observed_at).map_err(|_| invalid())?;
        let time_zone = self.time_zone.parse::<Tz>().map_err(|_| invalid())?;
        if observed_at.with_timezone(&time_zone).offset().fix() != *observed_at.offset()
            || !observed_at.timestamp_subsec_nanos().is_multiple_of(1000)
            || observed_at.timestamp_subsec_nanos() >= 1_000_000_000
        {
            return Err(invalid());
        }
        Ok(WeightInput {
            observed_at,
            time_zone,
            value,
            unit,
            kg,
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
    pub kind: &'static str,
    pub observed_at: DateTime<FixedOffset>,
    pub time_zone: String,
    pub local_date: NaiveDate,
    pub components: [Component; 1],
    pub normalised_components: [Component; 1],
    pub note: Option<String>,
    pub source: &'static str,
    pub version: i64,
    pub etag: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub created_by: String,
    pub updated_by: String,
}

impl From<Model> for Reading {
    fn from(row: Model) -> Self {
        let offset = FixedOffset::east_opt(row.offset_seconds).expect("Stored observation offset");
        Self {
            portable_id: row.id,
            person_id: row.person_portable_id,
            kind: "body_weight",
            observed_at: row.observed_at.and_utc().with_timezone(&offset),
            time_zone: row.time_zone,
            local_date: row.local_date,
            components: [Component {
                code: "mass".into(),
                value: row.value.to_string(),
                unit: row.unit,
            }],
            normalised_components: [Component {
                code: "mass".into(),
                value: row.kg.normalize().to_string(),
                unit: "kg".into(),
            }],
            note: row.note,
            source: "manual",
            version: row.version,
            etag: etag(row.id, row.version),
            created_at: row.created_at.and_utc(),
            updated_at: row.updated_at.and_utc(),
            created_by: row.created_by,
            updated_by: row.updated_by,
        }
    }
}

#[derive(Default, Deserialize)]
pub(crate) struct Filters {
    pub from: Option<NaiveDate>,
    pub until: Option<NaiveDate>,
    pub kind: Option<String>,
    pub limit: Option<u64>,
    pub cursor: Option<String>,
}

pub(crate) struct HistoryQuery {
    pub from: Option<NaiveDate>,
    pub until: Option<NaiveDate>,
    pub before: Option<(NaiveDateTime, Uuid)>,
    pub limit: u64,
}

impl HistoryQuery {
    fn prefix(&self, scope: &str) -> String {
        hex::encode(Sha256::digest(format!(
            "{scope}/{:?}/{:?}",
            self.from, self.until
        )))
    }
}

impl Filters {
    pub(crate) fn query(&self, scope: &str) -> Result<HistoryQuery, OperationError> {
        let mut query = HistoryQuery {
            from: self.from,
            until: self.until,
            before: None,
            limit: self.limit.unwrap_or(20),
        };
        if self
            .kind
            .as_deref()
            .is_some_and(|kind| kind != "body_weight")
            || matches!((self.from,self.until),(Some(a),Some(b)) if a>=b)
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

pub(crate) fn history(mut rows: Vec<Model>, query: &HistoryQuery, scope: &str) -> History {
    let more = rows.len() > query.limit as usize;
    rows.truncate(query.limit as usize);
    let next_cursor = rows.last().filter(|_| more).map(|row| {
        hex::encode(format!(
            "{}/{}/{}",
            query.prefix(scope),
            row.observed_at.and_utc().timestamp_micros(),
            row.id
        ))
    });
    History {
        data: rows.into_iter().map(Reading::from).collect(),
        next_cursor,
    }
}

pub(crate) fn scope(tenant: &crate::models::access::TenantTransaction, person: &str) -> String {
    format!(
        "household:{}:{}:{person}",
        tenant.scope().actor.account_id,
        tenant.scope().household_id
    )
}
