use crate::models::care::reports::{
    GpHistoryReport, MedicationReviewReport, OrdinaryHistoryReport,
    measurement::Report as MeasurementReport,
};
use loco_rs::controller::views::{ViewRenderer, engines::TeraView};
use serde::Serialize;
use serde_json::{Value, json};
use sghtmltopdf::{Converter, with_render_stack};
use std::path::PathBuf;
use std::sync::OnceLock;

mod weekly_weight;

#[derive(Clone, Copy)]
pub enum Kind {
    GpHistory,
    OrdinaryHistory,
    MedicationReview,
    Measurements,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Document {
    Gp(GpHistoryReport),
    Ordinary(OrdinaryHistoryReport),
    Review(MedicationReviewReport),
    Measurements(MeasurementReport),
}

impl Document {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Gp(_) => Kind::GpHistory,
            Self::Ordinary(_) => Kind::OrdinaryHistory,
            Self::Review(_) => Kind::MedicationReview,
            Self::Measurements(_) => Kind::Measurements,
        }
    }
}

impl Kind {
    fn title_key(self) -> &'static str {
        match self {
            Self::GpHistory => "reports.health_history.title",
            Self::OrdinaryHistory => "reports.health_history.title",
            Self::MedicationReview => "reports.medication_review.title",
            Self::Measurements => "measurements.measurement_report",
        }
    }

    fn subject_key(self) -> &'static str {
        match self {
            Self::GpHistory | Self::OrdinaryHistory | Self::Measurements => {
                "reports.health_history.disclaimer.entered_information"
            }
            Self::MedicationReview => "reports.medication_review.boundary",
        }
    }

    fn template(self) -> &'static str {
        match self {
            Self::GpHistory => "reports/gp_history.html",
            Self::OrdinaryHistory => "reports/ordinary_history.html",
            Self::MedicationReview => "reports/medication_review.html",
            Self::Measurements => "reports/measurement-pdf.html",
        }
    }
}

#[derive(Debug)]
pub enum RenderError {
    Font,
    Locale,
    Template,
    Engine,
}

pub fn locale(value: &str) -> &'static str {
    value
        .split(',')
        .filter_map(|part| {
            let mut pieces = part.trim().split(';');
            let primary = pieces
                .next()?
                .trim()
                .split(['-', '_'])
                .next()?
                .to_ascii_lowercase();
            let language = match primary.as_str() {
                "cy" => "cy",
                "ga" => "ga",
                "pt" => "pt",
                "es" => "es",
                "en" => "en",
                _ => return None,
            };
            let quality = pieces
                .find_map(|piece| {
                    piece
                        .trim()
                        .strip_prefix("q=")
                        .and_then(|value| value.parse::<f32>().ok())
                })
                .unwrap_or(1.0);
            (quality > 0.0 && quality <= 1.0).then_some((language, quality))
        })
        .reduce(|left, right| if right.1 > left.1 { right } else { left })
        .map_or("en", |(language, _)| language)
}

#[cfg(test)]
mod locale_tests {
    use super::Document;
    use super::{locale, localize_report, shared_translations, translations};
    use crate::models::care::reports::{
        GpHistoryReport, GpPerson, MedicationReviewReport, ReportUtc, ReviewPerson, ReviewPromptRow,
    };
    use chrono::{NaiveDate, Utc};
    use serde_json::Value;
    use serde_json::json;
    use std::collections::BTreeSet;

    pub(super) fn gp_fixture() -> GpHistoryReport {
        GpHistoryReport {
            person: GpPerson {
                id: 1,
                name: "Example person".into(),
                date_of_birth: None,
            },
            start_date: NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
            end_date: NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
            generated_at: ReportUtc(
                NaiveDate::from_ymd_opt(2026, 6, 30)
                    .unwrap()
                    .and_hms_opt(23, 30, 0)
                    .unwrap()
                    .and_utc(),
            ),
            current_medicines: Vec::new(),
            active_conditions: Vec::new(),
            linked_inactive_conditions: Vec::new(),
            chronology: Vec::new(),
            medication_takes: Vec::new(),
            weekly_weight: None,
            time_zone: Some("Europe/London".into()),
            include_medication_takes: Some(false),
            generated_label: None,
            reporting_period: None,
            birthday_label: None,
        }
    }

    fn legacy_prompt() -> ReviewPromptRow {
        ReviewPromptRow {
            id: 1,
            person_id: 1,
            primary_medication_id: 2,
            interacting_medication_id: 3,
            evidence_record_id: 4,
            primary_medication_name: "One".into(),
            interacting_medication_name: "Two".into(),
            evidence_source_name: "Legacy source".into(),
            evidence_source_url: "https://example.test/legacy".into(),
            evidence_source_version: "1".into(),
            matched_term: "legacy".into(),
            match_type: "unclassified_legacy".into(),
            source_instruction: "unclassified_legacy".into(),
            match_reason: "Legacy source".into(),
            evidence_text: "Legacy evidence".into(),
            etag: "fixture".into(),
            evidence_source_checked_on: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            evidence_source_effective_on: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            risk_level: "unknown".into(),
            match_confidence: "unknown".into(),
            status: "needs_review".into(),
            practitioner_name: None,
            practitioner_role: None,
            review_note: None,
            reviewed_on: None,
            reviewed_by_membership_id: None,
            updated_at: ReportUtc(Utc::now()),
            person_name: Some("Synthetic adult".into()),
            risk_label: None,
            confidence_label: None,
            status_label: None,
            match_type_label: None,
            source_instruction_label: None,
        }
    }

