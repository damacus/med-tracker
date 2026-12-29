use super::{EXACT_COMMAND_OR_IDENTIFIER, EXACT_TITLE, SearchResult, Target, score};
use crate::models::{
    access::{PersonAccess, TenantTransaction},
    authorization,
    care::measurements::Kind,
    entities::person,
};
use serde_json::Value;

pub(super) fn shortcuts(
    tenant: &TenantTransaction,
    actor: &person::Model,
    slug: &str,
    query: &str,
    labels: &Value,
    locale: &str,
) -> Vec<SearchResult> {
    let allowed =
        |action| authorization::participating_person_access(tenant.membership(), actor, action);
    if !allowed(PersonAccess::View) {
        return Vec::new();
    }
    let record = allowed(PersonAccess::Record);
    let profile = format!("/households/{slug}/people/{}", actor.id);
    let health = &labels["health_events"];
    let measurements = &labels["measurements"];
    let mut results = Vec::new();
    let mut push = |label: &Value, path: String, aliases: &[&str]| {
        let Some(title) = label.as_str() else { return };
        let mut rank = score(title, query, &[]);
        if rank == EXACT_TITLE || aliases.iter().any(|term| query.eq_ignore_ascii_case(term)) {
            rank = EXACT_COMMAND_OR_IDENTIFIER;
        }
        if rank == 0 {
            return;
        }
        results.push(SearchResult {
            target: Target::Command,
            kind: "command",
            title: title.to_owned(),
            subtitle: format!(
                "{} · {}",
                labels["breadcrumb"]["health"].as_str().unwrap_or_default(),
                actor.name
            ),
            path,
            score: rank,
        });
    };
    let history = format!("/profile/care-history/{}", actor.id);
    push(
        &labels["referrals"]["title"],
        format!("{history}/referrals?household={slug}&locale={locale}"),
        &[],
    );
    push(
        &labels["profiles"]["personal"]["care_history"]["title"],
        history,
        &[],
    );
    let mut add = |label: &Value, path: &str, aliases: &[&str]| {
        let separator = if path.contains('?') { '&' } else { '?' };
        push(
            label,
            format!("{profile}/{path}{separator}locale={locale}"),
            aliases,
        );
    };
    add(&health["overview"]["title"], "health", &["health"]);
    add(
        &health["overview"]["all"],
        "health_events",
        &["health events"],
    );
    add(&health["actions"]["manage_conditions"], "conditions", &[]);
    add(&measurements["title"], "measurements?overview=true", &[]);
    if record {
        add(&measurements["record"], "measurements?record=true", &[]);
        add(
            &health["actions"]["record_illness"],
            "health_events/new?event_kind=illness",
            &["record illness"],
        );
        add(
            &health["actions"]["record_suspected_side_effect"],
            "health_events/new?event_kind=suspected_side_effect",
            &[],
        );
    }
    measurement_links(labels, record, add);
    results
}

fn measurement_links(labels: &Value, record: bool, mut add: impl FnMut(&Value, &str, &[&str])) {
    let measurements = &labels["measurements"];
    for kind in Kind::ALL {
        let key = kind.as_str();
        if kind == Kind::BodyWeight {
            add(
                &labels["weight"]["history"],
                "measurements/trend",
                &["weight trend"],
            );
        } else {
            add(
                &measurements[format!("{key}_history")],
                &format!("measurements?catalogue=true&kind={key}"),
                if kind == Kind::BloodPressure {
                    &["bp history"]
                } else {
                    &[]
                },
            );
        }
        if record {
            let title = if kind == Kind::BodyWeight {
                &labels["weight"]["record"]
            } else {
                &labels["global_search"]["record_measurement"][key]
            };
            add(
                title,
                &format!("measurements?record=true&kind={key}"),
                if kind == Kind::BloodPressure {
                    &[
                        "bp",
                        "record bp",
                        "blood pressure",
                        "blood pressure recording",
                        "systolic",
                        "diastolic",
                    ]
                } else {
                    &[]
                },
            );
        }
    }
}
