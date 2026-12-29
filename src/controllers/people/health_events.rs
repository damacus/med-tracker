use super::*;
use crate::controllers::{
    medications::begin_with_membership_lookup,
    shell::{ReadShellView, ShellData, ShellView as TeraView, ShellViewEngine as ViewEngine},
};
use crate::models::{
    access::{self, MembershipLookup, PersonAccess},
    care::{
        health_events::{
            browser::{
                self, BrowserEntryView, BrowserEventFilter, BrowserHealthEventDetail, pages,
            },
            care_actions, entries,
        },
        report_pdf,
    },
    identity::browser::begin_browser_page,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

impl crate::controllers::shell::ReadQuery for Filters {
    const GET_LOOKUP: MembershipLookup = MembershipLookup::BrowserRead;
}

#[derive(Default, Deserialize)]
pub(super) struct Filters {
    other_dates: Option<bool>,
    before_dose: Option<i64>,
    locale: Option<String>,
    event_kind: Option<String>,
    q: Option<String>,
    status: Option<String>,
    condition_id: Option<i64>,
}

impl Filters {
    pub(super) fn home(language: &str) -> Self {
        Self {
            locale: Some(language.to_owned()),
            ..Self::default()
        }
    }
}

fn trim_seconds(value: Option<&str>) -> Option<String> {
    value.map(|raw| {
        if raw.len() >= 5 {
            raw[..5].to_owned()
        } else {
            raw.to_owned()
        }
    })
}

fn locale_from_draft(draft: &HashMap<String, String>) -> &'static str {
    report_pdf::locale(forms::field(draft, "locale"))
}

fn episode_url(slug: &str, person_id: i64, event_id: &str, language: &str) -> String {
    format!("/households/{slug}/people/{person_id}/health_events/{event_id}?locale={language}")
}

fn redirect_see_other(location: String) -> Response {
    (
        StatusCode::SEE_OTHER,
        [
            (header::LOCATION, location),
            (header::CACHE_CONTROL, "no-store".into()),
        ],
    )
        .into_response()
}

#[derive(Serialize)]
struct TimelineItem {
    item_type: &'static str,
    id: i64,
    anchor_id: String,
    occurred_on: String,
    occurred_time: Option<String>,
    time_zone: Option<String>,
    kind_label: String,
    title: Option<String>,
    subtitle: Option<String>,
    body: Option<String>,
    action_taken: Option<String>,
    care_action: Option<String>,
    etag: String,
    #[serde(skip)]
    is_onset: bool,
}

fn event_zone(time_zone: Option<&str>, fallback: chrono_tz::Tz) -> chrono_tz::Tz {
    time_zone
        .and_then(|name| name.parse::<chrono_tz::Tz>().ok())
        .unwrap_or(fallback)
}

fn format_dose_taken(taken_at_utc: &str, zone: chrono_tz::Tz) -> (String, Option<String>) {
    if let Ok(parsed) = DateTime::parse_from_rfc3339(taken_at_utc) {
        let local = parsed.with_timezone(&zone);
        return (
            local.format("%Y-%m-%d").to_string(),
            Some(local.format("%H:%M").to_string()),
        );
    }
    let date = taken_at_utc.get(..10).unwrap_or(taken_at_utc).to_owned();
    (date, None)
}

fn build_timeline(
    detail: &BrowserHealthEventDetail,
    labels: &Value,
    viewer_zone: chrono_tz::Tz,
) -> Vec<TimelineItem> {
    let entries_labels = &labels["entries"];
    let show_labels = &labels["show"];
    let zone = event_zone(detail.event.time_zone.as_deref(), viewer_zone);
    let mut items = Vec::with_capacity(detail.entries.len() + detail.dose_links.len() + 1);

    for entry in &detail.entries {
        let kind_label = entries_labels["kinds"][entry.entry_kind]
            .as_str()
            .unwrap_or(entry.entry_kind)
            .to_owned();
        let mut title = entry.title.clone();
        let mut subtitle = None;

        if entry.entry_kind == "observation" {
            if let (Some(mk), Some(mv)) = (&entry.measurement_kind, &entry.measurement_value) {
                let unit = entry.measurement_unit.as_deref().unwrap_or("");
                let reading = if unit.is_empty() {
                    format!("{mk} · {mv}")
                } else {
                    format!("{mk} · {mv} {unit}")
                };
                if title.as_deref().is_none_or(str::is_empty) {
                    title = Some(reading);
                } else if let Some(existing) = title.take() {
                    title = Some(format!("{existing} · {reading}"));
                }
            }
            if let Some(src) = &entry.measurement_source {
                subtitle = Some(
                    entries_labels["measurement_sources"][src]
                        .as_str()
                        .unwrap_or(src)
                        .to_owned(),
                );
            }
        } else if entry.entry_kind == "care_contact" {
            if title.as_deref().is_none_or(str::is_empty)
                && let Some(ck) = &entry.contact_kind
            {
                title = Some(
                    entries_labels["contact_kinds"][ck]
                        .as_str()
                        .unwrap_or(ck)
                        .to_owned(),
                );
            }
            let parts: Vec<&str> = [
                entry.clinician_name.as_deref(),
                entry.practice_name.as_deref(),
            ]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect();
            if !parts.is_empty() {
                subtitle = Some(parts.join(" · "));
            }
        } else if let Some(src) = &entry.source {
            subtitle = Some(
                entries_labels["sources"][src]
                    .as_str()
                    .unwrap_or(src)
                    .to_owned(),
            );
        }

        items.push(TimelineItem {
            item_type: "entry",
            id: entry.id,
            anchor_id: format!("entry-{}", entry.id),
            occurred_on: entry.occurred_on.clone(),
            occurred_time: trim_seconds(entry.occurred_time.as_deref()),
            time_zone: entry.time_zone.clone(),
            kind_label,
            title,
            subtitle,
            body: entry.body.clone(),
            action_taken: entry.action_taken.clone(),
            care_action: entry.care_action.as_ref().map(|a| a.display.clone()),
            etag: entry.etag.clone(),
            is_onset: false,
        });
    }

    let dose_label = show_labels["linked_as_needed_dose"]
        .as_str()
        .unwrap_or("Linked as-needed dose")
        .to_owned();
    for link in &detail.dose_links {
        let (occurred_on, occurred_time) = format_dose_taken(&link.taken_at, zone);
        let med_name = link
            .medication_name
            .clone()
            .unwrap_or_else(|| dose_label.clone());
        let dose_part = match (&link.dose_amount, &link.dose_unit) {
            (Some(amt), Some(unit)) if !unit.is_empty() => format!(" · {amt} {unit}"),
            (Some(amt), _) => format!(" · {amt}"),
            _ => String::new(),
        };
        items.push(TimelineItem {
            item_type: "dose_link",
            id: link.id,
            anchor_id: format!("dose-link-{}", link.id),
            occurred_on,
            occurred_time,
            time_zone: Some(zone.name().into()),
            kind_label: dose_label.clone(),
            title: Some(format!("{med_name}{dose_part}")),
            subtitle: Some(dose_label.clone()),
            body: link.reason.clone(),
            action_taken: None,
            care_action: None,
            etag: detail.event.api_etag.clone(),
            is_onset: false,
        });
    }

    items.push(TimelineItem {
        item_type: "onset",
        id: detail.event.id,
        anchor_id: "episode-onset".to_owned(),
        occurred_on: detail.event.started_on.clone(),
        occurred_time: trim_seconds(detail.event.started_time.as_deref()),
        time_zone: detail.event.time_zone.clone(),
        kind_label: show_labels["onset_label"]
            .as_str()
            .unwrap_or("Episode started")
            .to_owned(),
        title: None,
        subtitle: None,
        body: None,
        action_taken: None,
        care_action: None,
        etag: String::new(),
        is_onset: true,
    });

    items.sort_by(|a, b| {
        b.occurred_on
            .cmp(&a.occurred_on)
            .then_with(|| a.is_onset.cmp(&b.is_onset))
            .then_with(|| match (&a.occurred_time, &b.occurred_time) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Less,
                (Some(_), None) => Ordering::Greater,
                (Some(at), Some(bt)) => bt.cmp(at),
            })
            .then_with(|| b.id.cmp(&a.id))
    });

    items
}