    fn leaf_paths(value: &Value, prefix: &str, paths: &mut BTreeSet<String>) {
        if let Some(object) = value.as_object() {
            for (key, value) in object {
                leaf_paths(value, &format!("{prefix}.{key}"), paths);
            }
        } else if let Some(values) = value.as_array() {
            assert!(
                !values.is_empty()
                    && values
                        .iter()
                        .all(|value| value.as_str().is_some_and(|text| !text.is_empty())),
                "{prefix}"
            );
            paths.insert(format!("{prefix}[{}]", values.len()));
        } else {
            assert!(
                value.as_str().is_some_and(|text| !text.is_empty()),
                "{prefix}"
            );
            paths.insert(prefix.to_owned());
        }
    }

    #[test]
    fn bundled_report_locales_have_the_same_required_labels() {
        let english = translations("en").unwrap();
        let groups = [
            "reports",
            "administration",
            "smart_insights",
            "health_events.kinds",
            "health_events.severities",
            "health_events.entries",
            "health_events.relations",
            "health_events.ai_summary",
            "conditions",
        ];
        for group in groups {
            let mut required = BTreeSet::new();
            let base = group
                .split('.')
                .fold(&english, |value, segment| &value[segment]);
            leaf_paths(base, group, &mut required);
            assert!(!required.is_empty(), "{group}");
            for language in ["cy", "ga", "pt", "es"] {
                let labels = translations(language).unwrap();
                let value = group
                    .split('.')
                    .fold(&labels, |value, segment| &value[segment]);
                let mut found = BTreeSet::new();
                leaf_paths(value, group, &mut found);
                assert_eq!(found, required, "{language} {group}");
            }
        }
    }

    #[test]
    fn selects_supported_language_from_weighted_accept_language_header() {
        assert_eq!(locale("cy;q=0.9,en;q=0.8"), "cy");
        assert_eq!(locale("fr,es;q=0.8,en;q=0.2"), "es");
        assert_eq!(locale("cy;q=0.9,en;q=0.9"), "cy");
        assert_eq!(locale("ES,en;q=0.1"), "es");
    }

    #[test]
    fn gp_generated_time_uses_the_accounts_local_date_and_zone() {
        let mut report = Document::Gp(gp_fixture());
        localize_report(&mut report, &translations("en").unwrap());
        let report = json!(report);
        assert!(
            report["generated_label"]
                .as_str()
                .unwrap()
                .contains("2026-07-01 00:30 BST")
        );
    }

    #[test]
    fn repeated_locale_lookups_share_the_translation_tree() {
        let first = shared_translations("en").unwrap();
        let second = shared_translations("en").unwrap();
        assert!(std::ptr::eq(&first["reports"], &second["reports"]));
    }

    #[test]
    fn embedded_translations_match_fresh_parses_and_are_independently_owned() {
        for (language, source) in [
            (
                "en",
                include_str!("../../../assets/reports/locales/en.yml.template"),
            ),
            (
                "cy",
                include_str!("../../../assets/reports/locales/cy.yml.template"),
            ),
            (
                "ga",
                include_str!("../../../assets/reports/locales/ga.yml.template"),
            ),
            (
                "pt",
                include_str!("../../../assets/reports/locales/pt.yml.template"),
            ),
            (
                "es",
                include_str!("../../../assets/reports/locales/es.yml.template"),
            ),
        ] {
            let expected: Value =
                serde_yaml_ng::from_str(&source.replace("PRODUCT_WORDMARK", crate::WORDMARK))
                    .unwrap();
            let mut labels = translations(language).unwrap();
            assert_eq!(labels, expected[language]);
            labels["reports"] = Value::Null;
            assert_eq!(translations(language).unwrap(), expected[language]);
        }
        assert_eq!(translations("unsupported").unwrap(), Value::Null);
    }

