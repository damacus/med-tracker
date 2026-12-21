use super::links::{RecordLink, SOURCE_TYPE, SourceKind};
use super::*;

pub(super) fn decimal(value: &Value) -> Option<Decimal> {
    match value {
        Value::Number(number) => Decimal::from_str(&number.to_string()).ok(),
        Value::String(text) => Decimal::from_str(text).ok(),
        _ => None,
    }
}

fn validate_episode_entry(object: &Map<String, Value>, label: &str, errors: &mut Vec<String>) {
    use crate::models::care::health_events::{care_actions, entries};
    use crate::views::health_events::CareAction;

    if let Some(value) = object.get("care_action").filter(|value| !value.is_null()) {
        let valid = value.is_object()
            && serde_json::from_value::<CareAction>(value.clone()).is_ok_and(|action| {
                object.get("entry_kind").and_then(Value::as_str) == Some("care_contact")
                    && matches!(action.jurisdiction.as_str(), "neutral" | "uk")
                    && care_actions::codes(&action.jurisdiction).any(|code| code == action.code)
                    && !action.display.trim().is_empty()
                    && !action.display.chars().any(char::is_control)
                    && action.display.chars().count() <= 160
            });
        if !valid {
            errors.push(format!("{label}.care_action is invalid"));
        }
    }

    let attributes = object
        .iter()
        .filter(|(key, value)| {
            !(matches!(
                key.as_str(),
                "portable_id"
                    | "updated_at"
                    | "etag"
                    | "created_at"
                    | "person_portable_id"
                    | "health_event_portable_id"
                    | "care_action"
            ) || key.as_str() == "tags" && **value == Value::Null)
        })
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let validated = entries::parse_attributes(&attributes, true, false).and_then(|entry| {
        let kind = entry
            .entry_kind
            .ok_or_else(|| import_invalid("Entry kind missing"))?;
        entries::validate_entry_fields(kind, &entry)
    });
    if let Err(error) = validated {
        match error {
            OperationError::Validation { details } => {
                if let Some(fields) = details["errors"].as_object() {
                    errors.extend(
                        fields
                            .keys()
                            .map(|field| format!("{label}.{field} is invalid")),
                    );
                } else {
                    errors.push(format!("{label} is invalid"));
                }
            }
            _ => errors.push(format!("{label} is invalid")),
        }
    }
}

pub(super) fn valid_recorded_stock(row: &Value) -> bool {
    use crate::models::care::stock_identity::ExactProductIdentity;
    let Some(value) = row
        .get("recorded_alternate_stock")
        .filter(|value| !value.is_null())
    else {
        return true;
    };
    let Some(fields) = value.as_object() else {
        return false;
    };
    if fields.len() != 6
        || fields.values().any(|value| {
            value
                .as_str()
                .is_none_or(|text| text.trim().is_empty() || text.chars().any(char::is_control))
        })
    {
        return false;
    }
    let (Some(source), Some(stock), Some(product)) = (
        value["source_medication_portable_id"].as_str(),
        value["taken_from_medication_portable_id"].as_str(),
        ExactProductIdentity::from_parts(
            value["dmd_system"].as_str(),
            value["dmd_concept_class"].as_str(),
            value["dmd_code"].as_str(),
            value["dose_unit"].as_str(),
        ),
    ) else {
        return false;
    };
    source != stock
        && row["historical_entry"] != true
        && row["taken_from_medication_portable_id"] == stock
        && *value == product.recorded_alternate(source, stock)
}

pub(super) fn valid_recorded_name(row: &Value) -> bool {
    let Some(name) = row
        .get("recorded_medication_name")
        .filter(|name| !name.is_null())
    else {
        return true;
    };
    row["historical_entry"] != true
        && name
            .as_str()
            .is_some_and(|name| !name.trim().is_empty() && !name.chars().any(char::is_control))
}