fn entry_draft_from_view(entry: &BrowserEntryView) -> HashMap<String, String> {
    HashMap::from([
        ("etag".into(), entry.etag.clone()),
        ("entry_kind".into(), entry.entry_kind.into()),
        ("occurred_on".into(), entry.occurred_on.clone()),
        (
            "occurred_time".into(),
            entry.occurred_time.clone().unwrap_or_default(),
        ),
        ("title".into(), entry.title.clone().unwrap_or_default()),
        ("body".into(), entry.body.clone().unwrap_or_default()),
        (
            "measurement_kind".into(),
            entry.measurement_kind.clone().unwrap_or_default(),
        ),
        (
            "measurement_value".into(),
            entry.measurement_value.clone().unwrap_or_default(),
        ),
        (
            "measurement_unit".into(),
            entry.measurement_unit.clone().unwrap_or_default(),
        ),
        (
            "measurement_source".into(),
            entry.measurement_source.clone().unwrap_or_default(),
        ),
        (
            "contact_kind".into(),
            entry.contact_kind.clone().unwrap_or_default(),
        ),
        (
            "clinician_name".into(),
            entry.clinician_name.clone().unwrap_or_default(),
        ),
        (
            "practice_name".into(),
            entry.practice_name.clone().unwrap_or_default(),
        ),
        (
            "action_taken".into(),
            entry.action_taken.clone().unwrap_or_default(),
        ),
    ])
}

#[derive(Deserialize)]
pub(super) struct HealthPath {
    pub slug: String,
    pub id: Option<String>,
}

