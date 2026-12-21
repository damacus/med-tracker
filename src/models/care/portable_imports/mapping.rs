use super::links::{RecordLink, SourceKind, record_links, source_link};
use super::*;

pub(super) fn text(row: &Value, field: &str) -> Result<String, String> {
    row[field]
        .as_str()
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("{field} is required"))
}

fn enum_value(
    row: &Value,
    field: &str,
    variants: &[&str],
    default: Option<&str>,
) -> Result<Value, String> {
    let selected = row[field]
        .as_str()
        .or(default)
        .ok_or_else(|| format!("{field} is required"))?;
    variants
        .iter()
        .position(|candidate| candidate == &selected)
        .map(|value| json!(value))
        .ok_or_else(|| format!("{field} is unsupported"))
}

fn copy_fields(row: &Value, fields: &[&str]) -> Map<String, Value> {
    let object = row.as_object();
    fields
        .iter()
        .filter_map(|field| {
            object
                .and_then(|map| map.get(*field))
                .map(|value| ((*field).to_owned(), value.clone()))
        })
        .collect()
}

pub(super) fn mapped_row(
    kind: &str,
    row: &Value,
    index: &ExistingIndex,
    tenant: &TenantTransaction,
) -> Result<Map<String, Value>, String> {
    let mut fields = match kind {
        "locations" => copy_fields(row, &["name", "description"]),
        "people" => {
            let mut fields = copy_fields(row, &["name", "email", "date_of_birth", "has_capacity"]);
            if row.get("person_type").is_some() {
                fields.insert(
                    "person_type".to_owned(),
                    enum_value(
                        row,
                        "person_type",
                        &["adult", "minor", "dependent_adult"],
                        None,
                    )?,
                );
            }
            fields
        }
        "medications" => {
            let mut fields = copy_fields(
                row,
                &[
                    "name",
                    "friendly_name",
                    "category",
                    "description",
                    "dose_amount",
                    "dose_unit",
                    "current_supply",
                    "reorder_threshold",
                    "barcode",
                    "dmd_code",
                    "dmd_system",
                    "dmd_concept_class",
                ],
            );
            if row.get("default_schedule_type").is_some() {
                fields.insert(
                    "default_schedule_type".to_owned(),
                    enum_value(
                        row,
                        "default_schedule_type",
                        &[
                            "daily",
                            "multiple_daily",
                            "weekly",
                            "specific_dates",
                            "prn",
                            "tapering",
                            "every_other_day",
                        ],
                        Some("multiple_daily"),
                    )?,
                );
            }
            fields
        }
        "dosage_options" => {
            let mut fields = copy_fields(
                row,
                &[
                    "amount",
                    "unit",
                    "frequency",
                    "description",
                    "default_for_adults",
                    "default_for_children",
                    "default_max_daily_doses",
                    "default_min_hours_between_doses",
                    "current_supply",
                    "reorder_threshold",
                ],
            );
            fields.insert(
                "default_dose_cycle".to_owned(),
                enum_value(
                    row,
                    "default_dose_cycle",
                    &["daily", "weekly", "monthly"],
                    Some("daily"),
                )?,
            );
            fields
        }
        "schedules" => {
            let mut fields = copy_fields(
                row,
                &[
                    "origin_time_zone",
                    "dose_amount",
                    "dose_unit",
                    "frequency",
                    "max_daily_doses",
                    "min_hours_between_doses",
                    "schedule_config",
                    "start_date",
                    "end_date",
                    "active",
                    "notes",
                    "retired_at",
                ],
            );
            if let Some(value) = row.get("dose_cycle") {
                fields.insert(
                    "dose_cycle".to_owned(),
                    if value.is_null() {
                        Value::Null
                    } else {
                        enum_value(row, "dose_cycle", &["daily", "weekly", "monthly"], None)?
                    },
                );
            }
            if row.get("schedule_type").is_some() {
                fields.insert(
                    "schedule_type".to_owned(),
                    enum_value(
                        row,
                        "schedule_type",
                        &[
                            "daily",
                            "multiple_daily",
                            "weekly",
                            "specific_dates",
                            "prn",
                            "tapering",
                            "every_other_day",
                        ],
                        Some("daily"),
                    )?,
                );
            }
            fields
        }
        "person_medications" => {
            let mut fields = copy_fields(
                row,
                &[
                    "dose_amount",
                    "dose_unit",
                    "max_daily_doses",
                    "min_hours_between_doses",
                    "active",
                    "notes",
                    "position",
                    "retired_at",
                ],
            );
            if let Some(value) = row.get("dose_cycle") {
                fields.insert(
                    "dose_cycle".to_owned(),
                    if value.is_null() {
                        Value::Null
                    } else {
                        enum_value(row, "dose_cycle", &["daily", "weekly", "monthly"], None)?
                    },
                );
            }
            if row.get("administration_kind").is_some() {
                fields.insert(
                    "administration_kind".to_owned(),
                    enum_value(
                        row,
                        "administration_kind",
                        &["routine", "as_needed"],
                        Some("as_needed"),
                    )?,
                );
            }
            fields
        }
        "medication_takes" => {
            let mut fields = copy_fields(
                row,
                &[
                    "client_uuid",
                    "taken_at",
                    "dose_amount",
                    "dose_unit",
                    "recorded_medication_name",
                    "recorded_alternate_stock",
                ],
            );
            let historical = match row.get("historical_entry") {
                None => false,
                Some(value) => value
                    .as_bool()
                    .ok_or_else(|| "historical_entry is invalid".to_owned())?,
            };
            if !validation::valid_recorded_stock(row) {
                return Err("recorded_alternate_stock is invalid".to_owned());
            }
            if !validation::valid_recorded_name(row) {
                return Err("recorded_medication_name is invalid".to_owned());
            }
            fields.insert("historical_entry".to_owned(), json!(historical));
            fields
        }
        "notification_preferences" => copy_fields(
            row,
            &[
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
        ),
        "medication_pause_periods" => {
            let mut fields = copy_fields(
                row,
                &["reason", "note", "started_at", "ended_at", "legacy_context"],
            );
            if !row["created_at"].is_null() {
                fields.insert("created_at".to_owned(), row["created_at"].clone());
            }
            fields.insert("imported_context".to_owned(), json!(true));
            fields.insert(
                "imported_actor_references".to_owned(),
                json!({
                    (RecordLink::RecordedBy.field()): row[RecordLink::RecordedBy.field()],
                    (RecordLink::ResumedBy.field()): row[RecordLink::ResumedBy.field()],
                }),
            );
            fields
        }
        "dose_occurrences" => {
            let mut fields = copy_fields(
                row,
                &[
                    "window_starts_on",
                    "window_ends_on",
                    "position",
                    "scheduled_at",
                    "outcome",
                    "reason",
                    "note",
                    "resolved_at",
                ],
            );
            if row.get("outcome").is_some() {
                fields.insert(
                    "resolved_by_membership_id".to_owned(),
                    if row["outcome"] == "open" {
                        Value::Null
                    } else {
                        json!(tenant.membership().id)
                    },
                );
            }
            fields
        }
        "health_events" => {
            let mut fields = copy_fields(
                row,
                &[
                    "title",
                    "notes",
                    "started_on",
                    "ended_on",
                    "started_time",
                    "ended_time",
                    "time_zone",
                    "clinician_name",
                    "practice_name",
                    "source",
                    "action_taken",
                ],
            );
            if row.get("tags").is_some_and(|v| !v.is_null()) {
                fields.insert("tags".to_owned(), row["tags"].clone());
            }
            if row.get("medical_help_sought").is_some_and(|v| !v.is_null()) {
                fields.insert(
                    "medical_help_sought".to_owned(),
                    row["medical_help_sought"].clone(),
                );
            }
            fields.insert(
                "event_kind".to_owned(),
                enum_value(
                    row,
                    "event_kind",
                    &["illness", "suspected_side_effect"],
                    None,
                )?,
            );
            if let Some(value) = row.get("severity") {
                fields.insert(
                    "severity".to_owned(),
                    if value.is_null() {
                        Value::Null
                    } else {
                        enum_value(row, "severity", &["mild", "moderate", "severe"], None)?
                    },
                );
            }
            fields
        }
        "conditions" => {
            let mut fields = copy_fields(
                row,
                &[
                    "title",
                    "started_on",
                    "ended_on",
                    "diagnostic_source",
                    "consulted_on",
                    "service_type",
                    "clinician_name",
                    "practice_name",
                    "notes",
                ],
            );
            fields.insert(
                "activity_status".to_owned(),
                enum_value(
                    row,
                    "activity_status",
                    &["active", "in_remission", "resolved", "ruled_out"],
                    Some("active"),
                )?,
            );
            fields.insert(
                "certainty".to_owned(),
                enum_value(
                    row,
                    "certainty",
                    &["suspected", "reported", "confirmed"],
                    Some("suspected"),
                )?,
            );
            fields.insert(
                "provenance".to_owned(),
                enum_value(
                    row,
                    "provenance",
                    &[
                        "patient_reported",
                        "carer_reported",
                        "clinician_documented",
                        "imported",
                    ],
                    Some("imported"),
                )?,
            );
            fields
        }
        "health_event_entries" => {
            let mut fields = copy_fields(
                row,
                &[
                    "occurred_on",
                    "occurred_time",
                    "time_zone",
                    "title",
                    "measurement_kind",
                    "measurement_value",
                    "measurement_unit",
                    "measurement_source",
                    "contact_kind",
                    "clinician_name",
                    "practice_name",
                    "action_taken",
                    "source",
                ],
            );
            if let Some(action) = row.get("care_action") {
                for key in ["jurisdiction", "code", "display"] {
                    fields.insert(format!("action_{key}"), action[key].clone());
                }
            }
            fields.insert(
                "body".to_owned(),
                json!(row["body"].as_str().unwrap_or_default()),
            );
            if row.get("tags").is_some_and(|v| !v.is_null()) {
                fields.insert("tags".to_owned(), row["tags"].clone());
            }
            if !row["created_at"].is_null() {
                fields.insert("created_at".to_owned(), row["created_at"].clone());
            }
            fields.insert(
                "entry_kind".to_owned(),
                enum_value(
                    row,
                    "entry_kind",
                    &["note", "observation", "care_contact"],
                    None,
                )?,
            );
            if let Some(value) = row.get("severity") {
                fields.insert(
                    "severity".to_owned(),
                    if value.is_null() {
                        Value::Null
                    } else {
                        enum_value(row, "severity", &["mild", "moderate", "severe"], None)?
                    },
                );
            }
            fields
        }
        "health_event_conditions" => copy_fields(row, &["notes"]),
        "health_event_relations" => {
            let mut fields = Map::new();
            fields.insert(
                "relation_kind".to_owned(),
                enum_value(
                    row,
                    "relation_kind",
                    &["previous_episode", "follow_up", "related"],
                    None,
                )?,
            );
            fields
        }
        "health_event_dose_links" => copy_fields(row, &["reason"]),
        _ => return Err("Unsupported portable record type".to_owned()),
    };
    for &link in record_links(kind) {
        if let Some((target, column)) = link.foreign_key() {
            let field = link.field();
            if !link.required_for(kind) && row.get(field).is_none() {
                continue;
            }
            let value = match row[field].as_str() {
                Some(portable_id) => index
                    .get(target, portable_id)
                    .map(|id| json!(id))
                    .ok_or_else(|| format!("{field} references unknown {target} portable ID"))?,
                None if link.required_for(kind) && row[field].is_null() => {
                    return Err(format!("{field} is required"));
                }
                None if row[field].is_null() => Value::Null,
                _ => return Err(format!("{field} must be a portable ID")),
            };
            fields.insert(column.to_owned(), value);
        } else if matches!(link, RecordLink::Source) {
            let (source, portable_id) =
                source_link(row).ok_or("Unsupported medication source type")?;
            let id = index
                .get(source.target(), portable_id)
                .ok_or(match source {
                    SourceKind::Schedule => "Unknown schedule source",
                    SourceKind::PersonMedication => "Unknown person medication source",
                })?;
            for candidate in SourceKind::ALL {
                fields.insert(
                    candidate.column().to_owned(),
                    if candidate == source {
                        json!(id)
                    } else {
                        Value::Null
                    },
                );
            }
        }
    }
    if kind != "people" {
        fields.insert(
            "household_id".to_owned(),
            json!(tenant.scope().household_id),
        );
    }
    if !matches!(
        kind,
        "health_event_conditions" | "health_event_relations" | "health_event_dose_links"
    ) {
        fields.insert("portable_id".to_owned(), row["portable_id"].clone());
    }
    Ok(fields)
}

pub(super) fn record_person<'a>(
    kind: &str,
    row: &'a Value,
    plan: &'a ImportPlan,
    index: &'a ExistingIndex,
) -> Option<&'a str> {
    if kind == "people" {
        return row["portable_id"].as_str();
    }
    if let Some(person) = row[RecordLink::Person.field()].as_str() {
        return Some(person);
    }
    if record_links(kind)
        .iter()
        .any(|link| matches!(link, RecordLink::Source))
    {
        let (source, source_id) = source_link(row)?;
        let source_kind = source.target();
        return plan
            .row(source_kind, source_id)
            .and_then(|source| source[RecordLink::Person.field()].as_str())
            .or_else(|| index.owner(source_kind, source_id));
    }
    None
}