pub(super) fn validate_row(kind: &str, index: usize, row: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    let object = row.as_object().expect("validated object");
    let label = format!("{kind}[{index}]");
    if kind == "medication_takes" && !valid_recorded_stock(row) {
        errors.push(format!("{label}.recorded_alternate_stock is invalid"));
    }
    if kind == "medication_takes" && !valid_recorded_name(row) {
        errors.push(format!("{label}.recorded_medication_name is invalid"));
    }
    if let Some(slots) = object.get("dose_slot_times")
        && crate::models::care::dose_slots::portable::profile_times(slots).is_err()
    {
        errors.push(format!(
            "{label}.dose_slot_times must contain the four named slots as HH:MM or null"
        ));
    }
    if let Some(zone) = object.get("origin_time_zone")
        && zone
            .as_str()
            .and_then(|s| s.parse::<chrono_tz::Tz>().ok())
            .is_none()
    {
        errors.push(format!("{label}.origin_time_zone must be a named timezone"));
    }
    if let Some(timing) = object.get("slot_timing_history")
        && (object.get("origin_time_zone").is_none()
            || crate::models::care::dose_slots::portable::check_snapshots(
                timing,
                &row["schedule_config"],
            )
            .is_err())
    {
        errors.push(format!("{label}.slot_timing_history must be a chronological history ending at the current times with an origin time zone"));
    }
    if let Some(value) = object.get("schedule_reminder_overrides")
        && !value.as_object().is_some_and(|overrides| {
            overrides.iter().all(|(id, enabled)| {
                crate::models::care::valid_identifier(id) && enabled.is_boolean()
            })
        })
    {
        errors.push(format!("{label}.schedule_reminder_overrides is invalid"));
    }
    if let Some(zone) = object.get("time_zone").filter(|value| !value.is_null())
        && zone
            .as_str()
            .and_then(|s| s.parse::<chrono_tz::Tz>().ok())
            .is_none()
    {
        errors.push(format!("{label}.time_zone must be a named timezone"));
    }
    if let Some(tags) = object.get("tags").filter(|value| !value.is_null()) {
        let valid = tags.as_array().is_some_and(|items| {
            items.len() <= 20
                && items.iter().all(|item| {
                    item.as_str()
                        .map(str::trim)
                        .is_some_and(|s| !s.is_empty() && s.chars().count() <= 64)
                })
        });
        if !valid {
            errors.push(format!("{label}.tags is invalid"));
        }
    }
    for field in [
        "name",
        "title",
        "unit",
        "frequency",
        "dose_unit",
        SOURCE_TYPE,
        "person_type",
        "administration_kind",
        "event_kind",
        "entry_kind",
        "relation_kind",
        "activity_status",
        "certainty",
        "provenance",
        "service_type",
        "reason",
        "outcome",
    ] {
        if let Some(value) = object.get(field)
            && !value.is_null()
            && value.as_str().is_none_or(|text| text.trim().is_empty())
        {
            errors.push(format!("{label}.{field} must be nonblank text"));
        }
    }
    for field in [
        "enabled",
        "dose_due_enabled",
        "missed_dose_enabled",
        "low_stock_enabled",
        "private_text_enabled",
        "has_capacity",
        "active",
        "default_for_adults",
        "default_for_children",
        "legacy_context",
        "ongoing",
        "medical_help_sought",
    ] {
        if let Some(value) = object.get(field)
            && !value.is_boolean()
        {
            errors.push(format!("{label}.{field} must be a boolean"));
        }
    }
    for field in [
        "amount",
        "dose_amount",
        "current_supply",
        "reorder_threshold",
        "default_min_hours_between_doses",
    ] {
        if let Some(value) = object.get(field).filter(|value| !value.is_null()) {
            let valid = decimal(value).is_some_and(|number| {
                if matches!(field, "amount" | "dose_amount") {
                    number > Decimal::ZERO
                } else {
                    number >= Decimal::ZERO
                }
            });
            if !valid {
                errors.push(format!(
                    "{label}.{field} must be a valid nonnegative amount"
                ));
            }
        }
    }
    for field in [
        "default_max_daily_doses",
        "max_daily_doses",
        "min_hours_between_doses",
        "position",
    ] {
        if let Some(value) = object.get(field).filter(|value| !value.is_null()) {
            let valid = value.as_i64().is_some_and(|number| {
                if field == "position" && kind != "dose_occurrences" {
                    true
                } else if field == "min_hours_between_doses" {
                    number >= 0
                } else {
                    number > 0
                }
            });
            if !valid {
                errors.push(format!("{label}.{field} must be a valid integer"));
            }
        }
    }
    for field in [
        "date_of_birth",
        "start_date",
        "end_date",
        "started_on",
        "ended_on",
        "consulted_on",
        "window_starts_on",
        "window_ends_on",
        "occurred_on",
    ] {
        if let Some(value) = object.get(field).filter(|value| !value.is_null())
            && value
                .as_str()
                .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok())
                .is_none()
        {
            errors.push(format!("{label}.{field} must be an ISO date"));
        }
    }
    for field in [
        "retired_at",
        "taken_at",
        "started_at",
        "ended_at",
        "scheduled_at",
        "resolved_at",
        "created_at",
    ] {
        if let Some(value) = object.get(field).filter(|value| !value.is_null())
            && value
                .as_str()
                .and_then(|time| DateTime::parse_from_rfc3339(time).ok())
                .is_none()
        {
            errors.push(format!("{label}.{field} must be an ISO timestamp"));
        }
    }
    for field in [
        "morning_time",
        "afternoon_time",
        "evening_time",
        "night_time",
        "started_time",
        "ended_time",
        "occurred_time",
    ] {
        if let Some(value) = object.get(field).filter(|value| !value.is_null())
            && value
                .as_str()
                .and_then(|time| {
                    NaiveTime::parse_from_str(time, "%H:%M:%S")
                        .or_else(|_| NaiveTime::parse_from_str(time, "%H:%M"))
                        .ok()
                })
                .is_none()
        {
            errors.push(format!("{label}.{field} must be a time"));
        }
    }
    for (field, choices) in [
        ("person_type", &["adult", "minor", "dependent_adult"][..]),
        (
            "default_schedule_type",
            &[
                "daily",
                "multiple_daily",
                "weekly",
                "specific_dates",
                "prn",
                "tapering",
                "every_other_day",
            ][..],
        ),
        (
            "schedule_type",
            &[
                "daily",
                "multiple_daily",
                "weekly",
                "specific_dates",
                "prn",
                "tapering",
                "every_other_day",
            ][..],
        ),
        ("dose_cycle", &["daily", "weekly", "monthly"][..]),
        ("default_dose_cycle", &["daily", "weekly", "monthly"][..]),
        ("administration_kind", &["routine", "as_needed"][..]),
        ("event_kind", &["illness", "suspected_side_effect"][..]),
        ("severity", &["mild", "moderate", "severe"][..]),
        (
            "activity_status",
            &["active", "in_remission", "resolved", "ruled_out"][..],
        ),
        ("certainty", &["suspected", "reported", "confirmed"][..]),
        (
            "provenance",
            &[
                "patient_reported",
                "carer_reported",
                "clinician_documented",
                "imported",
            ][..],
        ),
        ("diagnostic_source", &["unknown", "consultation"][..]),
        ("entry_kind", &["note", "observation", "care_contact"][..]),
        (
            "relation_kind",
            &["previous_episode", "follow_up", "related"][..],
        ),
        (
            "source",
            &[
                "patient",
                "carer",
                "clinician",
                "pharmacy",
                "device",
                "imported",
            ][..],
        ),
    ] {
        if let Some(value) = object.get(field).filter(|value| !value.is_null())
            && value.as_str().is_none_or(|value| !choices.contains(&value))
        {
            errors.push(format!("{label}.{field} is unsupported"));
        }
    }
    if let Some(value) = object.get(SOURCE_TYPE).filter(|value| !value.is_null())
        && value.as_str().and_then(SourceKind::parse).is_none()
    {
        errors.push(format!("{label}.{SOURCE_TYPE} is unsupported"));
    }
    if let Some(name) = row["name"].as_str()
        && name.trim().is_empty()
    {
        errors.push(format!("{label}.name is required"));
    }
    if let Some(email) = row["email"].as_str().filter(|email| !email.is_empty())
        && (email.contains(char::is_whitespace)
            || email.split('@').count() != 2
            || !email
                .split('@')
                .nth(1)
                .is_some_and(|domain| domain.contains('.')))
    {
        errors.push(format!("{label}.email is invalid"));
    }
    if let Some(barcode) = row["barcode"].as_str().filter(|value| !value.is_empty())
        && (!matches!(barcode.len(), 13 | 14) || !barcode.bytes().all(|byte| byte.is_ascii_digit()))
    {
        errors.push(format!("{label}.barcode is invalid"));
    }
    if let Some(category) = row["category"].as_str().filter(|value| !value.is_empty()) {
        const CATEGORIES: &[&str] = &[
            "Analgesic",
            "Antibiotic",
            "Anticoagulant",
            "Anticonvulsant",
            "Antidepressant",
            "Antidiabetic",
            "Antiemetic",
            "Antifungal",
            "Antihistamine",
            "Antihypertensive",
            "Anti-Inflammatory",
            "Antiparasitic",
            "Antipsychotic",
            "Antiviral",
            "Anxiolytic",
            "Cardiovascular",
            "Cholesterol",
            "Contraceptive",
            "Dermatological",
            "Gastrointestinal",
            "Hormonal",
            "Immunosuppressant",
            "Migraine",
            "Mineral",
            "Muscle Relaxant",
            "Neurological",
            "Oncology",
            "Ophthalmic",
            "Osmotic Laxative",
            "Opioid",
            "Osteoporosis",
            "Respiratory",
            "Sleep Aid",
            "Smoking Cessation",
            "Supplement",
            "Thyroid",
            "Urological",
            "Vitamin",
            "Weight Management",
        ];
        if !CATEGORIES.contains(&category) {
            errors.push(format!("{label}.category is unsupported"));
        }
    }
    if let Some(unit) = row["dose_unit"].as_str().filter(|value| !value.is_empty())
        && ![
            "tablet", "capsule", "gummy", "mg", "ml", "g", "mcg", "IU", "spray", "drop", "sachet",
            "pad",
        ]
        .contains(&unit)
    {
        errors.push(format!("{label}.dose_unit is unsupported"));
    }
    if row["dmd_code"]
        .as_str()
        .is_some_and(|value| !value.is_empty())
        && row["dmd_system"].as_str().is_none_or(str::is_empty)
    {
        errors.push(format!("{label}.dmd_system is required with dmd_code"));
    }
    if kind == "people"
        && let Some(date) = row["date_of_birth"]
            .as_str()
            .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok())
    {
        let today = Utc::now().date_naive();
        let age = today.year()
            - date.year()
            - i32::from((today.month(), today.day()) < (date.month(), date.day()));
        if (age < 18 && row["person_type"] == "dependent_adult")
            || (age >= 18 && row["person_type"] == "minor")
        {
            errors.push(format!("{label}.person_type does not match age"));
        }
    }
    if matches!(kind, "schedules" | "person_medications")
        && let (Some(start), Some(end)) = (
            row["start_date"]
                .as_str()
                .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()),
            row["end_date"]
                .as_str()
                .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()),
        )
        && end < start
    {
        errors.push(format!("{label}.end_date must follow start_date"));
    }
    if matches!(kind, "health_events" | "conditions")
        && let (Some(start), Some(end)) = (
            row["started_on"]
                .as_str()
                .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()),
            row["ended_on"]
                .as_str()
                .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()),
        )
    {
        if end < start {
            errors.push(format!("{label}.ended_on must follow started_on"));
        } else if kind == "health_events"
            && start == end
            && let (Some(st), Some(et)) = (
                row["started_time"].as_str().and_then(|t| {
                    NaiveTime::parse_from_str(t, "%H:%M:%S")
                        .or_else(|_| NaiveTime::parse_from_str(t, "%H:%M"))
                        .ok()
                }),
                row["ended_time"].as_str().and_then(|t| {
                    NaiveTime::parse_from_str(t, "%H:%M:%S")
                        .or_else(|_| NaiveTime::parse_from_str(t, "%H:%M"))
                        .ok()
                }),
            )
            && et < st
        {
            errors.push(format!("{label}.ended_time must follow started_time"));
        }
    }
    if kind == "health_event_entries" {
        validate_episode_entry(object, &label, &mut errors);
    }
    if kind == "health_event_relations"
        && let (Some(left), Some(right)) = (
            row[RecordLink::HealthEvent.field()].as_str(),
            row[RecordLink::RelatedHealthEvent.field()].as_str(),
        )
        && left == right
    {
        errors.push(format!("{label} cannot relate an episode to itself"));
    }
    if kind == "dose_occurrences" {
        let outcome = row["outcome"].as_str().unwrap_or_default();
        if !["open", "taken", "not_taken"].contains(&outcome) {
            errors.push(format!("{label}.outcome is unsupported"));
        }
        if outcome == "open"
            && ["reason", "note", "resolved_at", RecordLink::Take.field()]
                .iter()
                .any(|field| !row[*field].is_null())
        {
            errors.push(format!("{label} has invalid open outcome fields"));
        }
        if RecordLink::Take.required_for_occurrence(outcome)
            && row[RecordLink::Take.field()].is_null()
        {
            errors.push(format!("{label}.medication_take_portable_id is required"));
        }
        if outcome != "open" && row["resolved_at"].is_null() {
            errors.push(format!("{label}.resolved_at is required"));
        }
    }
    if kind == "medication_pause_periods" {
        let reason = row["reason"].as_str().unwrap_or_default();
        if ![
            "out_of_supply",
            "temporarily_not_needed",
            "clinician_advice",
            "side_effects",
            "other",
            "reason_not_recorded",
        ]
        .contains(&reason)
        {
            errors.push(format!("{label}.reason is unsupported"));
        }
        let legacy = row["legacy_context"].as_bool().unwrap_or(false);
        if legacy != (reason == "reason_not_recorded") {
            errors.push(format!("{label}.legacy_context does not match reason"));
        }
        if !legacy && row["started_at"].is_null() {
            errors.push(format!("{label}.started_at is required"));
        }
    }
    if matches!(kind, "health_events" | "conditions")
        && let (Some(start), Some(end)) = (
            row["started_on"]
                .as_str()
                .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()),
            row["ended_on"]
                .as_str()
                .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()),
        )
    {
        if end < start {
            errors.push(format!("{label}.ended_on must follow started_on"));
        } else if kind == "health_events"
            && start == end
            && let (Some(st), Some(et)) = (
                row["started_time"].as_str().and_then(|t| {
                    NaiveTime::parse_from_str(t, "%H:%M:%S")
                        .or_else(|_| NaiveTime::parse_from_str(t, "%H:%M"))
                        .ok()
                }),
                row["ended_time"].as_str().and_then(|t| {
                    NaiveTime::parse_from_str(t, "%H:%M:%S")
                        .or_else(|_| NaiveTime::parse_from_str(t, "%H:%M"))
                        .ok()
                }),
            )
            && et < st
        {
            errors.push(format!("{label}.ended_time must follow started_time"));
        }
    }
    if kind == "health_event_relations"
        && let (Some(left), Some(right)) = (
            row[RecordLink::HealthEvent.field()].as_str(),
            row[RecordLink::RelatedHealthEvent.field()].as_str(),
        )
        && left == right
    {
        errors.push(format!("{label} cannot relate an episode to itself"));
    }
    if kind == "dose_occurrences" {
        if let Some(reason) = row["reason"].as_str()
            && ![
                "refused",
                "unwell",
                "asleep",
                "medicine_unavailable",
                "clinician_advice",
                "other",
            ]
            .contains(&reason)
        {
            errors.push(format!("{label}.reason is unsupported"));
        }
        if row["note"]
            .as_str()
            .is_some_and(|note| note.chars().count() > 2000)
        {
            errors.push(format!("{label}.note is too long"));
        }
        if row["outcome"] == "taken" && (!row["reason"].is_null() || !row["note"].is_null()) {
            errors.push(format!("{label} has invalid taken outcome fields"));
        }
        if let (Some(start), Some(end)) = (
            row["window_starts_on"]
                .as_str()
                .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()),
            row["window_ends_on"]
                .as_str()
                .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()),
        ) && end < start
        {
            errors.push(format!(
                "{label}.window_ends_on must follow window_starts_on"
            ));
        }
    }
    errors
}
