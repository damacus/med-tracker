use super::*;
use serde::Serialize;

pub(super) struct Context {
    pub(super) person_name: String,
    pub(super) medication_id: i64,
    pub(super) source: Source,
    pub(super) medications: browser_query::DoseStockCards,
    pub(super) locale: &'static str,
    pub(super) labels: Value,
}

#[derive(Serialize)]
pub(super) struct Source {
    pub(super) dose_unit: Option<String>,
    pub(super) can_manage: bool,
    pub(super) can_record: bool,
}

pub(super) fn index(
    context: Context,
    rows: Vec<BrowserDoseOccurrence>,
    query: &dose_occurrences::RangeQuery,
    zone: chrono_tz::Tz,
    draft: Option<&HashMap<String, String>>,
    error: Option<&OperationError>,
) -> Value {
    let mut data = browser::rendering::appearance_context();
    let labels = context.labels;
    let ui = &labels["dose_records"];
    data["ui"] = ui.clone();
    data["outcomes"] = labels["dose_outcomes"].clone();
    data["reasons"] = labels["dashboard"]["outcomes"]["reasons"].clone();
    data["lang"] = json!(context.locale);
    data["title"] = json!(
        ui["title"]
            .as_str()
            .unwrap_or("Dose records for %{name}")
            .replace("%{name}", &context.person_name)
    );
    data["source"] = json!(context.source);
    data["medication_name"] = json!(
        context
            .medications
            .original_name
            .as_deref()
            .unwrap_or("Medication")
    );
    data["person_name"] = json!(context.person_name);
    data["medications"] = Value::Array(
        context
            .medications
            .choices
            .into_iter()
            .map(|choice| {
                let unit = &choice.medication.unit;
                let quantity = choice.medication.quantity.as_deref();
                json!({
                    "id": choice.medication.id.to_string(),
                    "name": choice.medication.name,
                    "quantity": quantity,
                    "unit": quantity.map(|amount| browser::rendering::unit_label(unit, amount)),
                    "location": choice.location_name,
                })
            })
            .collect(),
    );
    data["start_date"] = json!(query.start_date);
    data["end_date"] = json!(query.end_date);
    let mut errors = match error {
        Some(OperationError::Validation { details }) => {
            details.get("errors").cloned().unwrap_or(json!({}))
        }
        _ => json!({}),
    };
    let localised = context.locale != "en";
    if localised && let Some(fields) = errors.as_object_mut() {
        for (field, messages) in fields {
            let key = match field.as_str() {
                "dose_amount" => "amount_error",
                "taken_at" => "time_error",
                "taken_from_medication_id" => "stock_error",
                "date_range" => "range_hint",
                _ => "invalid",
            };
            *messages = json!([ui[key]]);
        }
    }
    let message = error.map(|error| match error {
        OperationError::Conflict { code, .. } if code == "sync_conflict" => {
            ui["conflict"].as_str().unwrap_or_default().to_owned()
        }
        OperationError::Conflict { code, .. } if code == "precondition_required" => {
            ui["review"].as_str().unwrap_or_default().to_owned()
        }
        OperationError::Validation { details } if details["code"] == "invalid_occurrence" => {
            ui["unavailable"].as_str().unwrap_or_default().to_owned()
        }
        OperationError::Validation { .. } => ui["invalid"].as_str().unwrap_or_default().to_owned(),
        _ if localised => ui["invalid"].as_str().unwrap_or_default().to_owned(),
        _ => browser_forms::message(error),
    });
    data["error"] = json!(message);
    data["range_invalid"] = json!(errors.get("date_range").is_some());
    let source_medication_id = context.medication_id.to_string();
    let timestamp_format = if localised {
        "%Y-%m-%d, %H:%M:%S %Z"
    } else {
        "%d %b %Y, %H:%M:%S %Z"
    };
    let display_time = |timestamp: Option<&str>| {
        timestamp
            .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
            .map(|time| {
                time.with_timezone(&zone)
                    .format(timestamp_format)
                    .to_string()
            })
    };
    data["rows"] = Value::Array(
        rows.into_iter()
            .map(|row| {
                let occurrence = &row.occurrence;
                let mut fields = forms::defaults(&row, &source_medication_id, zone);
                let matches =
                    draft.is_some_and(|draft| browser_forms::field(draft, "key") == occurrence.key);
                let mut rendered = json!(row);
                if let (Some(amount), Some(unit)) = (&row.prescribed_amount, &row.prescribed_unit) {
                    rendered["prescribed_unit"] =
                        json!(browser::rendering::unit_label(unit, amount));
                }
                rendered["scheduled_at_display"] =
                    json!(display_time(occurrence.scheduled_at.as_deref()));
                rendered["resolved_at_display"] =
                    json!(display_time(occurrence.resolved_at.as_deref()));
                if matches && let Some(draft) = draft {
                    if occurrence.outcome == "taken"
                        && browser_forms::field(draft, "intent") == "take"
                        && let Some(amount) = draft
                            .get("dose_amount")
                            .filter(|amount| !amount.trim().is_empty())
                    {
                        rendered["unsaved_amount"] = json!(amount);
                    }
                    fields.extend(draft.clone());
                    fields.insert("key".into(), occurrence.key.clone());
                    fields.insert("etag".into(), occurrence.etag.clone().unwrap_or_default());
                }
                rendered["draft"] = json!(fields);
                rendered["errors"] = if matches { errors.clone() } else { json!({}) };
                rendered["error"] = if matches { json!(message) } else { Value::Null };
                rendered["open_action"] = if matches {
                    json!(draft.and_then(|draft| draft.get("intent")))
                } else {
                    Value::Null
                };
                rendered
            })
            .collect::<Vec<_>>(),
    );
    data["errors"] = errors;
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::dose_occurrences::DoseOccurrence;

    fn context(locale: &'static str) -> Context {
        Context {
            person_name: "Synthetic adult".into(),
            medication_id: 1,
            source: Source {
                dose_unit: None,
                can_manage: false,
                can_record: false,
            },
            medications: browser_query::DoseStockCards {
                original_name: None,
                choices: Vec::new(),
            },
            locale,
            labels: report_pdf::translations(locale).unwrap(),
        }
    }

    fn occurrence(scheduled: &str, resolved: Option<&str>) -> BrowserDoseOccurrence {
        let date = chrono::NaiveDate::from_ymd_opt(2026, 1, 6).unwrap();
        BrowserDoseOccurrence {
            occurrence: DoseOccurrence {
                key: "synthetic-dose".into(),
                source_type: "schedule",
                source_id: 1,
                source_portable_id: "synthetic-schedule".into(),
                window_starts_on: date,
                window_ends_on: date,
                position: 1,
                scheduled_at: Some(scheduled.into()),
                outcome: "open".into(),
                expected: true,
                due: true,
                reason: None,
                note: None,
                resolved_at: resolved.map(str::to_owned),
                medication_take_id: None,
                etag: None,
            },
            prescribed_amount: Some("2".into()),
            prescribed_unit: None,
        }
    }

    #[test]
    fn non_english_dates_do_not_include_english_month_names() {
        for locale in ["es", "pt", "cy", "ga"] {
            let rendered = index(
                context(locale),
                vec![occurrence("2026-01-06T23:30:00Z", None)],
                &dose_occurrences::RangeQuery::default(),
                chrono_tz::UTC,
                None,
                None,
            );
            assert_eq!(
                rendered["rows"][0]["scheduled_at_display"],
                "2026-01-06, 23:30:00 UTC"
            );
        }
    }

    #[test]
    fn occurrence_timestamps_use_account_zone_across_midnight() {
        let scheduled_at = "2026-10-06T23:30:00Z";
        let resolved_at = "2026-10-06T23:45:00Z";
        for (zone, scheduled, resolved) in [
            (
                chrono_tz::UTC,
                "06 Oct 2026, 23:30:00 UTC",
                "06 Oct 2026, 23:45:00 UTC",
            ),
            (
                chrono_tz::Europe::London,
                "07 Oct 2026, 00:30:00 BST",
                "07 Oct 2026, 00:45:00 BST",
            ),
        ] {
            let rendered = index(
                context("en"),
                vec![occurrence(scheduled_at, Some(resolved_at))],
                &dose_occurrences::RangeQuery::default(),
                zone,
                None,
                None,
            );
            assert_eq!(rendered["rows"][0]["scheduled_at_display"], scheduled);
            assert_eq!(rendered["rows"][0]["resolved_at_display"], resolved);
            assert_eq!(rendered["rows"][0]["scheduled_at"], scheduled_at);
            assert_eq!(rendered["rows"][0]["resolved_at"], resolved_at);
        }
    }
}
