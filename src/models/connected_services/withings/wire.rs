use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use sea_orm::prelude::Decimal;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::value::RawValue;

use super::super::{Category, ConnectorError, Content, Metric, Observation, Sample};

pub(super) type Result<T> = std::result::Result<T, ConnectorError>;
const INVALID: ConnectorError = ConnectorError::InvalidResponse;

#[derive(Deserialize)]
struct Envelope {
    status: u32,
    body: Option<Box<RawValue>>,
}

pub(super) fn body<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let body = successful_envelope(bytes)?.body.ok_or(INVALID)?;
    serde_json::from_str(body.get()).map_err(|_| INVALID)
}

pub(super) fn ensure_success(bytes: &[u8]) -> Result<()> {
    successful_envelope(bytes).map(|_| ())
}

fn successful_envelope(bytes: &[u8]) -> Result<Envelope> {
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    match envelope.status {
        0 => (),
        100..=102 | 200 | 250 | 277 | 283 | 304 | 401 | 403 => {
            return Err(ConnectorError::Unauthorized);
        }
        429 | 601 => return Err(ConnectorError::RateLimited),
        2554 | 2556 => return Err(ConnectorError::Unsupported),
        2555 => return Err(ConnectorError::Unavailable),
        _ => return Err(INVALID),
    }
    Ok(envelope)
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub(super) enum Identifier {
    Number(u64),
    Text(String),
}

impl Identifier {
    pub(super) fn as_string(&self) -> Result<String> {
        match self {
            Self::Number(id) => Ok(id.to_string()),
            Self::Text(id) if !id.is_empty() && id.len() <= 128 => Ok(id.clone()),
            Self::Text(_) => Err(INVALID),
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum More {
    Flag(bool),
    Number(u8),
}

pub(super) fn stamp(seconds: i64) -> Result<DateTime<Utc>> {
    DateTime::from_timestamp(seconds, 0).ok_or(INVALID)
}

fn decimal(value: &RawValue) -> Option<Decimal> {
    let raw = value.get();
    if raw
        .as_bytes()
        .first()
        .is_none_or(|byte| !byte.is_ascii_digit() && *byte != b'-')
    {
        return None;
    }
    Decimal::from_str_exact(raw)
        .or_else(|_| Decimal::from_scientific(raw))
        .ok()
}

#[derive(Deserialize, Default)]
pub(super) struct Pagination {
    more: Option<More>,
    offset: Option<u64>,
}

impl Pagination {
    pub(super) fn next(self, previous: Option<u64>) -> Result<Option<u64>> {
        match self.more {
            None | Some(More::Flag(false) | More::Number(0)) => Ok(None),
            Some(More::Flag(true) | More::Number(1)) => self
                .offset
                .filter(|offset| *offset > previous.unwrap_or_default())
                .map(Some)
                .ok_or(INVALID),
            Some(More::Number(_)) => Err(INVALID),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct DataPage {
    #[serde(flatten)]
    pub(super) pagination: Pagination,
    measuregrps: Option<Vec<Group>>,
    activities: Option<Vec<Box<RawValue>>>,
    series: Option<Box<RawValue>>,
}

impl DataPage {
    pub(super) fn into_observations(self, category: Category) -> Result<Vec<Observation>> {
        match category {
            Category::Measurements => self
                .measuregrps
                .ok_or(INVALID)?
                .into_iter()
                .filter(Group::is_attributable)
                .filter_map(|group| group.observation().transpose())
                .collect(),
            Category::DailyActivity => self
                .activities
                .ok_or(INVALID)?
                .iter()
                .map(|row| Activity::observation(row))
                .collect(),
            Category::Workouts | Category::SleepSummary | Category::Sleep => {
                let series = self.series.ok_or(INVALID)?;
                let sessions: Vec<Box<RawValue>> =
                    serde_json::from_str(series.get()).map_err(|_| INVALID)?;
                let mut observations = Vec::new();
                for session in sessions {
                    observations.extend(Session::observations(&session, category)?);
                }
                Ok(observations)
            }
            Category::Intraday => {
                let series = self.series.ok_or(INVALID)?;
                intraday(series.as_ref())
            }
            _ => Err(ConnectorError::Unsupported),
        }
    }
}

#[derive(Deserialize)]
struct Group {
    grpid: Identifier,
    date: i64,
    modified: Option<i64>,
    created: Option<i64>,
    category: Option<u32>,
    attrib: Option<u32>,
    measures: Vec<Measure>,
}

impl Group {
    fn is_attributable(&self) -> bool {
        self.category.is_none_or(|category| category == 1) && self.attrib != Some(1)
    }

    fn observation(self) -> Result<Option<Observation>> {
        let components = self
            .measures
            .into_iter()
            .filter_map(|measure| measure.metric().transpose())
            .collect::<Result<Vec<_>>>()?;
        if components.is_empty() {
            return Ok(None);
        }
        Ok(Some(Observation {
            external_id: self.grpid.as_string()?,
            modified: stamp(self.modified.or(self.created).unwrap_or(self.date))?,
            content: Content::Measurement {
                observed_at: stamp(self.date)?,
                components,
            },
        }))
    }
}

#[derive(Deserialize)]
struct Measure {
    #[serde(rename = "type")]
    kind: u64,
    value: Option<Box<RawValue>>,
    unit: Option<Box<RawValue>>,
}

impl Measure {
    fn metric(self) -> Result<Option<Metric>> {
        let Some((code, unit)) = measure_unit(self.kind) else {
            return Ok(None);
        };
        let mantissa: i64 = self
            .value
            .ok_or(INVALID)?
            .get()
            .parse()
            .map_err(|_| INVALID)?;
        let exponent: i32 = self
            .unit
            .ok_or(INVALID)?
            .get()
            .parse()
            .map_err(|_| INVALID)?;
        let value =
            Decimal::from_scientific(&format!("{mantissa}e{exponent}")).map_err(|_| INVALID)?;
        Ok(Some(Metric {
            code: code.into(),
            value,
            unit: unit.into(),
        }))
    }
}

fn measure_unit(kind: u64) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        1 => ("weight", "kg"),
        4 => ("height", "m"),
        5 => ("fat_free_mass", "kg"),
        6 => ("fat_ratio", "%"),
        8 => ("fat_mass", "kg"),
        9 => ("diastolic_blood_pressure", "mmHg"),
        10 => ("systolic_blood_pressure", "mmHg"),
        11 | 303 => ("heart_rate", "bpm"),
        12 => ("temperature", "Cel"),
        54 | 302 => ("oxygen_saturation", "%"),
        71 => ("body_temperature", "Cel"),
        73 => ("skin_temperature", "Cel"),
        76 => ("muscle_mass", "kg"),
        77 => ("hydration", "kg"),
        88 => ("bone_mass", "kg"),
        91 => ("pulse_wave_velocity", "m/s"),
        123 => ("vo2_max", "mL/kg/min"),
        135 => ("qrs_interval", "ms"),
        136 => ("pr_interval", "ms"),
        137 => ("qt_interval", "ms"),
        138 => ("qtc_interval", "ms"),
        130 => ("atrial_fibrillation", "1"),
        139 => ("atrial_fibrillation_ppg", "1"),
        147 => ("urinary_ph", "1"),
        148 => ("urine_specific_gravity", "1"),
        151 => ("urinary_nitrites", "umol/L"),
        155 => ("vascular_age", "a"),
        158 => ("nerve_health_score_left_foot", "1"),
        159 => ("nerve_health_score_right_foot", "1"),
        167 => ("nerve_health_score_feet_maximum", "1"),
        168 => ("extracellular_water", "kg"),
        169 => ("intracellular_water", "kg"),
        170 => ("visceral_fat", "1"),
        173 => ("segmental_fat_free_mass", "kg"),
        174 => ("segmental_fat_mass", "kg"),
        175 => ("segmental_muscle_mass", "kg"),
        182 => ("blood_glucose", "mg/dL"),
        196 => ("nerve_response_score", "1"),
        204 => ("urinary_ketones", "mmol/L"),
        205 => ("urinary_vitamin_c", "mmol/L"),
        226 => ("basal_metabolic_rate", "kcal/d"),
        227 => ("metabolic_age", "a"),
        229 => ("electrochemical_skin_conductance", "uS"),
        248 => ("urinary_calcium", "mmol/L"),
        249 => ("urinary_creatinine", "mmol/L"),
        251 => ("urinary_calcium_creatinine_ratio", "mmol/mmol"),
        _ => return None,
    })
}

type Fields = BTreeMap<String, Box<RawValue>>;

fn metric_unit(category: Category, code: &str) -> Option<&'static str> {
    Some(match (category, code) {
        (
            Category::DailyActivity | Category::Workouts | Category::Intraday,
            "steps" | "elevation",
        ) => "1",
        (Category::DailyActivity | Category::Workouts | Category::Intraday, "distance") => "m",
        (Category::DailyActivity | Category::Workouts | Category::Intraday, "calories") => "kcal",
        (
            Category::DailyActivity | Category::Workouts | Category::SleepSummary,
            "hr_average" | "hr_min" | "hr_max",
        ) => "bpm",
        (
            Category::DailyActivity | Category::Workouts,
            "hr_zone_0" | "hr_zone_1" | "hr_zone_2" | "hr_zone_3",
        ) => "s",
        (Category::DailyActivity, "soft" | "moderate" | "intense" | "active") => "s",
        (Category::DailyActivity, "totalcalories") => "kcal",
        (Category::Workouts, "intensity" | "manual_intensity" | "pool_laps" | "strokes") => "1",
        (Category::Workouts, "manual_distance" | "pool_length") => "m",
        (Category::Workouts, "manual_calories") => "kcal",
        (Category::Workouts, "pause_duration" | "algo_pause_duration") => "s",
        (Category::Workouts, "spo2_average") | (Category::Intraday, "spo2_auto") => "%",
        (Category::Intraday, "stroke" | "pool_lap" | "hrv_quality")
        | (Category::Sleep, "mvt_score" | "hrv_quality") => "1",
        (Category::Intraday, "duration") => "s",
        (Category::Intraday, "heart_rate") | (Category::Sleep, "hr") => "bpm",
        (Category::Intraday, "rmssd" | "sdnn1") | (Category::Sleep, "rmssd" | "sdnn_1") => "ms",
        (Category::Intraday, "core_body_temperature") => "Cel",
        (Category::Intraday | Category::Sleep, "rr" | "chest_movement_rate") => "/min",
        (Category::Sleep, "snoring" | "breathing_sounds") => "s",
        (Category::Sleep | Category::SleepSummary, "withings_index")
        | (Category::SleepSummary, "apnea_hypopnea_index") => "/h",
        (
            Category::SleepSummary,
            "total_timeinbed"
            | "total_sleep_time"
            | "asleepduration"
            | "lightsleepduration"
            | "remsleepduration"
            | "deepsleepduration"
            | "sleep_latency"
            | "wakeup_latency"
            | "wakeupduration"
            | "durationtosleep"
            | "durationtowakeup"
            | "snoring"
            | "mvt_active_duration"
            | "breathing_sounds",
        ) => "s",
        (
            Category::SleepSummary,
            "sleep_efficiency"
            | "wakeupcount"
            | "out_of_bed_count"
            | "breathing_disturbances_intensity"
            | "breathing_quality_assessment"
            | "snoringepisodecount"
            | "sleep_score"
            | "mvt_score_avg"
            | "breathing_sounds_episode_count",
        ) => "1",
        (
            Category::SleepSummary,
            "rr_average"
            | "rr_min"
            | "rr_max"
            | "chest_movement_rate_average"
            | "chest_movement_rate_min"
            | "chest_movement_rate_max"
            | "chest_movement_rate_wellness_average"
            | "chest_movement_rate_wellness_min"
            | "chest_movement_rate_wellness_max",
        ) => "/min",
        (Category::SleepSummary, "rmssd_start_avg" | "rmssd_end_avg") => "ms",
        (
            Category::SleepSummary | Category::Workouts,
            "core_body_temperature_min" | "core_body_temperature_max" | "core_body_temperature_avg",
        ) => "Cel",
        _ => return None,
    })
}

fn metrics(category: Category, fields: Fields) -> Vec<Metric> {
    fields
        .into_iter()
        .filter_map(|(code, raw)| {
            let unit = metric_unit(category, &code)?.into();
            Some(Metric {
                code,
                value: decimal(&raw)?,
                unit,
            })
        })
        .collect()
}

#[derive(Deserialize)]
struct Activity {
    date: NaiveDate,
    modified: Option<i64>,
    #[serde(default)]
    data: Fields,
}

impl Activity {
    fn observation(row: &RawValue) -> Result<Observation> {
        let mut activity: Self = serde_json::from_str(row.get()).map_err(|_| INVALID)?;
        let mut fields: Fields = serde_json::from_str(row.get()).map_err(|_| INVALID)?;
        fields.append(&mut activity.data);
        let day = activity.date;
        let midnight = day.and_hms_opt(0, 0, 0).ok_or(INVALID)?.and_utc();
        Ok(Observation {
            external_id: day.to_string(),
            modified: activity
                .modified
                .map(stamp)
                .transpose()?
                .unwrap_or(midnight),
            content: Content::Summary {
                day,
                metrics: metrics(Category::DailyActivity, fields),
            },
        })
    }
}

#[derive(Deserialize)]
struct Session {
    id: Option<Identifier>,
    startdate: i64,
    enddate: i64,
    modified: Option<i64>,
    created: Option<i64>,
    category: Option<u32>,
    state: Option<u32>,
    model: Option<Identifier>,
    model_id: Option<u32>,
    hash_deviceid: Option<String>,
    #[serde(default)]
    data: Fields,
}

impl Session {
    fn observations(row: &RawValue, category: Category) -> Result<Vec<Observation>> {
        let session: Self = serde_json::from_str(row.get()).map_err(|_| INVALID)?;
        let start = stamp(session.startdate)?;
        let end = stamp(session.enddate)?;
        if end < start {
            return Err(INVALID);
        }
        let kind = match category {
            Category::Workouts => format!("workout.{}", session.category.ok_or(INVALID)?),
            Category::SleepSummary => "sleep_summary".into(),
            Category::Sleep => format!("sleep_stage.{}", session.state.ok_or(INVALID)?),
            _ => return Err(ConnectorError::Unsupported),
        };
        let model = session
            .model_id
            .map(|id| id.to_string())
            .or(session.model.map(|model| model.as_string()).transpose()?)
            .unwrap_or_default();
        let external_id = session
            .id
            .map(|id| id.as_string())
            .transpose()?
            .unwrap_or_else(|| {
                format!(
                    "{}:{}:{}",
                    session.startdate,
                    model,
                    session.hash_deviceid.unwrap_or_default()
                )
            });
        let modified = stamp(
            session
                .modified
                .or(session.created)
                .unwrap_or(session.startdate),
        )?;
        let mut fields = session.data;
        if category == Category::Sleep {
            let raw_fields: Fields = serde_json::from_str(row.get()).map_err(|_| INVALID)?;
            return sleep_observations(external_id, modified, start, end, kind, &raw_fields);
        }
        let observations = match fields
            .remove("night_events")
            .filter(|events| category == Category::SleepSummary && events.get() != "null")
        {
            Some(events) => sleep_events(&external_id, start, modified, &events)?,
            None => Vec::new(),
        };
        Ok([Observation {
            external_id,
            modified,
            content: Content::Session {
                start,
                end,
                kind,
                metrics: metrics(category, fields),
            },
        }]
        .into_iter()
        .chain(observations)
        .collect())
    }
}

fn sleep_observations(
    external_id: String,
    modified: DateTime<Utc>,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    kind: String,
    fields: &Fields,
) -> Result<Vec<Observation>> {
    let mut observations = vec![Observation {
        external_id: external_id.clone(),
        modified,
        content: Content::Session {
            start,
            end,
            kind,
            metrics: Vec::new(),
        },
    }];
    for (code, raw) in fields {
        let Some(unit) = metric_unit(Category::Sleep, code) else {
            continue;
        };
        if !raw.get().starts_with('{') {
            continue;
        }
        let values: BTreeMap<i64, Box<RawValue>> =
            serde_json::from_str(raw.get()).map_err(|_| INVALID)?;
        let samples = values
            .into_iter()
            .map(|(seconds, value)| {
                let at = stamp(seconds)?;
                let value = if value.get() == "null" {
                    None
                } else {
                    Some(decimal(&value).ok_or(INVALID)?)
                };
                Ok(Sample { at, value })
            })
            .collect::<Result<Vec<_>>>()?;
        observations.push(Observation {
            external_id: format!("{external_id}:{code}"),
            modified,
            content: Content::Series {
                kind: code.clone(),
                unit: unit.into(),
                samples,
            },
        });
    }
    Ok(observations)
}

fn sleep_events(
    external_id: &str,
    start: DateTime<Utc>,
    modified: DateTime<Utc>,
    raw: &RawValue,
) -> Result<Vec<Observation>> {
    let values: Fields = serde_json::from_str(raw.get()).map_err(|_| INVALID)?;
    values
        .into_iter()
        .filter(|(id, _)| matches!(id.as_str(), "1" | "2" | "3" | "4" | "5" | "6"))
        .map(|(id, offsets)| {
            let offsets: Vec<i64> = serde_json::from_str(offsets.get()).map_err(|_| INVALID)?;
            let mut previous = start;
            let samples = offsets
                .into_iter()
                .map(|offset| {
                    let delta = TimeDelta::try_seconds(offset)
                        .filter(|delta| *delta >= TimeDelta::zero())
                        .ok_or(INVALID)?;
                    previous = previous.checked_add_signed(delta).ok_or(INVALID)?;
                    Ok(Sample {
                        at: previous,
                        value: Some(Decimal::ONE),
                    })
                })
                .collect::<Result<_>>()?;
            let kind = format!("sleep_event.{id}");
            Ok(Observation {
                external_id: format!("{external_id}:{kind}"),
                modified,
                content: Content::Series {
                    kind,
                    unit: "1".into(),
                    samples,
                },
            })
        })
        .collect()
}

fn intraday(series: &RawValue) -> Result<Vec<Observation>> {
    if series.get() == "[]" {
        return Ok(Vec::new());
    }
    let rows: BTreeMap<i64, Fields> = serde_json::from_str(series.get()).map_err(|_| INVALID)?;
    let mut observations = Vec::new();
    for (seconds, fields) in rows {
        let at = stamp(seconds)?;
        for (code, raw) in fields {
            let Some(unit) = metric_unit(Category::Intraday, &code) else {
                continue;
            };
            let value = decimal(&raw);
            if value.is_none() && raw.get() != "null" {
                continue;
            }
            observations.push(Observation {
                external_id: format!("{seconds}:{code}"),
                modified: at,
                content: Content::Series {
                    kind: code,
                    unit: unit.into(),
                    samples: vec![Sample { at, value }],
                },
            });
        }
    }
    Ok(observations)
}

#[derive(Deserialize)]
pub(super) struct RecordingPage {
    #[serde(flatten)]
    pub(super) pagination: Pagination,
    pub(super) series: Vec<RecordingEntry>,
}

#[derive(Deserialize)]
pub(super) struct RecordingEntry {
    timestamp: i64,
    modified: Option<i64>,
    signalid: Option<Identifier>,
    ecg: Option<SignalReference>,
    stetho: Option<SignalReference>,
    heart_rate: Option<i32>,
    bloodpressure: Option<BloodPressure>,
}

#[derive(Deserialize)]
struct SignalReference {
    signalid: Identifier,
    afib: Option<i32>,
    vhd: Option<i32>,
}

#[derive(Deserialize)]
struct BloodPressure {
    systole: Option<i32>,
    diastole: Option<i32>,
}

pub(super) struct Recording {
    pub(super) signal_id: String,
    observed_at: DateTime<Utc>,
    modified: DateTime<Utc>,
    metadata: Vec<Metric>,
}

impl RecordingEntry {
    pub(super) fn into_recording(self, category: Category) -> Result<Recording> {
        let reference = match category {
            Category::Heart => self.ecg,
            Category::Stetho => self.stetho,
            _ => return Err(ConnectorError::Unsupported),
        };
        let mut metadata = Vec::new();
        let mut add = |code: &str, value: Option<i32>, unit: &str| {
            if let Some(value) = value {
                metadata.push(Metric {
                    code: code.into(),
                    value: Decimal::from(value),
                    unit: unit.into(),
                });
            }
        };
        add("heart_rate", self.heart_rate, "bpm");
        if let Some(pressure) = self.bloodpressure {
            add("systolic_blood_pressure", pressure.systole, "mmHg");
            add("diastolic_blood_pressure", pressure.diastole, "mmHg");
        }
        if let Some(reference) = &reference {
            add("atrial_fibrillation", reference.afib, "1");
            add("valvular_heart_disease", reference.vhd, "1");
        }
        Ok(Recording {
            signal_id: reference
                .map(|item| item.signalid)
                .or(self.signalid)
                .ok_or(INVALID)?
                .as_string()?,
            observed_at: stamp(self.timestamp)?,
            modified: stamp(self.modified.unwrap_or(self.timestamp))?,
            metadata,
        })
    }
}

#[derive(Deserialize, Serialize)]
pub(super) struct Signal {
    signal: Vec<i32>,
    #[serde(alias = "frequency")]
    sampling_frequency: u32,
}

impl Recording {
    pub(super) fn into_observations(
        self,
        category: Category,
        signal: &Signal,
    ) -> Result<Vec<Observation>> {
        if signal.signal.is_empty() || signal.sampling_frequency == 0 {
            return Err(INVALID);
        }
        let kind = match category {
            Category::Heart => "ecg_uv",
            Category::Stetho => "stetho_g711_alaw",
            _ => return Err(ConnectorError::Unsupported),
        };
        let data = serde_json::to_vec(signal).map_err(|_| INVALID)?;
        let mut observations = vec![Observation {
            external_id: format!("{}:signal", self.signal_id),
            modified: self.modified,
            content: Content::Recording {
                observed_at: self.observed_at,
                kind: kind.into(),
                data,
            },
        }];
        if !self.metadata.is_empty() {
            observations.push(Observation {
                external_id: format!("{}:measurements", self.signal_id),
                modified: self.modified,
                content: Content::Measurement {
                    observed_at: self.observed_at,
                    components: self.metadata,
                },
            });
        }
        Ok(observations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(category: Category, bytes: &[u8]) -> Vec<Observation> {
        body::<DataPage>(bytes)
            .expect("provider body")
            .into_observations(category)
            .expect("recognised health observations")
    }

    #[test]
    fn withings_measurement_allowlist_ignores_unknown_measure_types() {
        let observations = page(
            Category::Measurements,
            br#"{"status":0,"body":{"measuregrps":[
            {"grpid":1,"date":1700000000,"measures":[
                {"type":1,"value":72400,"unit":-3},
                {"type":987654321,"value":{"latitude":53.45},"unit":"future-format"}
            ]},
            {"grpid":2,"date":1700000001,"measures":[{"type":987654321}]}
        ]}}"#,
        );
        let [observation] = observations.as_slice() else {
            panic!("only the group with a recognised measure should be retained");
        };
        assert!(
            matches!(&observation.content, Content::Measurement { components, .. }
            if components == &[Metric { code: "weight".into(), value: Decimal::new(72400, 3), unit: "kg".into() }])
        );
    }

    #[test]
    fn withings_activity_allowlist_drops_location_and_unrelated_resource_fields() {
        let daily = page(
            Category::DailyActivity,
            br#"{"status":0,"body":{"activities":[
            {"date":"2023-11-14","elevation":14,"latitude":53.45,"longitude":-2.1,"sleep_score":98,
             "data":{"future_metric":777,"hr_average":76}}
        ]}}"#,
        );
        assert!(matches!(&daily[0].content, Content::Summary { metrics, .. }
            if metrics.iter().map(|metric| (metric.code.as_str(), metric.unit.as_str()))
                .eq([("elevation", "1"), ("hr_average", "bpm")])));
        let workouts = page(
            Category::Workouts,
            br#"{"status":0,"body":{"series":[
            {"startdate":1700000000,"enddate":1700000600,"category":4,"data":{
                "pause_duration":4,"manual_distance":6.5,"latitude":53.45,"sleep_score":98}}
        ]}}"#,
        );
        assert!(
            matches!(&workouts[0].content, Content::Session { metrics, .. }
            if metrics.iter().map(|metric| (metric.code.as_str(), metric.unit.as_str()))
                .eq([("manual_distance", "m"), ("pause_duration", "s")]))
        );
        let intraday = page(
            Category::Intraday,
            br#"{"status":0,"body":{"series":{
            "1700000000":{"distance":12,"latitude":53.45,"model_id":7,"sleep_score":98}
        }}}"#,
        );
        assert!(matches!(intraday.as_slice(), [observation]
            if matches!(&observation.content, Content::Series { kind, unit, .. } if kind == "distance" && unit == "m")));
    }

    #[test]
    fn withings_sleep_allowlist_drops_unknown_objects_and_event_types() {
        let sleep = page(Category::Sleep, br#"{"status":0,"body":{"series":[
            {"startdate":1700000000,"enddate":1700000060,"state":3,
             "hr":{"1700000000":63},"geolocation":{"latitude":53.45},"future_metric":{"1700000000":7}}
        ]}}"#);
        assert!(matches!(sleep.as_slice(), [_, observation]
            if matches!(&observation.content, Content::Series { kind, unit, .. } if kind == "hr" && unit == "bpm")));
        let summaries = page(
            Category::SleepSummary,
            br#"{"status":0,"body":{"series":[
            {"startdate":1700000000,"enddate":1700000600,"data":{
             "apnea_hypopnea_index":4.5,"latitude":53.45,"manual_calories":42,
             "night_events":{"1":[5],"77":{"latitude":53.45}}}}
        ]}}"#,
        );
        assert!(matches!(summaries.as_slice(), [summary, event]
            if matches!(&summary.content, Content::Session { metrics, .. }
                if matches!(metrics.as_slice(), [metric] if metric.code == "apnea_hypopnea_index" && metric.unit == "/h"))
            && matches!(&event.content, Content::Series { kind, .. } if kind == "sleep_event.1")));
    }
}