pub(super) async fn index<const OVERVIEW: bool>(
    State(ctx): State<AppContext>,
    Path(HealthPath { slug, id }): Path<HealthPath>,
    session: Session<SessionPgPool>,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
    token: CsrfToken,
    ReadShellView {
        mut view,
        filters,
        deferred,
        ..
    }: ReadShellView<Filters>,
) -> Response {
    let page =
        match crate::controllers::shell::start_page(&ctx, &session, &slug, request_id(request))
            .await
        {
            Ok(page) => page,
            Err(response) => return *response,
        };
    let personal = id.is_none();
    let id = id.unwrap_or_else(|| page.tenant.membership().person_id.to_string());
    let language = report_pdf::locale(
        filters
            .locale
            .as_deref()
            .or_else(|| headers.get(header::ACCEPT_LANGUAGE)?.to_str().ok())
            .unwrap_or("en"),
    );
    let result = async {
        let labels =
            report_pdf::shared_translations(language).map_err(|_| OperationError::Unavailable)?;
        let query_filter = BrowserEventFilter {
            q: filters.q.clone(),
            status: filters.status.clone(),
            kind: filters.event_kind.clone(),
            condition_id: filters.condition_id,
        };
        let server_filtered = query_filter
            .q
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || query_filter
                .status
                .as_deref()
                .is_some_and(|s| !s.is_empty() && s != "all")
            || query_filter
                .kind
                .as_deref()
                .is_some_and(|s| !s.is_empty() && s != "all")
            || query_filter.condition_id.is_some();

        let scope = page.tenant.scope();
        let cookie_prefix = format!(
            "medtracker.tiles.{}.{}.",
            scope.actor.account_id, scope.household_id
        );
        let selected = |subject: i64| {
            let prefix = format!("{cookie_prefix}{subject}=");
            let flags = headers
                .get_all(header::COOKIE)
                .iter()
                .filter_map(|raw| raw.to_str().ok())
                .flat_map(|line| line.split(';'))
                .find_map(|part| part.trim().strip_prefix(&prefix))
                .unwrap_or_default();
            let has = |key| flags.split('.').any(|flag| flag == key);
            pages::TileSelection {
                weight: has("weight"),
                care: has("care"),
                referrals: !has("no-referrals"),
            }
        };
        let pages::EventList {
            readings,
            selection,
            history,
            active_count,
            tile_conditions,
            person,
            rows,
            journal,
            conditions: person_conditions,
            mut links,
            selector,
            presentation,
        } = pages::list::<OVERVIEW>(&page, &id, &query_filter, selected).await?;
        let mut conditions_by_event: HashMap<i64, Vec<_>> = HashMap::new();
        for cond in &person_conditions {
            for ep in &cond.linked_episodes {
                conditions_by_event.entry(ep.id).or_default().push((
                    ep.link_id,
                    cond.id,
                    &cond.title,
                ));
            }
        }
        let mut search_entries_by_event: HashMap<i64, Vec<Value>> = HashMap::new();
        for entry in journal {
            let text = [
                entry.title,
                Some(entry.body),
                entry.clinician_name,
                entry.practice_name,
                entry.action_taken,
                entry.measurement_kind,
                entry.measurement_value,
            ]
            .into_iter()
            .flatten()
            .filter(|value| !value.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
            search_entries_by_event
                .entry(entry.health_event_id)
                .or_default()
                .push(json!({
                    "id": entry.id,
                    "date": entry.occurred_on,
                    "time": entry.occurred_time.map(|time| time.format("%H:%M").to_string()),
                    "time_zone": entry.time_zone,
                    "body": text,
                }));
        }
        let event_cards: Vec<Value> = rows
            .into_iter()
            .map(|ev| {
                let mut conditions = conditions_by_event.remove(&ev.id).unwrap_or_default();
                let cond_ids: Vec<_> = conditions.iter().map(|(_, id, _)| *id).collect();
                conditions.sort_unstable_by_key(|(link, _, _)| *link);
                let titles: Vec<_> = conditions.into_iter().map(|(_, _, title)| title).collect();
                let search_entries = search_entries_by_event.remove(&ev.id).unwrap_or_default();
                let meds = links.remove(&ev.id).unwrap_or_default();
                let (kind, severity, etag) = pages::list_fields(&ev, &meds);
                let names: Vec<_> = meds.into_iter().map(|link| link.medication_name).collect();
                json!({
                    "id": ev.id,
                    "portable_id": ev.portable_id,
                    "title": ev.title,
                    "event_kind": kind,
                    "severity": severity,
                    "started_on": ev.started_on,
                    "ended_on": ev.ended_on,
                    "started_time": ev.started_time.map(|time| time.format("%H:%M").to_string()),
                    "ended_time": ev.ended_time.map(|time| time.format("%H:%M").to_string()),
                    "ongoing": ev.ended_on.is_none(),
                    "tags": entries::tags_from_json(&ev.tags),
                    "clinician_name": ev.clinician_name,
                    "practice_name": ev.practice_name,
                    "notes": ev.notes,
                    "action_taken": ev.action_taken,
                    "medical_help_sought": ev.medical_help_sought,
                    "medication_names": names,
                    "entry_count": search_entries.len(),
                    "condition_titles": titles,
                    "condition_ids": cond_ids,
                    "search_entries": search_entries,
                    "has_entries": !search_entries.is_empty(),
                    "etag": etag,
                })
            })
            .collect();

        let section = if OVERVIEW { "overview" } else { "index" };
        let title = labels["health_events"][section]["title"]
            .as_str()
            .ok_or(OperationError::Unavailable)?
            .replace("%{person}", &person.name);
        let mut data = super::super::medications::rendering::appearance_context();
        data["slug"] = json!(slug);
        data["person"] = json!(person);
        if OVERVIEW {
            use crate::models::care::measurements::trends::preferences;
            let choices =
                preferences::read_from(&presentation.shell_identity.account, &person.portable_id);
            data["weight_stamp"] = json!(choices.stamp(&page.tenant, &person.portable_id));
            data["weight_display"] = json!(choices.display);
            data["viewer_id"] = json!(page.tenant.scope().actor.account_id);
            data["tile_cookie"] = json!(format!("{cookie_prefix}{}", person.id));
            data["weight_selected"] = json!(selection.weight);
            data["care_selected"] = json!(selection.care);
            data["referrals_selected"] = json!(selection.referrals);
            data["tile_history"] = json!(history);
            data["active_count"] = json!(active_count);
            data["tile_conditions"] = json!(tile_conditions);
            data["health_tiles"] = json!(super::measurements::health_tiles(
                readings,
                page.principal.time_zone(),
                labels
            )?);
            data["person_selector"] = json!({
                "people": selector,
                "selected": person.id,
                "selected_name": person.name,
                "selected_initials": rendering::initials(&person.name),
                "selected_avatar_key": presentation.avatar_key,
                "selected_avatar": presentation.avatar_attached,
                "selected_gravatar_url": presentation.gravatar_url,
            });
        }
        data["can_manage_referrals"] = json!(presentation.can_manage_referrals);
        let mut events = event_cards;
        data["can_manage"] = json!(presentation.can_manage);
        for event in &mut events {
            localise_dates(event, labels)?;
            if let Some(entries) = event["search_entries"].as_array_mut() {
                for entry in entries {
                    let date = entry["date"]
                        .as_str()
                        .and_then(|value| value.parse().ok())
                        .ok_or(OperationError::Unavailable)?;
                    entry["date"] = json!(crate::views::local_date(date, labels));
                }
            }
        }
        data["events"] = Value::Array(events);
        data["title"] = json!(title);
        data["lang"] = json!(language);
        data["health_labels"] = labels["health_events"].clone();
        data["labels"] = labels.clone();
        data["person_conditions"] = json!(person_conditions);
        data["server_filtered"] = json!(server_filtered);
        data["filter_q"] = json!(filters.q.unwrap_or_default());
        data["filter_status"] = json!(filters.status.unwrap_or_else(|| "all".into()));
        data["filter_kind"] = json!(filters.event_kind.unwrap_or_else(|| "all".into()));
        data["filter_condition_id"] = json!(
            filters
                .condition_id
                .map(|cid| cid.to_string())
                .unwrap_or_else(|| "all".into())
        );
        data["can_record"] = json!(presentation.can_record);
        Ok::<_, OperationError>((data, presentation.shell_identity))
    }
    .await;
    let (data, identity) = match result {
        Ok(data) => data,
        Err(OperationError::NotFound) if personal => {
            return redirect_see_other(format!("/households/{slug}/health/choose?lang={language}"));
        }
        Err(error) => return operation_error(error),
    };
    let fragment = OVERVIEW
        && headers
            .get("x-medtracker-health-overview")
            .is_some_and(|value| value == "section");
    let (tenant, layout) = ShellData::from_page(page, identity);
    if !fragment
        && let Some(shell) = deferred
        && let Err(response) = shell.attach(&mut view, &slug, &token, layout)
    {
        return *response;
    }
    let template = if fragment {
        "health_events/overview.html"
    } else if OVERVIEW {
        "health_events/overview_page.html"
    } else {
        "health_events/index.html"
    };
    let response = rendering::render(&view, &token, template, data, None);
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}

struct EpisodeTemplate {
    data: Value,
    appendable: bool,
}

impl EpisodeTemplate {
    fn build(
        slug: &str,
        person: &crate::views::people::Person,
        detail: &BrowserHealthEventDetail,
        locale: &str,
        care_zone: chrono_tz::Tz,
        other_dates: bool,
        settings: Option<&Value>,
    ) -> Result<Self, OperationError> {
        let language = report_pdf::locale(locale);
        let labels =
            report_pdf::shared_translations(language).map_err(|_| OperationError::Unavailable)?;
        let health_labels = &labels["health_events"];
        let timeline = build_timeline(detail, health_labels, care_zone);

        let related_episodes: Vec<Value> = detail
            .related_episodes
            .iter()
            .map(|rel| {
                let date_summary = match &rel.ended_on {
                    Some(ended) => health_labels["index"]["date_range"]
                        .as_str()
                        .unwrap_or("%{started_on} to %{ended_on}")
                        .replace("%{started_on}", &rel.started_on)
                        .replace("%{ended_on}", ended),
                    None => health_labels["index"]["ongoing_from"]
                        .as_str()
                        .unwrap_or("Ongoing since %{started_on}")
                        .replace("%{started_on}", &rel.started_on),
                };
                json!({
                    "id": rel.id,
                    "related_health_event_id": rel.related_health_event_id,
                    "related_health_event_portable_id": rel.related_health_event_portable_id,
                    "title": rel.title,
                    "event_kind": rel.event_kind,
                    "relation_kind": rel.relation_kind,
                    "date_summary": date_summary,
                })
            })
            .collect();

        let available_doses: Vec<Value> = detail
            .prn_take_options
            .iter()
            .map(|take| {
                let dose_label = match (&take.dose_amount, &take.dose_unit) {
                    (Some(amt), Some(unit)) if !unit.is_empty() => format!("{amt} {unit}"),
                    (Some(amt), _) => amt.clone(),
                    _ => String::new(),
                };
                json!({
                    "id": take.id,
                    "medication_name": take.medication_name,
                    "dose_label": dose_label,
                    "taken_at_display": take.taken_at,
                })
            })
            .collect();

        let ai_summary = detail.ai_summary.as_ref().map(|summary| {
            let mut source_links = Vec::new();
            for entry_id in &summary.source_entry_ids {
                let label = detail
                    .entries
                    .iter()
                    .find(|e| e.id == *entry_id)
                    .and_then(|e| {
                        e.title
                            .clone()
                            .filter(|s| !s.is_empty())
                            .or_else(|| Some(e.occurred_on.clone()))
                    })
                    .unwrap_or_else(|| format!("Entry {entry_id}"));
                source_links.push(json!({
                    "href": format!("#entry-{entry_id}"),
                    "label": label,
                }));
            }
            for link_id in &summary.source_dose_link_ids {
                let label = detail
                    .dose_links
                    .iter()
                    .find(|d| d.id == *link_id)
                    .and_then(|d| d.medication_name.clone())
                    .unwrap_or_else(|| format!("Dose {link_id}"));
                source_links.push(json!({
                    "href": format!("#dose-link-{link_id}"),
                    "label": label,
                }));
            }
            json!({
                "id": summary.id,
                "is_ai_generated": summary.is_ai_generated,
                "label": summary.label,
                "summary_text": summary.summary_text,
                "model_name": summary.model_name,
                "generated_at": summary.generated_at,
                "source_links": source_links,
            })
        });

        let others = detail
            .related_episode_options
            .iter()
            .take(3)
            .map(|candidate| {
                let mut event = json!(candidate);
                event["ongoing"] = json!(candidate.ended_on.is_none());
                localise_dates(&mut event, labels)?;
                Ok(event)
            })
            .collect::<Result<Vec<Value>, OperationError>>()?;
        let mut event_json = json!(detail.event);
        localise_dates(&mut event_json, labels)?;
        event_json["started_time"] = json!(trim_seconds(detail.event.started_time.as_deref()));
        event_json["ended_time"] = json!(trim_seconds(detail.event.ended_time.as_deref()));

        let today = Utc::now()
            .with_timezone(&care_zone)
            .date_naive()
            .to_string();
        let end_min = detail
            .entries
            .iter()
            .map(|entry| entry.occurred_on.as_str())
            .chain(std::iter::once(detail.event.started_on.as_str()))
            .max()
            .unwrap_or_default();
        let timeline = timeline
            .into_iter()
            .map(|item| {
                let date = item
                    .occurred_on
                    .parse()
                    .map_err(|_| OperationError::Unavailable)?;
                let mut data = json!(item);
                data["date"] = json!(crate::views::local_date(date, labels));
                Ok(data)
            })
            .collect::<Result<Vec<Value>, OperationError>>()?;

        let mut data = super::super::medications::rendering::appearance_context();
        data["slug"] = json!(slug);
        data["person"] = json!(person);
        data["title"] = health_labels["episode"]["details"].clone();
        data["other_episodes"] = json!(others);
        data["lang"] = json!(language);
        data["health_labels"] = health_labels.clone();
        data["conditions_labels"] = labels["conditions"].clone();
        data["labels"] = labels.clone();
        data["event"] = event_json;
        data["timeline"] = json!(timeline);
        let region = care_actions::jurisdiction(settings);
        data["care_catalogue"] = json!(format!("{region}.{language}.v1"));
        data["care_codes"] = json!(care_actions::codes(region).collect::<Vec<_>>());
        data["saved_action"] = Value::Null;
        data["related_episodes"] = json!(related_episodes);
        data["available_related_episodes"] = json!(detail.related_episode_options);
        data["linked_conditions"] = json!(detail.conditions);
        data["available_conditions"] = json!(detail.condition_options);
        data["available_doses"] = json!(available_doses);
        data["other_dates"] = json!(other_dates);
        data["older_doses_before"] = json!(detail.older_doses_before);
        data["ai_summary_enabled"] = json!(detail.ai_summary_enabled);
        data["ai_summary"] = ai_summary.unwrap_or(Value::Null);
        data["today"] = json!(today);
        data["end_min"] = json!(end_min);
        data["can_end"] = json!(detail.event.ongoing && end_min <= today.as_str());
        data["entry_zone"] = json!(care_zone.name());
        data["notice"] = Value::Null;
        data["error"] = Value::Null;
        data["entry_error"] = json!(false);
        data["entry_error_message"] = Value::Null;
        data["entry_draft"] = json!({});
        Ok(Self {
            data,
            appendable: detail.event.ongoing && detail.event.started_on <= today,
        })
    }

    fn with_permissions(mut self, can_record: bool, can_manage: bool) -> Value {
        self.data["can_record"] = json!(can_record);
        self.data["can_append"] = json!(can_record && self.appendable);
        self.data["can_manage"] = json!(can_manage);
        self.data
    }
}

struct ShowContext<'a> {
    ctx: &'a AppContext,
    session: &'a Session<SessionPgPool>,
    token: &'a CsrfToken,
    view: &'a TeraView,
    slug: &'a str,
    person_id: &'a str,
    event_id: &'a str,
    request_id: String,
    membership_lookup: MembershipLookup,
}

