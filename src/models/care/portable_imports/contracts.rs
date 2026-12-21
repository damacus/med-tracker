use super::links::{RecordLink, SOURCE_TYPE, record_links};
use super::*;
use crate::models::care::{measurements::store::Restore, sync::PortableFormat};

pub(super) const BASE_TYPES: &[&str] = &[
    "people",
    "locations",
    "medications",
    "dosage_options",
    "schedules",
    "person_medications",
    "medication_takes",
    "notification_preferences",
];

pub(super) const V2_TYPES: &[&str] = &[
    "medication_pause_periods",
    "dose_occurrences",
    "health_events",
];

pub(super) const V3_TYPES: &[&str] = &[
    "conditions",
    "health_event_entries",
    "health_event_conditions",
    "health_event_relations",
    "health_event_dose_links",
];

pub(crate) struct ImportPlan {
    records: Map<String, Value>,
    record_indexes: HashMap<String, HashMap<String, usize>>,
    pub(crate) counts: Map<String, Value>,
    pub(super) errors: Vec<String>,
    pub(super) format: PortableFormat,
    pub(super) entries: HashMap<String, Vec<entries::Entry>>,
    pub(super) measurements: Vec<Restore>,
}

impl ImportPlan {
    pub(crate) fn parse(payload: Value) -> Result<Self, String> {
        let object = payload
            .as_object()
            .ok_or("Portable payload must be an object")?;
        if object.keys().any(|key| {
            ![
                "format",
                "scope",
                "exported_at",
                "source_instance_id",
                "records",
            ]
            .contains(&key.as_str())
        }) {
            return Err("Unsupported portable payload fields".to_owned());
        }
        let format = payload["format"]
            .as_str()
            .ok_or("Portable data format is required")?;
        let format = PortableFormat::parse(format).ok_or("Unsupported portable data format")?;
        let records = payload["records"]
            .as_object()
            .ok_or("Portable data records are required")?;
        let mut record_indexes = HashMap::new();
        let mut counts = Map::new();
        let mut errors = Vec::new();
        let mut entries = HashMap::new();
        let mut measurements = Vec::new();
        for (kind, rows) in records {
            if !BASE_TYPES.contains(&kind.as_str())
                && !(format.includes_extended_records() && V2_TYPES.contains(&kind.as_str()))
                && !(format.includes_episode_graph() && V3_TYPES.contains(&kind.as_str()))
                && !(format.includes_measurements() && kind == "measurements")
            {
                return Err(format!("Unsupported portable record type: {kind}"));
            }
            let rows = rows
                .as_array()
                .ok_or_else(|| format!("{kind} must be an array"))?;
            let links = record_links(kind);
            let mut type_index = HashMap::with_capacity(rows.len());
            for (index, row) in rows.iter().enumerate() {
                let object = row
                    .as_object()
                    .ok_or_else(|| format!("{kind}[{index}] must be an object"))?;
                if kind == "people"
                    && let Some(locations) = object.get(RecordLink::LegacyLocations.field())
                {
                    if !RecordLink::accepts_legacy_locations(format) {
                        return Err(format!(
                            "people[{index}].location_portable_ids is not supported in {}",
                            format.label()
                        ));
                    }
                    if locations.as_array().is_some_and(|rows| !rows.is_empty()) {
                        return Err(format!(
                            "people[{index}].location_portable_ids is obsolete; remove the person location links or export medtracker.portable.v3 before retrying"
                        ));
                    }
                    if !locations.is_null() && !locations.is_array() {
                        return Err(format!(
                            "people[{index}].location_portable_ids must be an array"
                        ));
                    }
                }
                let portable_id = row["portable_id"]
                    .as_str()
                    .filter(|value| !value.trim().is_empty())
                    .ok_or_else(|| format!("{kind}[{index}].portable_id is required"))?;
                if type_index.insert(portable_id.to_owned(), index).is_some() {
                    return Err(format!("{kind}[{index}].portable_id is duplicated"));
                }
                if kind == "health_events"
                    && let Some(notes) = object.get("entries")
                {
                    entries.insert(
                        portable_id.to_owned(),
                        entries::parse(notes)
                            .map_err(|_| format!("health_events[{index}].entries is invalid"))?,
                    );
                }
                let allowed = allowed_fields(kind, format);
                let forbidden: Vec<&str> = object
                    .keys()
                    .filter(|key| {
                        key.as_str() == "id" || (key.ends_with("_id") && !key.contains("portable"))
                    })
                    .map(String::as_str)
                    .collect();
                if !forbidden.is_empty() {
                    errors.push(format!(
                        "{kind}[{index}] includes Rails numeric IDs: {}",
                        forbidden.join(", ")
                    ));
                }
                if object.keys().any(|key| {
                    !allowed.contains(&key.as_str())
                        && !(format == PortableFormat::V6
                            && kind == "medication_takes"
                            && matches!(
                                key.as_str(),
                                "recorded_medication_name" | "recorded_alternate_stock"
                            ))
                        && !(format.includes_care_actions()
                            && kind == "health_event_entries"
                            && key == "care_action")
                        && !forbidden.contains(&key.as_str())
                        && !links.iter().any(|link| {
                            key == link.field()
                                || (matches!(link, RecordLink::Source) && key == SOURCE_TYPE)
                        })
                }) {
                    return Err(format!("{kind}[{index}] has unsupported fields"));
                }
                for link in links.iter().filter(|link| link.required_for(kind)) {
                    if matches!(link, RecordLink::Source) {
                        require_field(row, kind, index, SOURCE_TYPE)?;
                    }
                    require_field(row, kind, index, link.field())?;
                }
                for field in required_fields(kind) {
                    require_field(row, kind, index, field)?;
                }
                if kind == "measurements" {
                    match Restore::parse(row) {
                        Ok(reading) => measurements.push(reading),
                        Err(_) => errors.push(format!(
                            "measurements[{index}] has invalid measurement data or attribution"
                        )),
                    }
                }
            }
            record_indexes.insert(kind.clone(), type_index);
            counts.insert(kind.clone(), json!(rows.len()));
        }
        Ok(Self {
            records: records.clone(),
            entries,
            measurements,
            record_indexes,
            counts,
            errors,
            format,
        })
    }