    #[test]
    fn review_html_renders_a_legacy_unclassified_match_without_dropping_the_report() {
        use loco_rs::controller::views::{ViewRenderer, engines::TeraView};
        let view = TeraView::build().unwrap();
        let labels = translations("en").unwrap();
        let mut report = Document::Review(MedicationReviewReport {
            person: ReviewPerson {
                id: None,
                name: "Synthetic adult".into(),
            },
            generated_at: ReportUtc(
                NaiveDate::from_ymd_opt(2026, 7, 1)
                    .unwrap()
                    .and_hms_opt(12, 0, 0)
                    .unwrap()
                    .and_utc(),
            ),
            prompts: vec![legacy_prompt()],
            people_count: Some(1),
            to_discuss: Some(1),
            reviewed: Some(0),
            time_zone: None,
            generated_label: None,
        });
        localize_report(&mut report, &labels);
        let report = json!(report);
        let html = view.render("reports/medication_review.html", json!({"lang":"en","title":"Medication review","labels":labels,"report":report,"page_counter_css":""}));
        assert!(
            html.is_ok(),
            "legacy review evidence should still render: {html:?}"
        );
    }
}

pub(crate) fn translations(locale: &str) -> Result<Value, RenderError> {
    shared_translations(locale).cloned()
}

pub(crate) fn shared_translations(locale: &str) -> Result<&'static Value, RenderError> {
    static ENGLISH: OnceLock<Option<Value>> = OnceLock::new();
    static WELSH: OnceLock<Option<Value>> = OnceLock::new();
    static IRISH: OnceLock<Option<Value>> = OnceLock::new();
    static PORTUGUESE: OnceLock<Option<Value>> = OnceLock::new();
    static SPANISH: OnceLock<Option<Value>> = OnceLock::new();

    let (cache, source) = match locale {
        "cy" => (
            &WELSH,
            include_str!(concat!(env!("OUT_DIR"), "/reports/locales/cy.yml")),
        ),
        "ga" => (
            &IRISH,
            include_str!(concat!(env!("OUT_DIR"), "/reports/locales/ga.yml")),
        ),
        "pt" => (
            &PORTUGUESE,
            include_str!(concat!(env!("OUT_DIR"), "/reports/locales/pt.yml")),
        ),
        "es" => (
            &SPANISH,
            include_str!(concat!(env!("OUT_DIR"), "/reports/locales/es.yml")),
        ),
        _ => (
            &ENGLISH,
            include_str!(concat!(env!("OUT_DIR"), "/reports/locales/en.yml")),
        ),
    };
    let all = cache
        .get_or_init(|| serde_yaml_ng::from_str(source).ok())
        .as_ref()
        .ok_or(RenderError::Locale)?;
    Ok(all.get(locale).unwrap_or(&Value::Null))
}

fn label(source: &Value, path: &str) -> String {
    path.split('.')
        .fold(source, |value, segment| &value[segment])
        .as_str()
        .unwrap_or(path)
        .to_owned()
}

fn interpolate(source: &Value, path: &str, values: &[(&str, &str)]) -> String {
    values
        .iter()
        .fold(label(source, path), |text, (key, value)| {
            text.replace(&format!("%{{{key}}}"), value)
        })
}

fn recorded_date(date: chrono::NaiveDate, time: Option<chrono::NaiveTime>) -> String {
    use chrono::Timelike;
    match time {
        None => date.to_string(),
        Some(clock) if clock.second() == 0 => format!("{date} {}", clock.format("%H:%M")),
        Some(clock) => format!("{date} {clock}"),
    }
}

fn localize_updates(event: &mut crate::models::care::reports::GpEvent, labels: &Value) {
    for entry in &mut event.entries {
        let title = entry.title.as_deref().map(str::trim);
        let body = entry.body.as_deref().map(str::trim);
        let labelled = [
            entry.action_taken.as_deref().map(str::trim),
            entry.measurement_kind.as_deref().map(str::trim),
            entry.care_action_display.as_deref().map(str::trim),
        ];
        if body == title || labelled.contains(&body) {
            entry.body = None;
        }
        if labelled.contains(&title) {
            entry.title = None;
        }
        let mut day = recorded_date(entry.occurred_on, entry.occurred_time);
        if entry.occurred_time.is_some()
            && let Some(zone) = &entry.time_zone
        {
            day.push(' ');
            day.push_str(zone);
        }
        let kind = match entry.contact_kind.as_deref() {
            Some(contact) => label(
                labels,
                &format!("health_events.entries.contact_kinds.{contact}"),
            ),
            None => label(
                labels,
                &format!("health_events.entries.kinds.{}", entry.entry_kind),
            ),
        };
        let mut heading = vec![day, kind];
        if let Some(severity) = entry.severity {
            heading.push(label(
                labels,
                &format!("health_events.severities.{severity}"),
            ));
        }
        if let Some(source) = &entry.source {
            heading.push(format!(
                "{}: {}",
                label(labels, "reports.health_history.gp.chronology.source"),
                label(labels, &format!("health_events.entries.sources.{source}"))
            ));
        }
        if let Some(source) = &entry.measurement_source {
            heading.push(format!(
                "{}: {}",
                label(labels, "health_events.entries.form.measurement_source"),
                label(
                    labels,
                    &format!("health_events.entries.measurement_sources.{source}")
                )
            ));
        }
        if let Some(display) = &entry.care_action_display {
            let mut caption = label(labels, "health_events.entries.care_actions.label");
            if entry.action_taken.as_deref().map(str::trim) == Some(display.trim()) {
                caption.push_str(" · ");
                caption.push_str(&label(labels, "health_events.entries.form.action_taken"));
                entry.action_taken = None;
            }
            heading.push(format!("{caption}: {display}"));
        }
        entry.heading = Some(heading.join(" · "));
    }
}

