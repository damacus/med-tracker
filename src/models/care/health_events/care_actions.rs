use crate::models::{care::report_pdf, entities::health_event_entry, errors::OperationError};
use crate::views::health_events::{CareAction, HealthEventEntryKind};
use serde::Deserialize;
use serde_json::Value;

const NEUTRAL: [&str; 5] = [
    "self_care",
    "pharmacy_advice",
    "gp_contact",
    "urgent_care",
    "hospital_care",
];
const UK: [&str; 2] = ["nhs_111", "a_and_e"];

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Selection {
    pub code: String,
    pub catalogue: String,
}

pub(crate) fn jurisdiction(settings: Option<&Value>) -> &'static str {
    match settings
        .and_then(|s| s.get("care_jurisdiction"))
        .and_then(Value::as_str)
    {
        Some("uk") => "uk",
        _ => "neutral",
    }
}

pub(crate) fn codes(region: &str) -> impl Iterator<Item = &'static str> {
    NEUTRAL
        .into_iter()
        .chain(UK.into_iter().filter(move |_| region == "uk"))
}

pub(crate) fn snapshot(row: &health_event_entry::Model) -> Option<CareAction> {
    Some(CareAction {
        jurisdiction: row.action_jurisdiction.clone()?,
        code: row.action_code.clone()?,
        display: row.action_display.clone()?,
    })
}

pub(crate) fn resolve(
    settings: Option<&Value>,
    kind: HealthEventEntryKind,
    selection: Option<Option<Selection>>,
    saved: Option<CareAction>,
) -> Result<Option<CareAction>, OperationError> {
    let invalid = || super::entries::validation_err("care_action", "is invalid");
    let Some(choice) = selection else {
        if saved.is_some() && kind != HealthEventEntryKind::CareContact {
            return Err(invalid());
        }
        return Ok(saved);
    };
    let Some(choice) = choice else {
        return Ok(None);
    };
    let region = jurisdiction(settings);
    let language = choice.catalogue.split('.').nth(1).ok_or_else(invalid)?;
    if kind != HealthEventEntryKind::CareContact
        || language != report_pdf::locale(language)
        || choice.catalogue != format!("{region}.{language}.v1")
        || !codes(region).any(|code| code == choice.code)
    {
        return Err(invalid());
    }
    let labels =
        report_pdf::shared_translations(language).map_err(|_| OperationError::Unavailable)?;
    let display = labels["health_events"]["entries"]["care_actions"][&choice.code]
        .as_str()
        .ok_or(OperationError::Unavailable)?;
    Ok(Some(CareAction {
        jurisdiction: region.to_owned(),
        code: choice.code,
        display: display.to_owned(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn care_action_snapshot_keeps_uk_labels_when_deployment_changes() {
        let uk = json!({"care_jurisdiction":"uk"});
        let kind = HealthEventEntryKind::CareContact;
        for language in ["en", "cy", "ga", "es", "pt"] {
            for code in codes("uk") {
                let choice = Selection {
                    code: code.to_owned(),
                    catalogue: format!("uk.{language}.v1"),
                };
                let original = resolve(Some(&uk), kind, Some(Some(choice.clone())), None)
                    .unwrap()
                    .unwrap();
                assert_eq!(original.jurisdiction, "uk");
                assert_eq!(original.code, code);
                assert!(!original.display.is_empty());
                assert!(resolve(None, kind, Some(Some(choice)), None).is_err());
                let preserved = resolve(None, kind, None, Some(original.clone())).unwrap();
                assert_eq!(preserved, Some(original));
            }
        }
    }
}