impl ShowContext<'_> {
    async fn read(
        &self,
        locale: &str,
        doses: browser::DosePage,
    ) -> Result<(TenantTransaction, ShellData, Value), Box<Response>> {
        let settings = self.ctx.config.settings.as_ref();
        let page = begin_browser_page(
            &self.ctx.db,
            self.session,
            self.slug,
            self.request_id.clone(),
            settings,
        )
        .await
        .map_err(authentication_error)?;
        let (read, presentation) =
            browser::read_episode(self.ctx, &page, self.person_id, self.event_id, doses)
                .await
                .map_err(operation_error)?;
        let mut template = EpisodeTemplate::build(
            self.slug,
            &read.person,
            &read.detail,
            locale,
            read.care_zone,
            doses.other_dates,
            settings,
        )
        .map_err(operation_error)?;
        template.data["avatar_initials"] = json!(rendering::initials(&read.person.name));
        template.data["avatar_key"] = json!(presentation.avatar_key);
        template.data["avatar_attached"] = json!(presentation.avatar_attached);
        template.data["gravatar_url"] = json!(presentation.gravatar_url);
        let data = template.with_permissions(presentation.can_record, presentation.can_manage);
        let shell = ShellData {
            identity: presentation.shell_identity,
            can_manage: presentation.can_manage_household,
            system_administrator: page.system_administrator,
            households: page.households,
            active_household: page.active_household,
        };
        Ok((page.tenant, shell, data))
    }

    async fn render(
        &self,
        locale: &str,
        error_message: Option<Value>,
        error_for_status: Option<&OperationError>,
        entry_draft: Option<&HashMap<String, String>>,
        entry_error_message: Option<Value>,
        page: browser::DosePage,
    ) -> Response {
        let (principal, tenant) = match begin_with_membership_lookup(
            self.ctx,
            self.session,
            self.slug,
            &self.request_id,
            self.membership_lookup,
        )
        .await
        {
            Ok(value) => value,
            Err(error) => return authentication_error(error),
        };
        let result = async {
            let (person, avatar_key) =
                people::browser::detail(&tenant, self.person_id, principal.time_zone()).await?;
            let pid = person.id;
            let detail = match self.membership_lookup {
                MembershipLookup::Standard => {
                    browser::show(self.ctx, &tenant, pid, self.event_id, page).await?
                }
                MembershipLookup::BrowserRead => {
                    browser::show_for_read(self.ctx, &tenant, pid, self.event_id, page).await?
                }
            };
            let care_zone = browser::care_zone(&tenant).await?;
            let mut template = EpisodeTemplate::build(
                self.slug,
                &person,
                &detail,
                locale,
                care_zone,
                page.other_dates,
                tenant.settings(),
            )?;
            rendering::attach_person_avatar(&tenant, &person, avatar_key, &mut template.data)
                .await?;
            template.data["error"] = error_message.unwrap_or(Value::Null);
            template.data["entry_error"] = json!(entry_error_message.is_some());
            template.data["entry_error_message"] = entry_error_message.unwrap_or(Value::Null);
            template.data["entry_draft"] = json!(entry_draft.cloned().unwrap_or_default());
            let can_record = access::can_access_person(&tenant, pid, PersonAccess::Record).await?;
            let can_manage = access::can_access_person(&tenant, pid, PersonAccess::Manage).await?;
            Ok::<_, OperationError>(template.with_permissions(can_record, can_manage))
        }
        .await;
        let data = match result {
            Ok(data) => data,
            Err(error) => return operation_error(error),
        };
        let response = rendering::render(
            self.view,
            self.token,
            "health_events/show.html",
            data,
            error_for_status,
        );
        if tenant.commit().await.is_err() {
            return unavailable();
        }
        response
    }
}