fn localize_report(report: &mut Document, labels: &Value) {
    let (generated_at, zone, review) = match report {
        Document::Gp(data) => (data.generated_at.0, data.time_zone.as_deref(), false),
        Document::Ordinary(data) => (data.generated_at.0, None, false),
        Document::Measurements(data) => {
            data.localize_groups(labels);
            return;
        }
        Document::Review(data) => (data.generated_at.0, data.time_zone.as_deref(), true),
    };
    let zone = zone
        .and_then(|name| name.parse::<chrono_tz::Tz>().ok())
        .unwrap_or(chrono_tz::UTC);
    let generated = generated_at
        .with_timezone(&zone)
        .format("%Y-%m-%d %H:%M %Z")
        .to_string();
    let key = if review {
        "reports.medication_review.generated_at"
    } else {
        "reports.health_history.generated_at"
    };
    let generated_label = interpolate(labels, key, &[("timestamp", &generated)]);
    match report {
        Document::Measurements(_) => {}
        Document::Ordinary(data) => {
            data.generated_label = Some(generated_label);
        }
        Document::Review(data) => {
            data.generated_label = Some(generated_label);
            let translations = &labels["reports"]["medication_review"];
            let translated = |group: &str, value: &str| {
                translations[group]
                    .get(value)
                    .and_then(Value::as_str)
                    .unwrap_or(value)
                    .to_owned()
            };
            for prompt in &mut data.prompts {
                prompt.risk_label = Some(translated("risk_levels", &prompt.risk_level));
                prompt.confidence_label =
                    Some(translated("confidence_levels", &prompt.match_confidence));
                prompt.status_label = Some(translated("statuses", &prompt.status));
                prompt.match_type_label = Some(translated("match_types", &prompt.match_type));
                prompt.source_instruction_label = Some(translated(
                    "source_instructions",
                    &prompt.source_instruction,
                ));
            }
        }
        Document::Gp(data) => {
            data.generated_label = Some(generated_label);
            data.reporting_period = Some(interpolate(
                labels,
                "reports.health_history.gp.reporting_period",
                &[
                    ("start_date", &data.start_date.to_string()),
                    ("end_date", &data.end_date.to_string()),
                ],
            ));
            let birthday = data.person.date_of_birth.map_or_else(
                || label(labels, "reports.health_history.gp.not_recorded"),
                |date| date.to_string(),
            );
            data.birthday_label = Some(interpolate(
                labels,
                "reports.health_history.gp.identity.date_of_birth",
                &[("date", &birthday)],
            ));
            if let Some(weeks) = &mut data.weekly_weight {
                for week in weeks {
                    week.period_label = Some(format!(
                        "{} – {}",
                        crate::views::local_date(week.start_date, labels),
                        crate::views::local_date(week.end_date, labels),
                    ));
                }
            }
            for event in &mut data.chronology {
                event.kind_label = Some(label(
                    labels,
                    &format!("health_events.kinds.{}", event.event_kind),
                ));
                let severity = event.severity.unwrap_or("");
                event.severity_label = Some(label(
                    labels,
                    &format!("health_events.severities.{severity}"),
                ));
                let started = recorded_date(event.started_on, event.started_time);
                let mut date_range = event.ended_on.map_or_else(
                    || {
                        interpolate(
                            labels,
                            "reports.health_history.ongoing_from",
                            &[("started_on", &started)],
                        )
                    },
                    |end| {
                        interpolate(
                            labels,
                            "reports.health_history.event_date_range",
                            &[
                                ("started_on", &started),
                                ("ended_on", &recorded_date(end, event.ended_time)),
                            ],
                        )
                    },
                );
                if (event.started_time.is_some() || event.ended_time.is_some())
                    && let Some(zone) = &event.time_zone
                {
                    date_range.push(' ');
                    date_range.push_str(zone);
                }
                event.date_range_label = Some(date_range);
                let duration = event.duration_days.map_or_else(
                    || label(labels, "reports.health_history.gp.chronology.ongoing"),
                    |days| {
                        interpolate(
                            labels,
                            "reports.health_history.gp.chronology.days",
                            &[("count", &days.to_string())],
                        )
                    },
                );
                let mut details = vec![interpolate(
                    labels,
                    "reports.health_history.gp.chronology.duration",
                    &[("duration", &duration)],
                )];
                if !severity.is_empty() {
                    details.push(interpolate(
                        labels,
                        "reports.health_history.gp.chronology.severity",
                        &[(
                            "severity",
                            &label(labels, &format!("health_events.severities.{severity}")),
                        )],
                    ));
                }
                if let Some(note) = event.notes.as_deref()
                    && !note.trim().is_empty()
                    && note.trim() != event.title.trim()
                    && Some(note.trim()) != event.action_taken.as_deref().map(str::trim)
                {
                    details.push(interpolate(
                        labels,
                        "reports.health_history.gp.chronology.notes",
                        &[("notes", note)],
                    ));
                }
                if let Some(action) = event
                    .action_taken
                    .as_deref()
                    .filter(|value| !value.is_empty())
                {
                    let is_title = action.trim() == event.title.trim();
                    let caption = interpolate(
                        labels,
                        "reports.health_history.gp.chronology.action",
                        &[("action", if is_title { event.title.trim() } else { action })],
                    );
                    if is_title {
                        event.title = caption;
                    } else {
                        details.push(caption);
                    }
                }
                let help = if event.medical_help_sought {
                    "yes"
                } else {
                    "no"
                };
                details.push(interpolate(
                    labels,
                    "reports.health_history.gp.chronology.medical_help",
                    &[(
                        "medical_help",
                        &label(labels, &format!("reports.health_history.gp.{help}")),
                    )],
                ));
                let medications = event.medication_names.join(", ");
                if !medications.is_empty() {
                    details.push(interpolate(
                        labels,
                        "reports.health_history.gp.chronology.medications",
                        &[("medications", &medications)],
                    ));
                }
                if let Some(clinician) = event
                    .clinician_name
                    .as_deref()
                    .filter(|value| !value.is_empty())
                {
                    details.push(interpolate(
                        labels,
                        "reports.health_history.gp.chronology.clinician",
                        &[("clinician", clinician)],
                    ));
                }
                if let Some(practice) = event
                    .practice_name
                    .as_deref()
                    .filter(|value| !value.is_empty())
                {
                    details.push(interpolate(
                        labels,
                        "reports.health_history.gp.chronology.practice",
                        &[("practice", practice)],
                    ));
                }
                if !event.linked_conditions.is_empty() {
                    details.push(interpolate(
                        labels,
                        "reports.health_history.gp.chronology.conditions",
                        &[("conditions", &event.linked_conditions.join(", "))],
                    ));
                }
                if let Some(source) = &event.source {
                    details.push(format!(
                        "{}: {}",
                        label(labels, "reports.health_history.gp.chronology.source"),
                        label(labels, &format!("health_events.form.sources.{source}"))
                    ));
                }
                localize_updates(event, labels);
                if !event.linked_doses.is_empty() {
                    let summary = event
                        .linked_doses
                        .iter()
                        .map(|dose| {
                            let mut facts =
                                vec![dose.recorded_medication_name.clone().unwrap_or_else(|| {
                                    label(labels, "reports.health_history.gp.not_recorded")
                                })];
                            if let Some(amount) = dose.dose_amount {
                                let unit = dose.dose_unit.as_deref().unwrap_or_default();
                                facts.push(
                                    format!("{} {unit}", amount.normalize())
                                        .trim_end()
                                        .to_owned(),
                                );
                            }
                            if let Some(time) = &dose.taken_at {
                                facts.push(time.0.format("%Y-%m-%d %H:%M:%S UTC").to_string());
                            }
                            facts.join(" · ")
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    details.push(interpolate(
                        labels,
                        "reports.health_history.gp.chronology.linked_doses",
                        &[("doses", &summary)],
                    ));
                }
                if !event.related_episodes.is_empty() {
                    let summary = event
                        .related_episodes
                        .iter()
                        .map(|ep| ep.title.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    details.push(interpolate(
                        labels,
                        "reports.health_history.gp.chronology.related_episodes",
                        &[("episodes", &summary)],
                    ));
                }
                event.details = Some(details);
            }
        }
    }
}

fn page_counter_css(labels: &Value) -> Result<String, RenderError> {
    let translation = label(labels, "reports.health_history.gp.page_number");
    let (before_page, remainder) = translation
        .split_once("<page>")
        .ok_or(RenderError::Locale)?;
    let (between, after_total) = remainder.split_once("<total>").ok_or(RenderError::Locale)?;
    let before_page = serde_json::to_string(before_page).map_err(|_| RenderError::Locale)?;
    let between = serde_json::to_string(between).map_err(|_| RenderError::Locale)?;
    let after_total = serde_json::to_string(after_total).map_err(|_| RenderError::Locale)?;
    Ok(format!(
        "{before_page} counter(page) {between} counter(pages) {after_total}"
    ))
}

fn font_directory() -> Result<PathBuf, RenderError> {
    let directory = PathBuf::from("assets/reports/fonts")
        .canonicalize()
        .map_err(|_| RenderError::Font)?;
    directory
        .join("NotoSans-Regular.ttf")
        .is_file()
        .then_some(directory)
        .ok_or(RenderError::Font)
}

fn condition_rows(data: &GpHistoryReport, labels: &Value) -> Vec<Value> {
    let date = |day| crate::views::local_date(day, labels);
    data.active_conditions.iter().chain(&data.linked_inactive_conditions).map(|condition| {
        let source = match condition.diagnostic_source.as_deref() {
            Some("unknown") => Some(label(labels, "conditions.diagnosis.unknown")),
            Some("consultation") => Some(label(labels, "conditions.diagnosis.consultation")),
            _ => None,
        };
        json!({
            "title": condition.title,
            "status": label(labels, &format!("conditions.activity_statuses.{}", condition.activity_status)),
            "certainty": label(labels, &format!("conditions.certainties.{}", condition.certainty)),
            "provenance": label(labels, &format!("conditions.provenances.{}", condition.provenance)),
            "started": condition.started_on.map(date),
            "ended": condition.ended_on.map(date),
            "diagnosis": source,
            "consulted": condition.consulted_on.map(date),
            "service": condition.service_type,
        })
    }).collect()
}

pub fn render(
    view: &TeraView,
    mut report: Document,
    language: &str,
) -> Result<Vec<u8>, RenderError> {
    let kind = report.kind();
    let language = locale(language);
    let labels = shared_translations(language)?;
    let title = label(labels, kind.title_key());
    let subject = label(labels, kind.subject_key());
    let page_counter_css = page_counter_css(labels)?;
    localize_report(&mut report, labels);
    let gp_conditions = match &report {
        Document::Gp(data) => condition_rows(data, labels),
        _ => Vec::new(),
    };
    let weekly_weight_chart = match &report {
        Document::Gp(data) => {
            weekly_weight::chart(data.weekly_weight.as_deref().unwrap_or_default(), labels)?
        }
        _ => None,
    };
    let html = view
        .render(
            kind.template(),
            ReportTemplate {
                lang: language,
                title: &title,
                labels,
                page_counter_css,
                weekly_weight_chart,
                gp_conditions,
                report,
            },
        )
        .map_err(|_| RenderError::Template)?;
    render_a4(&html, title, subject)
}

#[derive(Serialize)]
struct ReportTemplate<'a> {
    lang: &'a str,
    title: &'a str,
    labels: &'a Value,
    page_counter_css: String,
    weekly_weight_chart: Option<weekly_weight::Chart>,
    gp_conditions: Vec<Value>,
    report: Document,
}

pub(crate) fn render_follow_up(
    view: &TeraView,
    plan: crate::models::care::follow_up_drafts::Plan,
    person_name: String,
) -> Result<Vec<u8>, RenderError> {
    use std::fmt::Write;
    let mut person_css = String::new();
    for character in person_name.chars() {
        write!(&mut person_css, "\\{:x} ", u32::from(character))
            .expect("writing to a String cannot fail");
    }
    let html = view
        .render(
            "reports/follow_up_pdf.html",
            json!({
                "lang": "en",
                "title": "My appointment plan",
                "page_counter_css": "counter(page) \" of \" counter(pages)",
                "person": {"name": person_name},
                "plan": plan,
                "preview": true,
                "person_css": person_css,
            }),
        )
        .map_err(|_| RenderError::Template)?;
    render_a4(
        &html,
        "My appointment plan".into(),
        "Personal follow-up plan".into(),
    )
}

fn render_a4(html: &str, title: String, subject: String) -> Result<Vec<u8>, RenderError> {
    let font_directory = font_directory()?;
    let font = font_directory.join("NotoSans-Regular.ttf");
    let args = vec![
        "--page-size".to_owned(),
        "A4".to_owned(),
        "--title".to_owned(),
        title,
        "--author".to_owned(),
        crate::WORDMARK.to_owned(),
        "--subject".to_owned(),
        subject,
        "--gothic-font".to_owned(),
        font.to_string_lossy().into_owned(),
        "--serif-font".to_owned(),
        font.to_string_lossy().into_owned(),
        "--mono-font".to_owned(),
        font.to_string_lossy().into_owned(),
        "--base-url".to_owned(),
        font_directory.to_string_lossy().into_owned(),
        "--allow-path".to_owned(),
        font_directory.to_string_lossy().into_owned(),
    ];
    let converter = Converter::from_args(args).map_err(|_| RenderError::Engine)?;
    let bytes = with_render_stack(|| converter.render_to_vec(html.as_bytes()))
        .map_err(|_| RenderError::Engine)?;
    bytes
        .starts_with(b"%PDF-")
        .then_some(bytes)
        .ok_or(RenderError::Engine)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gp_html_includes_only_deliberately_supplied_weekly_weight_averages() {
        use crate::models::care::measurements::trends::ReportWeek;
        use chrono::NaiveDate;

        let view = TeraView::build().unwrap();
        let labels = translations("en").unwrap();
        let render = |weeks: Option<Vec<ReportWeek>>, with_take: bool| {
            let chart =
                weekly_weight::chart(weeks.as_deref().unwrap_or_default(), &labels).unwrap();
            let mut data = locale_tests::gp_fixture();
            data.include_medication_takes = Some(true);
            if with_take {
                use crate::models::care::reports::{GpTake, GpTakeTime};
                data.medication_takes.push(GpTake {
                    taken_at: GpTakeTime {
                        at: data.generated_at.0.fixed_offset(),
                        pdf: true,
                    },
                    medication_name: Some("Synthetic medicine".into()),
                    dose_amount: Some(1.into()),
                    dose_unit: Some("tablet".into()),
                    source_type: "scheduled",
                    location_name: Some("Home".into()),
                });
            }
            data.weekly_weight = weeks;
            let mut report = Document::Gp(data);
            localize_report(&mut report, &labels);
            view.render(
                "reports/gp_history.html",
                json!({
                    "lang": "en", "title": "GP report", "labels": labels,
                    "page_counter_css": page_counter_css(&labels).unwrap(), "report": report, "weekly_weight_chart": chart,
                }),
            )
            .unwrap()
        };
        let no_rows = render(None, false);
        for absent in [
            "Medication administrations appendix",
            "Current medicines",
            "No records in this section.",
        ] {
            assert!(!no_rows.contains(absent), "{absent}");
        }
        let ordinary = render(None, true);
        assert!(ordinary.contains("Medication administrations appendix"));
        assert!(ordinary.contains("Synthetic medicine"));
        assert!(!ordinary.contains("Weekly weight averages"));
        assert!(!ordinary.contains("data:image/png;base64,"));
        let date = |year, month, day| NaiveDate::from_ymd_opt(year, month, day).unwrap();
        let included = render(
            Some(vec![
                ReportWeek {
                    start_date: date(2025, 12, 30),
                    end_date: date(2026, 1, 4),
                    period_label: None,
                    recorded_days: 2,
                    possible_days: 6,
                    average_kg: Some("80.31".into()),
                },
                ReportWeek {
                    start_date: date(2026, 1, 5),
                    end_date: date(2026, 1, 11),
                    period_label: None,
                    recorded_days: 0,
                    possible_days: 7,
                    average_kg: None,
                },
            ]),
            true,
        );
        for visible in [
            "Weekly weight averages",
            "30 December 2025 – 4 January 2026",
            "80.31",
            "Days with readings",
            "Medication administrations appendix",
            "data:image/png;base64,iVBORw0KGgo",
            "class=\"pdf-appendix weekly-weight\"",
        ] {
            assert!(included.contains(visible), "{visible}");
        }
        let weekly = included.find("Weekly weight averages").unwrap();
        assert!(!included[weekly..].contains("2/6"));
        assert!(included[weekly..].contains("kg"));
        assert!(included[weekly..].contains("Example person"));
        assert!(
            included[weekly..].find("data:image/png").unwrap()
                < included[weekly..].find("<table>").unwrap()
        );
        let empty = render(Some(Vec::new()), false);
        assert!(empty.contains("No readings"));
        assert!(!empty.contains("data:image/png;base64,"));
    }

    #[test]
    fn gp_html_preserves_clinical_details_and_localizes_event_labels() {
        let view = TeraView::build().unwrap();
        for language in ["en", "cy", "ga", "es", "pt"] {
            let labels = translations(language).unwrap();
            let page_counter = page_counter_css(&labels).unwrap();
            let mut report = locale_tests::gp_fixture();
            report.person.date_of_birth =
                Some(chrono::NaiveDate::from_ymd_opt(1990, 1, 1).unwrap());
            report.start_date = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
            report.end_date = chrono::NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
            report
                .chronology
                .push(crate::models::care::reports::GpEvent {
                    id: 1,
                    event_kind: "suspected_side_effect",
                    title: "Example symptom".into(),
                    started_on: chrono::NaiveDate::from_ymd_opt(2026, 1, 3).unwrap(),
                    ended_on: Some(chrono::NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()),
                    started_time: chrono::NaiveTime::from_hms_opt(9, 30, 0),
                    ended_time: chrono::NaiveTime::from_hms_opt(20, 15, 29),
                    time_zone: Some("Europe/London".into()),
                    ongoing: false,
                    duration_days: Some(3),
                    severity: Some("moderate"),
                    notes: Some("Observed after lunch".into()),
                    action_taken: Some("Recorded event".into()),
                    medical_help_sought: true,
                    clinician_name: None,
                    practice_name: None,
                    source: None,
                    tags: Vec::new(),
                    medication_names: vec!["Example medicine".into()],
                    linked_conditions: Vec::new(),
                    entries: vec![crate::models::care::reports::GpEntry {
                        id: 1,
                        entry_kind: "care_contact",
                        occurred_on: chrono::NaiveDate::from_ymd_opt(2026, 1, 4).unwrap(),
                        occurred_time: chrono::NaiveTime::from_hms_opt(10, 25, 47),
                        time_zone: Some("Europe/Dublin".into()),
                        source: Some("patient".into()),
                        heading: None,
                        title: Some("Repeated fact".into()),
                        body: Some(" Repeated fact\n".into()),
                        severity: None,
                        measurement_kind: None,
                        measurement_value: None,
                        measurement_unit: None,
                        measurement_source: None,
                        care_action_display: None,
                        contact_kind: Some("phone_call".into()),
                        clinician_name: None,
                        practice_name: None,
                        action_taken: Some("Repeated fact".into()),
                    }],
                    linked_doses: Vec::new(),
                    related_episodes: Vec::new(),
                    kind_label: None,
                    severity_label: None,
                    date_range_label: None,
                    details: None,
                });
            let entry = json!(&report.chronology[0].entries[0]);
            for key in [
                "source",
                "measurement_source",
                "care_action_display",
                "time_zone",
                "heading",
            ] {
                assert!(entry.get(key).is_none());
            }
            let mut report = Document::Gp(report);
            localize_report(&mut report, &labels);
            let html = view.render("reports/gp_history.html", json!({"lang":language,"title":label(&labels,"reports.health_history.title"),"labels":labels.clone(),"page_counter_css":page_counter,"report":report})).unwrap();
            assert!(
                html.contains(label(&labels, "health_events.kinds.suspected_side_effect").as_str())
            );
            assert!(html.contains(label(&labels, "health_events.severities.moderate").as_str()));
            assert!(html.contains("Observed after lunch"));
            assert!(html.contains("Recorded event"));
            assert!(html.contains("Example medicine"));
            let outcome = label(&labels, "health_events.entries.form.action_taken");
            assert!(
                html.contains(&format!("{outcome}: Repeated fact")),
                "{language}"
            );
            for fact in [
                "2026-01-03 09:30",
                "2026-01-05 20:15:29",
                "2026-01-04 10:25:47",
                "London",
                "Dublin",
                "Repeated fact",
            ] {
                assert_eq!(html.matches(fact).count(), 1, "{fact} in {language}");
            }
            assert!(html.contains(
                label(&labels, "health_events.entries.contact_kinds.phone_call").as_str()
            ));
            let care_action = label(&labels, "health_events.entries.care_actions.label");
            assert!(!html.contains(&format!("{care_action}:")));
            for note in [" Example symptom\n", " Recorded event\n"] {
                let Document::Gp(data) = &mut report else {
                    unreachable!()
                };
                data.chronology[0].notes = Some(note.into());
                let entry = &mut data.chronology[0].entries[0];
                entry.care_action_display = Some("Repeated fact".into());
                entry.action_taken = Some(" Repeated fact\n".into());
                localize_report(&mut report, &labels);
                let Document::Gp(data) = &report else {
                    unreachable!()
                };
                let entry = &data.chronology[0].entries[0];
                assert!(
                    entry
                        .heading
                        .as_ref()
                        .unwrap()
                        .contains(&format!("{care_action} · {outcome}: Repeated fact"))
                );
                assert!(entry.action_taken.is_none());
                let details = data.chronology[0].details.as_ref().unwrap();
                let action = interpolate(
                    &labels,
                    "reports.health_history.gp.chronology.action",
                    &[("action", "Recorded event")],
                );
                assert!(details.contains(&action), "{language}");
                assert!(!details.join(" ").contains("Example symptom"), "{language}");
                assert_eq!(
                    details.join(" ").matches("Recorded event").count(),
                    1,
                    "{language}"
                );
            }
            let Document::Gp(data) = &mut report else {
                unreachable!()
            };
            let episode = &mut data.chronology[0];
            episode.title = "Booked assessment".into();
            episode.action_taken = Some(if language == "en" {
                "Booked assessment".into()
            } else {
                " Booked assessment\n".into()
            });
            episode.notes = Some("Distinct episode note".into());
            episode.entries.clear();
            localize_report(&mut report, &labels);
            let repeated = view
                .render(
                    "reports/gp_history.html",
                    json!({
                        "lang":language, "title":label(&labels,"reports.health_history.title"),
                        "labels":labels, "page_counter_css":page_counter, "report":report,
                    }),
                )
                .unwrap();
            let action = interpolate(
                &labels,
                "reports.health_history.gp.chronology.action",
                &[("action", "Booked assessment")],
            );
            assert_eq!(
                repeated.matches("Booked assessment").count(),
                1,
                "{language}"
            );
            assert_eq!(repeated.matches(action.as_str()).count(), 1, "{language}");
            assert!(repeated.contains("Distinct episode note"), "{language}");
            let heading = repeated.split_once("<article>").unwrap().1;
            let heading = heading.split_once("</h3>").unwrap().0;
            assert!(heading.contains("Booked assessment"), "{language}");
            assert!(
                heading
                    .contains(label(&labels, "health_events.kinds.suspected_side_effect").as_str())
            );
            if language == "en" {
                assert!(html.contains("Duration: 3 days"));
                assert!(html.contains("Medical help sought: Yes"));
            }
        }
    }
}