    pub(super) fn rows(&self, kind: &str) -> &[Value] {
        self.records
            .get(kind)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub(super) fn row(&self, kind: &str, portable_id: &str) -> Option<&Value> {
        self.record_indexes
            .get(kind)
            .and_then(|rows| rows.get(portable_id))
            .and_then(|index| self.rows(kind).get(*index))
    }
}

fn allowed_fields(kind: &str, format: PortableFormat) -> &'static [&'static str] {
    match kind {
        "measurements" => &[
            "portable_id",
            "kind",
            "observed_at",
            "local_date",
            "time_zone",
            "components",
            "normalised_components",
            "context",
            "note",
            "source",
            "version",
            "etag",
            "created_by",
            "created_at",
            "updated_by",
            "updated_at",
        ],
        "people" => &[
            "dose_slot_times",
            "portable_id",
            "updated_at",
            "etag",
            "name",
            "email",
            "date_of_birth",
            "person_type",
            "has_capacity",
        ],
        "locations" => &["portable_id", "updated_at", "etag", "name", "description"],
        "medications" => &[
            "portable_id",
            "updated_at",
            "etag",
            "name",
            "friendly_name",
            "category",
            "description",
            "dose_amount",
            "dose_unit",
            "default_schedule_type",
            "current_supply",
            "reorder_threshold",
            "barcode",
            "dmd_code",
            "dmd_system",
            "dmd_concept_class",
        ],
        "dosage_options" => &[
            "portable_id",
            "updated_at",
            "etag",
            "amount",
            "unit",
            "frequency",
            "description",
            "default_for_adults",
            "default_for_children",
            "default_max_daily_doses",
            "default_min_hours_between_doses",
            "default_dose_cycle",
            "current_supply",
            "reorder_threshold",
        ],
        "schedules" => &[
            "slot_timing_history",
            "origin_time_zone",
            "portable_id",
            "updated_at",
            "etag",
            "retired_at",
            "dose_amount",
            "dose_unit",
            "frequency",
            "dose_cycle",
            "max_daily_doses",
            "min_hours_between_doses",
            "schedule_type",
            "schedule_config",
            "start_date",
            "end_date",
            "active",
            "notes",
        ],
        "person_medications" => &[
            "portable_id",
            "updated_at",
            "etag",
            "retired_at",
            "dose_amount",
            "dose_unit",
            "dose_cycle",
            "max_daily_doses",
            "min_hours_between_doses",
            "administration_kind",
            "active",
            "notes",
            "position",
        ],
        "medication_takes" => &[
            "portable_id",
            "updated_at",
            "etag",
            "client_uuid",
            "taken_at",
            "dose_amount",
            "dose_unit",
            "historical_entry",
        ],
        "notification_preferences" => &[
            "portable_id",
            "updated_at",
            "etag",
            "enabled",
            "dose_due_enabled",
            "missed_dose_enabled",
            "low_stock_enabled",
            "private_text_enabled",
            "morning_time",
            "afternoon_time",
            "evening_time",
            "night_time",
            "schedule_reminder_overrides",
        ],
        "medication_pause_periods" => &[
            "portable_id",
            "updated_at",
            "etag",
            "reason",
            "note",
            "started_at",
            "ended_at",
            "created_at",
            "legacy_context",
            "imported_context",
        ],
        "dose_occurrences" => &[
            "portable_id",
            "updated_at",
            "etag",
            "window_starts_on",
            "window_ends_on",
            "position",
            "scheduled_at",
            "outcome",
            "reason",
            "note",
            "resolved_at",
        ],
        "health_events" => {
            if format.includes_episode_graph() {
                &[
                    "portable_id",
                    "updated_at",
                    "etag",
                    "event_kind",
                    "severity",
                    "title",
                    "notes",
                    "started_on",
                    "ended_on",
                    "started_time",
                    "ended_time",
                    "time_zone",
                    "ongoing",
                    "tags",
                    "clinician_name",
                    "practice_name",
                    "source",
                    "action_taken",
                    "medical_help_sought",
                    "entries",
                ]
            } else {
                &[
                    "portable_id",
                    "updated_at",
                    "etag",
                    "event_kind",
                    "severity",
                    "title",
                    "notes",
                    "started_on",
                    "ended_on",
                    "entries",
                ]
            }
        }
        "conditions" => &[
            "portable_id",
            "updated_at",
            "etag",
            "title",
            "activity_status",
            "certainty",
            "provenance",
            "started_on",
            "ended_on",
            "diagnostic_source",
            "consulted_on",
            "service_type",
            "clinician_name",
            "practice_name",
            "notes",
        ],
        "health_event_entries" => &[
            "portable_id",
            "updated_at",
            "etag",
            "entry_kind",
            "occurred_on",
            "occurred_time",
            "time_zone",
            "title",
            "body",
            "severity",
            "measurement_kind",
            "measurement_value",
            "measurement_unit",
            "measurement_source",
            "contact_kind",
            "clinician_name",
            "practice_name",
            "action_taken",
            "source",
            "tags",
            "created_at",
        ],
        "health_event_conditions" => &["portable_id", "updated_at", "etag", "notes"],
        "health_event_relations" => &["portable_id", "updated_at", "etag", "relation_kind"],
        "health_event_dose_links" => &["portable_id", "updated_at", "etag", "reason"],
        _ => &[],
    }
}

fn required_fields(kind: &str) -> &'static [&'static str] {
    match kind {
        "people" => &["name"],
        "locations" => &["name"],
        "dosage_options" => &[
            "amount",
            "unit",
            "frequency",
            "default_max_daily_doses",
            "default_min_hours_between_doses",
            "default_dose_cycle",
        ],
        "person_medications" => &["position"],
        "medication_pause_periods" => &["reason"],
        "dose_occurrences" => &["window_starts_on", "position", "outcome"],
        "health_events" => &["event_kind", "title", "started_on"],
        "conditions" => &["title"],
        "health_event_entries" => &["entry_kind", "occurred_on"],
        "health_event_relations" => &["relation_kind"],
        _ => &[],
    }
}

fn require_field(row: &Value, kind: &str, index: usize, field: &str) -> Result<(), String> {
    if row[field].is_null() || row[field].as_str().is_some_and(str::is_empty) {
        return Err(format!("{kind}[{index}].{field} is required"));
    }
    Ok(())
}