pub(super) async fn show(
    State(ctx): State<AppContext>,
    Path((slug, person_id, event_id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ReadShellView {
        mut view,
        filters,
        lookup,
        deferred,
    }: ReadShellView<Filters>,
) -> Response {
    let context = ShowContext {
        ctx: &ctx,
        session: &session,
        token: &token,
        view: &view,
        slug: &slug,
        person_id: &person_id,
        event_id: &event_id,
        request_id: request_id(request),
        membership_lookup: lookup,
    };
    let locale = filters.locale.as_deref().unwrap_or("en");
    let doses = browser::DosePage {
        other_dates: filters.other_dates.unwrap_or(false),
        before: filters.before_dose,
    };
    let Some(shell) = deferred else {
        return context.render(locale, None, None, None, None, doses).await;
    };
    let (tenant, layout, data) = match context.read(locale, doses).await {
        Ok(result) => result,
        Err(response) => return *response,
    };
    if let Err(response) = shell.attach(&mut view, &slug, &token, layout) {
        return *response;
    }
    let response = rendering::render(&view, &token, "health_events/show.html", data, None);
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}

fn localise_dates(event: &mut Value, labels: &Value) -> Result<(), OperationError> {
    for field in ["started_on", "ended_on"] {
        if let Some(value) = event[field].as_str() {
            let date = value.parse().map_err(|_| OperationError::Unavailable)?;
            event[field] = json!(crate::views::local_date(date, labels));
        }
    }
    Ok(())
}

struct FormPage<'a> {
    ctx: &'a AppContext,
    session: &'a Session<SessionPgPool>,
    token: &'a CsrfToken,
    view: &'a mut TeraView,
    slug: &'a str,
    person_id: &'a str,
    request_id: String,
}

impl FormPage<'_> {
    async fn form(
        &mut self,
        deferred: Option<crate::controllers::shell::DeferredShell>,
        id: Option<&str>,
        filters: &Filters,
        submitted: Option<&HashMap<String, String>>,
        error: Option<&OperationError>,
    ) -> Response {
        let (tenant, form) = if let Some(shell) = deferred {
            let page = match crate::controllers::shell::start_page(
                self.ctx,
                self.session,
                self.slug,
                self.request_id.clone(),
            )
            .await
            {
                Ok(page) => page,
                Err(response) => return *response,
            };
            let (form, presentation) = match pages::form(&page, self.person_id, id).await {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            };
            let (tenant, layout) = ShellData::from_page(page, presentation.shell_identity);
            if let Err(response) = shell.attach(self.view, self.slug, self.token, layout) {
                return *response;
            }
            (tenant, form)
        } else {
            let (principal, tenant) =
                match begin(self.ctx, self.session, self.slug, &self.request_id).await {
                    Ok(value) => value,
                    Err(error) => return authentication_error(error),
                };
            let result = async {
                let (person, _) =
                    people::read(&tenant, self.person_id, principal.time_zone()).await?;
                let person_id = person.data.id;
                access::require_person_access(
                    &tenant,
                    person_id,
                    if id.is_some() {
                        PersonAccess::Manage
                    } else {
                        PersonAccess::Record
                    },
                )
                .await?;
                let (event, started_on) = if let Some(id) = id {
                    (Some(browser::event(&tenant, person_id, id).await?), None)
                } else {
                    let zone = browser::care_zone(&tenant).await?;
                    (None, Some(Utc::now().with_timezone(&zone).date_naive()))
                };
                let options = browser::medication_options(&tenant, person_id).await?;
                Ok::<_, OperationError>(pages::EventForm {
                    person: person.data,
                    event,
                    started_on,
                    options,
                })
            }
            .await;
            match result {
                Ok(form) => (tenant, form),
                Err(error) => return operation_error(error),
            }
        };
        let result = (|| {
            let pages::EventForm {
                person,
                event,
                started_on,
                options,
            } = form;
            let person_id = person.id;
            let language = report_pdf::locale(
                submitted
                    .and_then(|draft| draft.get("locale").map(String::as_str))
                    .or(filters.locale.as_deref())
                    .unwrap_or("en"),
            );
            let all_labels = report_pdf::shared_translations(language)
                .map_err(|_| OperationError::Unavailable)?;
            let labels = &all_labels["health_events"];
            let mut draft = HashMap::new();
            if let Some((record, links, etag)) = event {
                draft.insert("etag".into(), etag);
                draft.insert(
                    "event_kind".into(),
                    if record.event_kind == 0 {
                        "illness"
                    } else {
                        "suspected_side_effect"
                    }
                    .into(),
                );
                draft.insert("title".into(), record.title);
                draft.insert("started_on".into(), record.started_on.to_string());
                draft.insert(
                    "started_time".into(),
                    record
                        .started_time
                        .map(|t| t.format("%H:%M:%S").to_string())
                        .unwrap_or_default(),
                );
                draft.insert(
                    "ended_on".into(),
                    record.ended_on.map(|d| d.to_string()).unwrap_or_default(),
                );
                draft.insert(
                    "ended_time".into(),
                    record
                        .ended_time
                        .map(|t| t.format("%H:%M:%S").to_string())
                        .unwrap_or_default(),
                );
                draft.insert(
                    "ongoing".into(),
                    if record.ended_on.is_none() { "1" } else { "" }.into(),
                );
                draft.insert(
                    "severity".into(),
                    record
                        .severity
                        .map(|value| {
                            match value {
                                0 => "mild",
                                1 => "moderate",
                                _ => "severe",
                            }
                            .to_owned()
                        })
                        .unwrap_or_default(),
                );
                draft.insert(
                    "clinician_name".into(),
                    record.clinician_name.unwrap_or_default(),
                );
                draft.insert(
                    "practice_name".into(),
                    record.practice_name.unwrap_or_default(),
                );
                draft.insert("source".into(), record.source.unwrap_or_default());
                draft.insert(
                    "tags".into(),
                    crate::models::care::health_events::entries::tags_from_json(&record.tags)
                        .join(", "),
                );
                draft.insert("notes".into(), record.notes.unwrap_or_default());
                draft.insert(
                    "action_taken".into(),
                    record.action_taken.unwrap_or_default(),
                );
                draft.insert(
                    "medical_help_sought".into(),
                    if record.medical_help_sought { "1" } else { "" }.into(),
                );
                for link in links {
                    if let Some(id) = link.medication_id {
                        draft.insert(format!("medication_{id}"), "1".into());
                    }
                }
            } else {
                for field in [
                    "etag",
                    "title",
                    "started_on",
                    "started_time",
                    "ended_on",
                    "ended_time",
                    "severity",
                    "clinician_name",
                    "practice_name",
                    "source",
                    "tags",
                    "notes",
                    "action_taken",
                    "medical_help_sought",
                ] {
                    draft.insert(field.into(), String::new());
                }
                draft.insert(
                    "started_on".into(),
                    started_on.ok_or(OperationError::Unavailable)?.to_string(),
                );
                draft.insert("ongoing".into(), "1".into());
                draft.insert(
                    "event_kind".into(),
                    filters
                        .event_kind
                        .as_deref()
                        .filter(|kind| matches!(*kind, "illness" | "suspected_side_effect"))
                        .unwrap_or("illness")
                        .into(),
                );
            }
            if let Some(submitted) = submitted {
                draft = submitted.clone();
                for field in [
                    "etag",
                    "event_kind",
                    "title",
                    "started_on",
                    "started_time",
                    "ended_on",
                    "ended_time",
                    "ongoing",
                    "severity",
                    "clinician_name",
                    "practice_name",
                    "source",
                    "tags",
                    "notes",
                    "action_taken",
                    "medical_help_sought",
                ] {
                    draft.entry(field.into()).or_default();
                }
            }
            let kind = draft
                .get("event_kind")
                .map(String::as_str)
                .unwrap_or("illness");
            let title = if id.is_none() {
                labels["actions"][if kind == "suspected_side_effect" {
                    "record_suspected_side_effect"
                } else {
                    "record_illness"
                }]
                .as_str()
                .unwrap_or_default()
                .to_owned()
            } else {
                labels["form"]["edit_title"]
                    .as_str()
                    .unwrap_or_default()
                    .replace(
                        "%{kind}",
                        &labels["kinds"][kind]
                            .as_str()
                            .unwrap_or_default()
                            .to_lowercase(),
                    )
            };
            let options = options
                .into_iter()
                .map(|row| {
                    let key = format!("medication_{}", row.id);
                    json!({
                        "id": row.id,
                        "name": row.name.or(row.friendly_name).unwrap_or_default(),
                        "selected": draft.get(&key).is_some_and(|value| value == "1"),
                    })
                })
                .collect::<Vec<_>>();
            let end_error = draft.get("ongoing").is_none_or(|value| value != "1")
                && draft
                    .get("started_on")
                    .and_then(|value| chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
                    .zip(draft.get("ended_on").and_then(|value| {
                        chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
                    }))
                    .is_some_and(|(start, end)| end < start);
            let error_message = error.map(|error| match error {
                OperationError::Conflict { .. } => labels["browser"]["stale_error"].clone(),
                OperationError::Unavailable => labels["browser"]["unavailable_error"].clone(),
                OperationError::Validation { details }
                    if details["errors"]["medication_ids"].is_array() =>
                {
                    labels["invalid_medication_link"].clone()
                }
                _ if end_error => labels["browser"]["date_error"].clone(),
                _ => labels["browser"]["form_error"].clone(),
            });
            let mut data = super::super::medications::rendering::appearance_context();
            data["slug"] = json!(self.slug);
            data["person"] = json!(person);
            data["title"] = json!(title);
            data["lang"] = json!(language);
            data["health_labels"] = labels.clone();
            data["labels"] = all_labels.clone();
            data["draft"] = json!(draft);
            data["medications"] = json!(options);
            data["side_effect"] = json!(kind == "suspected_side_effect");
            data["error"] = json!(error_message);
            data["end_error"] = json!(end_error && error.is_some());
            data["editing"] = json!(id.is_some());
            data["latest_url"] = json!(id.map(|id| {
                format!(
                    "/households/{}/people/{}/health_events/{id}/edit?locale={language}",
                    self.slug, person_id
                )
            }));
            data["action"] = json!(match id {
                Some(id) => format!(
                    "/households/{}/people/{person_id}/health_events/{id}",
                    self.slug
                ),
                None => format!("/households/{}/people/{person_id}/health_events", self.slug),
            });
            Ok::<_, OperationError>(data)
        })();
        let data = match result {
            Ok(data) => data,
            Err(error) => return operation_error(error),
        };
        let response = rendering::render(
            self.view,
            self.token,
            "health_events/form.html",
            data,
            error,
        );
        if tenant.commit().await.is_err() {
            return unavailable();
        }
        response
    }

    async fn save(&mut self, id: Option<&str>, draft: HashMap<String, String>) -> Response {
        if self
            .token
            .verify(forms::field(&draft, "authenticity_token"))
            .is_err()
        {
            return operation_error(OperationError::Forbidden);
        }
        let (principal, tenant) =
            match begin(self.ctx, self.session, self.slug, &self.request_id).await {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
        let result = async {
            let (person, _) = people::read(&tenant, self.person_id, principal.time_zone()).await?;
            let person_id = person.data.id;
            browser::save(&tenant, person_id, id, &draft, principal.provenance()).await?;
            Ok::<_, OperationError>(person_id)
        }
        .await;
        match result {
            Ok(person_id) => {
                if tenant.commit().await.is_err() {
                    return unavailable();
                }
                let language = locale_from_draft(&draft);
                let destination =
                    if id.is_none() && forms::field(&draft, "return_to_overview") == "1" {
                        "health"
                    } else {
                        "health_events"
                    };
                redirect_see_other(format!(
                    "/households/{}/people/{person_id}/{destination}?locale={language}",
                    self.slug
                ))
            }
            Err(error) => {
                if tenant.rollback().await.is_err() {
                    return unavailable();
                }
                self.form(None, id, &Filters::default(), Some(&draft), Some(&error))
                    .await
            }
        }
    }
}

pub(super) async fn new(
    State(ctx): State<AppContext>,
    Path((slug, person_id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ReadShellView {
        mut view,
        filters,
        deferred,
        ..
    }: ReadShellView<Filters>,
) -> Response {
    FormPage {
        ctx: &ctx,
        session: &session,
        token: &token,
        view: &mut view,
        slug: &slug,
        person_id: &person_id,
        request_id: request_id(request),
    }
    .form(deferred, None, &filters, None, None)
    .await
}

pub(super) async fn edit(
    State(ctx): State<AppContext>,
    Path((slug, person_id, id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ReadShellView {
        mut view,
        filters,
        deferred,
        ..
    }: ReadShellView<Filters>,
) -> Response {
    FormPage {
        ctx: &ctx,
        session: &session,
        token: &token,
        view: &mut view,
        slug: &slug,
        person_id: &person_id,
        request_id: request_id(request),
    }
    .form(deferred, Some(&id), &filters, None, None)
    .await
}

pub(super) async fn create(
    State(ctx): State<AppContext>,
    Path((slug, person_id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(mut view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    FormPage {
        ctx: &ctx,
        session: &session,
        token: &token,
        view: &mut view,
        slug: &slug,
        person_id: &person_id,
        request_id: request_id(request),
    }
    .save(None, draft)
    .await
}

pub(super) async fn update(
    State(ctx): State<AppContext>,
    Path((slug, person_id, id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(mut view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    FormPage {
        ctx: &ctx,
        session: &session,
        token: &token,
        view: &mut view,
        slug: &slug,
        person_id: &person_id,
        request_id: request_id(request),
    }
    .save(Some(&id), draft)
    .await
}

pub(super) async fn delete(
    State(ctx): State<AppContext>,
    Path((slug, person_id, id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    if token
        .verify(forms::field(&draft, "authenticity_token"))
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let result = async {
        let (person, _) = people::read(&tenant, &person_id, principal.time_zone()).await?;
        let person_id = person.data.id;
        browser::delete(
            &tenant,
            person_id,
            &id,
            forms::field(&draft, "etag"),
            principal.provenance(),
        )
        .await?;
        Ok::<_, OperationError>(person_id)
    }
    .await;
    match result {
        Ok(person_id) => {
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            let language = locale_from_draft(&draft);
            redirect_see_other(format!(
                "/households/{slug}/people/{person_id}/health_events?locale={language}"
            ))
        }
        Err(error) => {
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            operation_error(error)
        }
    }
}

pub(super) async fn close(
    State(ctx): State<AppContext>,
    Path((slug, person_id, event_id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    if token
        .verify(forms::field(&draft, "authenticity_token"))
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let req_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &session, &slug, &req_id).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let result = async {
        let (person, _) = people::read(&tenant, &person_id, principal.time_zone()).await?;
        let pid = person.data.id;
        browser::close(&tenant, pid, &event_id, &draft, principal.provenance()).await?;
        Ok::<_, OperationError>(pid)
    }
    .await;
    let language = locale_from_draft(&draft);
    match result {
        Ok(pid) => {
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            redirect_see_other(episode_url(&slug, pid, &event_id, language))
        }
        Err(error) => {
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            if matches!(
                error,
                OperationError::Conflict { .. } | OperationError::Validation { .. }
            ) {
                let labels = report_pdf::shared_translations(language).unwrap_or(&Value::Null);
                let msg = match &error {
                    OperationError::Conflict { .. } => {
                        labels["health_events"]["browser"]["stale_error"].clone()
                    }
                    _ => labels["health_events"]["browser"]["date_error"].clone(),
                };
                ShowContext {
                    ctx: &ctx,
                    session: &session,
                    token: &token,
                    view: &view,
                    slug: &slug,
                    person_id: &person_id,
                    event_id: &event_id,
                    request_id: req_id,
                    membership_lookup: MembershipLookup::Standard,
                }
                .render(
                    language,
                    Some(msg),
                    Some(&error),
                    None,
                    None,
                    browser::DosePage::default(),
                )
                .await
            } else {
                operation_error(error)
            }
        }
    }
}

pub(super) async fn create_entry(
    State(ctx): State<AppContext>,
    Path((slug, person_id, event_id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    if token
        .verify(forms::field(&draft, "authenticity_token"))
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let req_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &session, &slug, &req_id).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let result = async {
        let (person, _) = people::read(&tenant, &person_id, principal.time_zone()).await?;
        let pid = person.data.id;
        browser::create_entry(&tenant, pid, &event_id, &draft, principal.provenance()).await?;
        Ok::<_, OperationError>(pid)
    }
    .await;
    let language = locale_from_draft(&draft);
    match result {
        Ok(pid) => {
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            redirect_see_other(episode_url(&slug, pid, &event_id, language))
        }
        Err(error) => {
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            if matches!(
                error,
                OperationError::Conflict { .. } | OperationError::Validation { .. }
            ) {
                let labels = report_pdf::shared_translations(language).unwrap_or(&Value::Null);
                let msg = labels["health_events"]["browser"]["invalid_entry"].clone();
                ShowContext {
                    ctx: &ctx,
                    session: &session,
                    token: &token,
                    view: &view,
                    slug: &slug,
                    person_id: &person_id,
                    event_id: &event_id,
                    request_id: req_id,
                    membership_lookup: MembershipLookup::Standard,
                }
                .render(
                    language,
                    None,
                    Some(&error),
                    Some(&draft),
                    Some(msg),
                    browser::DosePage::default(),
                )
                .await
            } else {
                operation_error(error)
            }
        }
    }
}

impl ShowContext<'_> {
    async fn render_entry_form(
        &self,
        prepared: Option<(TenantTransaction, pages::EntryForm)>,
        entry_id: &str,
        locale: &str,
        submitted: Option<&HashMap<String, String>>,
        error: Option<&OperationError>,
    ) -> Response {
        let (tenant, form) = if let Some(prepared) = prepared {
            prepared
        } else {
            let (principal, tenant) =
                match begin(self.ctx, self.session, self.slug, &self.request_id).await {
                    Ok(value) => value,
                    Err(error) => return authentication_error(error),
                };
            let result = async {
                let (person, _) =
                    people::read(&tenant, self.person_id, principal.time_zone()).await?;
                let pid = person.data.id;
                access::require_person_access(&tenant, pid, PersonAccess::Manage).await?;
                let detail = browser::show(
                    self.ctx,
                    &tenant,
                    pid,
                    self.event_id,
                    browser::DosePage::default(),
                )
                .await?;
                let entry = detail
                    .entries
                    .into_iter()
                    .find(|e| e.id.to_string() == entry_id || e.portable_id == entry_id)
                    .ok_or(OperationError::NotFound)?;
                Ok::<_, OperationError>(pages::EntryForm {
                    person: person.data,
                    event_id: detail.event.id,
                    title: detail.event.title,
                    entry,
                })
            }
            .await;
            match result {
                Ok(form) => (tenant, form),
                Err(error) => return operation_error(error),
            }
        };
        let result = (|| {
            let pages::EntryForm {
                person,
                event_id,
                title,
                entry,
            } = form;
            let pid = person.id;
            let language = report_pdf::locale(locale);
            let labels = report_pdf::shared_translations(language)
                .map_err(|_| OperationError::Unavailable)?;
            let health_labels = &labels["health_events"];
            let mut draft = entry_draft_from_view(&entry);
            if let Some(submitted) = submitted {
                draft = submitted.clone();
                for field in [
                    "etag",
                    "entry_kind",
                    "occurred_on",
                    "occurred_time",
                    "title",
                    "body",
                    "measurement_kind",
                    "measurement_value",
                    "measurement_unit",
                    "measurement_source",
                    "contact_kind",
                    "clinician_name",
                    "practice_name",
                    "action_taken",
                ] {
                    draft.entry(field.into()).or_default();
                }
            }
            let error_message = error.map(|err| match err {
                OperationError::Conflict { .. } => health_labels["browser"]["stale_error"].clone(),
                OperationError::Unavailable => {
                    health_labels["browser"]["unavailable_error"].clone()
                }
                _ => health_labels["browser"]["invalid_entry"].clone(),
            });
            let mut data = super::super::medications::rendering::appearance_context();
            data["slug"] = json!(self.slug);
            data["person"] = json!(person);
            data["event"] = json!({"id": event_id, "title": title});
            data["title"] = health_labels["show"]["edit_update_heading"].clone();
            let region = care_actions::jurisdiction(tenant.settings());
            data["care_catalogue"] = json!(format!("{region}.{language}.v1"));
            data["care_codes"] = json!(care_actions::codes(region).collect::<Vec<_>>());
            data["saved_action"] = json!(entry.care_action);
            data["lang"] = json!(language);
            data["health_labels"] = health_labels.clone();
            data["labels"] = labels.clone();
            data["draft"] = json!(draft);
            data["error"] = json!(error_message);
            data["latest_url"] = json!(format!(
                "/households/{}/people/{pid}/health_events/{}/entries/{}/edit?locale={language}",
                self.slug, event_id, entry.id
            ));
            data["action"] = json!(format!(
                "/households/{}/people/{pid}/health_events/{}/entries/{}",
                self.slug, event_id, entry.id
            ));
            Ok::<_, OperationError>(data)
        })();
        let data = match result {
            Ok(data) => data,
            Err(error) => return operation_error(error),
        };
        let response = rendering::render(
            self.view,
            self.token,
            "health_events/entry_form.html",
            data,
            error,
        );
        if tenant.commit().await.is_err() {
            return unavailable();
        }
        response
    }
}

pub(super) async fn edit_entry(
    State(ctx): State<AppContext>,
    Path((slug, person_id, event_id, entry_id)): Path<(String, String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ReadShellView {
        mut view,
        filters,
        deferred,
        ..
    }: ReadShellView<Filters>,
) -> Response {
    let request_id = request_id(request);
    let prepared = if let Some(shell) = deferred {
        let page =
            match crate::controllers::shell::start_page(&ctx, &session, &slug, request_id.clone())
                .await
            {
                Ok(page) => page,
                Err(response) => return *response,
            };
        let (form, presentation) =
            match pages::entry_form(&page, &person_id, &event_id, &entry_id).await {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            };
        let (tenant, layout) = ShellData::from_page(page, presentation.shell_identity);
        if let Err(response) = shell.attach(&mut view, &slug, &token, layout) {
            return *response;
        }
        Some((tenant, form))
    } else {
        None
    };
    ShowContext {
        ctx: &ctx,
        session: &session,
        token: &token,
        view: &view,
        slug: &slug,
        person_id: &person_id,
        event_id: &event_id,
        request_id,
        membership_lookup: MembershipLookup::Standard,
    }
    .render_entry_form(
        prepared,
        &entry_id,
        filters.locale.as_deref().unwrap_or("en"),
        None,
        None,
    )
    .await
}

pub(super) async fn update_entry(
    State(ctx): State<AppContext>,
    Path((slug, person_id, event_id, entry_id)): Path<(String, String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    if token
        .verify(forms::field(&draft, "authenticity_token"))
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let req_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &session, &slug, &req_id).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let result = async {
        let (person, _) = people::read(&tenant, &person_id, principal.time_zone()).await?;
        let pid = person.data.id;
        browser::update_entry(
            &tenant,
            pid,
            &event_id,
            &entry_id,
            &draft,
            principal.provenance(),
        )
        .await?;
        Ok::<_, OperationError>(pid)
    }
    .await;
    let language = locale_from_draft(&draft);
    match result {
        Ok(pid) => {
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            redirect_see_other(episode_url(&slug, pid, &event_id, language))
        }
        Err(error) => {
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            ShowContext {
                ctx: &ctx,
                session: &session,
                token: &token,
                view: &view,
                slug: &slug,
                person_id: &person_id,
                event_id: &event_id,
                request_id: req_id,
                membership_lookup: MembershipLookup::Standard,
            }
            .render_entry_form(None, &entry_id, language, Some(&draft), Some(&error))
            .await
        }
    }
}

pub(super) async fn delete_entry(
    State(ctx): State<AppContext>,
    Path((slug, person_id, event_id, entry_id)): Path<(String, String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    if token
        .verify(forms::field(&draft, "authenticity_token"))
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let result = async {
        let (person, _) = people::read(&tenant, &person_id, principal.time_zone()).await?;
        let pid = person.data.id;
        browser::delete_entry(
            &tenant,
            pid,
            &event_id,
            &entry_id,
            forms::field(&draft, "etag"),
            principal.provenance(),
        )
        .await?;
        Ok::<_, OperationError>(pid)
    }
    .await;
    match result {
        Ok(pid) => {
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            redirect_see_other(episode_url(
                &slug,
                pid,
                &event_id,
                locale_from_draft(&draft),
            ))
        }
        Err(error) => {
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            operation_error(error)
        }
    }
}

macro_rules! episode_link_action {
    ($fn_name:ident, $op:expr, $err_key:literal) => {
        pub(super) async fn $fn_name(
            State(ctx): State<AppContext>,
            Path((slug, person_id, event_id)): Path<(String, String, String)>,
            session: Session<SessionPgPool>,
            request: Option<Extension<LocoRequestId>>,
            token: CsrfToken,
            ViewEngine(view): ViewEngine<TeraView>,
            AxumForm(draft): AxumForm<HashMap<String, String>>,
        ) -> Response {
            if token
                .verify(forms::field(&draft, "authenticity_token"))
                .is_err()
            {
                return operation_error(OperationError::Forbidden);
            }
            let req_id = request_id(request);
            let (principal, tenant) = match begin(&ctx, &session, &slug, &req_id).await {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
            let result = async {
                let (person, _) = people::read(&tenant, &person_id, principal.time_zone()).await?;
                let pid = person.data.id;
                $op(&tenant, pid, &event_id, &draft, principal.provenance()).await?;
                Ok::<_, OperationError>(pid)
            }
            .await;
            let language = locale_from_draft(&draft);
            match result {
                Ok(pid) => {
                    if tenant.commit().await.is_err() {
                        return unavailable();
                    }
                    redirect_see_other(episode_url(&slug, pid, &event_id, language))
                }
                Err(error) => {
                    if tenant.rollback().await.is_err() {
                        return unavailable();
                    }
                    if matches!(
                        error,
                        OperationError::Conflict { .. } | OperationError::Validation { .. }
                    ) {
                        let labels =
                            report_pdf::shared_translations(language).unwrap_or(&Value::Null);
                        let msg = match &error {
                            OperationError::Conflict { .. } => {
                                labels["health_events"]["browser"]["stale_error"].clone()
                            }
                            _ => labels["health_events"]["browser"][$err_key].clone(),
                        };
                        ShowContext {
                            ctx: &ctx,
                            session: &session,
                            token: &token,
                            view: &view,
                            slug: &slug,
                            person_id: &person_id,
                            event_id: &event_id,
                            request_id: req_id,
                            membership_lookup: MembershipLookup::Standard,
                        }
                        .render(
                            language,
                            Some(msg),
                            Some(&error),
                            None,
                            None,
                            browser::DosePage::default(),
                        )
                        .await
                    } else {
                        operation_error(error)
                    }
                }
            }
        }
    };
}

episode_link_action!(link_dose, browser::link_dose, "invalid_dose_link");
episode_link_action!(link_condition, browser::link_condition, "form_error");
episode_link_action!(link_relation, browser::link_relation, "form_error");

macro_rules! episode_unlink_action {
    ($fn_name:ident, $op:expr) => {
        pub(super) async fn $fn_name(
            State(ctx): State<AppContext>,
            Path((slug, person_id, event_id, target_id)): Path<(String, String, String, String)>,
            session: Session<SessionPgPool>,
            request: Option<Extension<LocoRequestId>>,
            token: CsrfToken,
            AxumForm(draft): AxumForm<HashMap<String, String>>,
        ) -> Response {
            if token
                .verify(forms::field(&draft, "authenticity_token"))
                .is_err()
            {
                return operation_error(OperationError::Forbidden);
            }
            let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await
            {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
            let result = async {
                let (person, _) = people::read(&tenant, &person_id, principal.time_zone()).await?;
                let pid = person.data.id;
                $op(
                    &tenant,
                    pid,
                    &event_id,
                    &target_id,
                    forms::field(&draft, "etag"),
                    principal.provenance(),
                )
                .await?;
                Ok::<_, OperationError>(pid)
            }
            .await;
            match result {
                Ok(pid) => {
                    if tenant.commit().await.is_err() {
                        return unavailable();
                    }
                    redirect_see_other(episode_url(
                        &slug,
                        pid,
                        &event_id,
                        locale_from_draft(&draft),
                    ))
                }
                Err(error) => {
                    if tenant.rollback().await.is_err() {
                        return unavailable();
                    }
                    operation_error(error)
                }
            }
        }
    };
}

episode_unlink_action!(unlink_dose, browser::unlink_dose);
episode_unlink_action!(unlink_condition, browser::unlink_condition);
episode_unlink_action!(unlink_relation, browser::unlink_relation);

pub(super) async fn refresh_ai_summary(
    State(ctx): State<AppContext>,
    Path((slug, person_id, event_id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    if token
        .verify(forms::field(&draft, "authenticity_token"))
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let req_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &session, &slug, &req_id).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let scope = tenant.scope().clone();
    let pid = match people::read(&tenant, &person_id, principal.time_zone()).await {
        Ok((person, _)) => person.data.id,
        Err(error) => {
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            return operation_error(error);
        }
    };
    if tenant.rollback().await.is_err() {
        return unavailable();
    }
    let language = locale_from_draft(&draft);
    match browser::refresh_ai_summary(&ctx, &scope, pid, &event_id, principal.provenance()).await {
        Ok(_) => redirect_see_other(episode_url(&slug, pid, &event_id, language)),
        Err(OperationError::Unavailable) => {
            let labels = report_pdf::shared_translations(language).unwrap_or(&Value::Null);
            let msg = labels["health_events"]["ai_summary"]["unavailable"].clone();
            ShowContext {
                ctx: &ctx,
                session: &session,
                token: &token,
                view: &view,
                slug: &slug,
                person_id: &person_id,
                event_id: &event_id,
                request_id: req_id,
                membership_lookup: MembershipLookup::Standard,
            }
            .render(
                language,
                Some(msg),
                Some(&OperationError::Unavailable),
                None,
                None,
                browser::DosePage::default(),
            )
            .await
        }
        Err(error) => operation_error(error),
    }
}
