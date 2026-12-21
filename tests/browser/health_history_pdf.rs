#[path = "health_history_pdf/linked_doses.rs"]
mod linked_doses;

use crate::harness::{self, Journey};
use med_tracker::models::_entities::{medication_takes, security_audit_events as audit};
use playwright_rs::{
    expect,
    protocol::{BrowserContextOptions, Download, Page, ResponseObject, Viewport},
};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set, prelude::Decimal};
use serde_json::{Value, json};
use std::{collections::HashMap, process::Command, time::Duration};

const REPORTS: &str = "/households/persistence-fixture/reports";
const FORM: &str = "form[action$='/reports/health-history']";
const START: &str = "2025-07-01";
const END: &str = "2026-07-02";
const FILE: &str = "medtracker-health-history-2025-07-01-to-2026-07-02.pdf";

struct Locale {
    code: &'static str,
    period: &'static str,
    log: &'static str,
    weight: &'static str,
}

const LOCALES: [Locale; 5] = [
    Locale {
        code: "en",
        period: "Reporting period: 2025-07-01 to 2026-07-02",
        log: "Medication administrations appendix",
        weight: "Weekly weight averages",
    },
    Locale {
        code: "cy",
        period: "Cyfnod adrodd: 2025-07-01 i 2026-07-02",
        log: "Atodiad gweinyddu meddyginiaeth",
        weight: "Cyfartaleddau pwysau wythnosol",
    },
    Locale {
        code: "es",
        period: "Periodo del informe: 2025-07-01 a 2026-07-02",
        log: "Apéndice de administraciones de medicamentos",
        weight: "Promedios semanales de peso",
    },
    Locale {
        code: "ga",
        period: "Tréimhse tuairisce: 2025-07-01 go 2026-07-02",
        log: "Aguisín riaracháin cógais",
        weight: "Meánmheáchain sheachtainiúla",
    },
    Locale {
        code: "pt",
        period: "Período do relatório: 2025-07-01 a 2026-07-02",
        log: "Anexo de administrações de medicamentos",
        weight: "Médias semanais de peso",
    },
];

async fn seed_history(journey: &Journey) {
    crate::fixtures::browser::seed_dependent_sharing(&journey.admin).await;
    let schedule =
        crate::dashboard_timeline::seed_schedule(journey, 80001, 73003, &["09:00".into()]).await;
    for (day, amount) in [(1, 1725), (3, 2975)] {
        let at = chrono::NaiveDate::from_ymd_opt(2026, 7, day)
            .unwrap()
            .and_hms_opt(9, 15, 0)
            .unwrap();
        medication_takes::ActiveModel {
            household_id: Set(72001),
            schedule_id: Set(Some(schedule.id)),
            dose_amount: Set(Some(Decimal::new(amount, 2))),
            dose_unit: Set(Some("tablet".into())),
            taken_at: Set(Some(at)),
            taken_from_medication_id: Set(Some(80001)),
            portable_id: Set(uuid::Uuid::new_v4().to_string()),
            created_at: Set(at),
            updated_at: Set(at),
            ..Default::default()
        }
        .insert(&journey.admin)
        .await
        .unwrap();
    }
    harness::sign_in(journey).await;
}

async fn open_report(journey: &Journey, page: &Page, locale: &str) {
    page.goto(&format!("{}{REPORTS}", journey.origin), None)
        .await
        .unwrap();
    expect(page.locator("html"))
        .to_have_attribute("lang", locale)
        .await
        .unwrap();
    let form = page.locator(FORM);
    form.locator("select[name=person_id]")
        .select_option("73003", None)
        .await
        .unwrap();
    form.locator("[name=start_date]")
        .fill(START, None)
        .await
        .unwrap();
    form.locator("[name=end_date]")
        .fill(END, None)
        .await
        .unwrap();
}

async fn audits(journey: &Journey) -> Vec<audit::Model> {
    audit::Entity::find()
        .filter(audit::Column::HouseholdId.is_in([72001, 72002]))
        .filter(audit::Column::EventType.eq("health_history_report.downloaded"))
        .all(&journey.admin)
        .await
        .unwrap()
}

async fn check_response(journey: &Journey, response: ResponseObject, include: bool, count: usize) {
    assert_eq!(response.status(), 200);
    let headers: HashMap<_, _> = response
        .raw_headers()
        .await
        .unwrap()
        .into_iter()
        .map(|entry| (entry.name.to_ascii_lowercase(), entry.value))
        .collect();
    assert_eq!(headers["content-type"], "application/pdf");
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(
        headers["content-disposition"],
        format!("attachment; filename=\"{FILE}\"")
    );
    let request_id = &headers["x-request-id"];
    assert!(!request_id.is_empty());
    let events = audits(journey).await;
    assert_eq!(events.len(), count);
    let matches: Vec<_> = events
        .iter()
        .filter(|event| event.request_id.as_ref() == Some(request_id))
        .collect();
    assert_eq!(matches.len(), 1);
    let event = matches[0];
    assert_eq!(event.household_id, 72001);
    assert_eq!(event.actor_account_id, Some(71001));
    assert_eq!(event.actor_membership_id, Some(74001));
    assert_eq!(
        event.metadata,
        json!({
            "person_id":73003, "start_date":START, "end_date":END,
            "include_medication_takes":include, "format":"pdf", "outcome":"success"
        })
    );
}

fn compact(text: &str) -> String {
    text.split_whitespace().collect::<String>().to_lowercase()
}

async fn pdf_pages(download: Download) -> Vec<String> {
    assert_eq!(download.suggested_filename(), FILE);
    let path = download.path().await.unwrap().unwrap();
    let bytes = tokio::fs::read(&path).await.unwrap();
    let output = tokio::task::spawn_blocking(move || {
        Command::new("pdftotext")
            .args(["-raw", "-enc", "UTF-8"])
            .arg(path)
            .arg("-")
            .output()
    })
    .await
    .unwrap()
    .expect("install Poppler for the browser PDF tests");
    download.delete().await.unwrap();
    assert!(bytes.starts_with(b"%PDF-1.7"));
    assert!(bytes.windows(10).any(|window| window == b"/FontFile2"));
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .split_terminator('\u{c}')
        .map(compact)
        .collect()
}

async fn pdf_text(download: Download) -> String {
    pdf_pages(download).await.concat()
}

async fn check_file(download: Download, locale: &Locale, include: bool) {
    let text = pdf_text(download).await;
    let contains = |value: &str| text.contains(&compact(value));
    assert!(contains("Synthetic dependent adult"));
    assert!(!contains("Synthetic adult"));
    assert!(!contains("Synthetic foreign adult"));
    assert!(contains(locale.period), "{} reporting period", locale.code);
    assert!(!contains(locale.weight));
    assert_eq!(contains(locale.log), include, "{} appendix", locale.code);
    assert_eq!(contains("2026-07-01 10:15"), include);
    assert_eq!(contains("17.25"), include);
    assert!(!contains("2026-07-03 10:15"));
    assert!(!contains("29.75"));
}

async fn downloads(journey: &Journey, size: &str) {
    seed_history(journey).await;
    let signed_in = journey.page.context().unwrap();
    let cookies = signed_in.cookies(None).await.unwrap();
    let browser = signed_in.browser().unwrap();
    let mut count = 0;
    for locale in LOCALES {
        let context = browser
            .new_context_with_options(
                BrowserContextOptions::builder()
                    .locale(locale.code.into())
                    .viewport(journey.page.viewport_size().unwrap())
                    .build(),
            )
            .await
            .unwrap();
        context.add_cookies(&cookies).await.unwrap();
        let page = &context.new_page().await.unwrap();
        let (methods, mut requests) = tokio::sync::mpsc::unbounded_channel();
        page.on_request(move |request| {
            if request.url().ends_with("/reports/health-history") {
                methods.send(request.method()).unwrap();
            }
            async { Ok(()) }
        })
        .await
        .unwrap();
        let (send, mut responses) = tokio::sync::mpsc::unbounded_channel();
        page.on_response(move |response| {
            if response.url().ends_with("/reports/health-history") {
                send.send(response).unwrap();
            }
            async { Ok(()) }
        })
        .await
        .unwrap();
        open_report(journey, page, locale.code).await;
        let form = page.locator(FORM);
        let log = form.locator("[name=include_medication_takes]");
        expect(log.clone()).not().to_be_checked().await.unwrap();
        for include in [true, false] {
            log.press("Space", None).await.unwrap();
            assert_eq!(log.is_checked().await.unwrap(), include);
            if include {
                form.scroll_into_view_if_needed().await.unwrap();
                harness::capture(
                    page,
                    &format!("health-history-download-{size}-{}", locale.code),
                )
                .await;
            }
            let pending = page.expect_download(None).await.unwrap();
            form.locator("button[type=submit]:not([name])")
                .press("Enter", None)
                .await
                .unwrap();
            let download = pending.wait().await.unwrap();
            let method = tokio::time::timeout(Duration::from_secs(10), requests.recv())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(method, "POST");
            assert_eq!(
                download.url(),
                format!("{}{REPORTS}/health-history", journey.origin)
            );
            let response = tokio::time::timeout(Duration::from_secs(10), responses.recv())
                .await
                .unwrap()
                .unwrap();
            count += 1;
            check_response(journey, response, include, count).await;
            check_file(download, &locale, include).await;
        }
        context.close().await.unwrap();
    }
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn health_history_pdf_desktop() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| Box::pin(downloads(journey, "desktop")),
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn health_history_pdf_mobile() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| Box::pin(downloads(journey, "mobile")),
    )
    .await;
}

async fn refusal(journey: &Journey, changes: Value, expected: u16) {
    let result = journey.page.evaluate::<Value>(r#"async changes => {
        const form = document.querySelector('[data-reports-gp] form');
        const body = new URLSearchParams(new FormData(form));
        const target = changes.foreign ? '/households/foreign-fixture/reports/health-history' : form.action;
        delete changes.foreign;
        for (const [key, value] of Object.entries(changes)) body.set(key, value);
        const response = await fetch(target, {method:'POST', body, redirect:'manual'});
        const text = await response.text();
        const privateData = ['Synthetic dependent adult', 'Synthetic minor', 'Synthetic adult',
            'Synthetic tablets', 'Synthetic foreign adult', 'Synthetic foreign household',
            'Synthetic cabinet', '1990-01-01', '17.25'];
        return {
            status: response.status,
            cache: response.headers.get('cache-control'),
            file: response.headers.has('content-disposition')
                || response.headers.get('content-type')?.includes('application/pdf') || text.includes('%PDF-'),
            disclosed: privateData.some(value => text.includes(value))
        };
    }"#, Some(changes)).await.unwrap();
    assert_eq!(result["status"], expected);
    assert_eq!(result["cache"], "no-store");
    assert_eq!(result["file"], false);
    if expected != 422 {
        assert_eq!(result["disclosed"], false);
    }
    assert!(audits(journey).await.is_empty());
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn health_history_pdf_rejects_invalid_dates_and_lost_access() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                seed_history(journey).await;
                open_report(journey, &journey.page, "en").await;
                let page = &journey.page;
                page.locator(FORM)
                    .locator("[name=include_medication_takes]")
                    .press("Space", None)
                    .await
                    .unwrap();
                for fields in [
                    json!({"start_date":"2026-02-30"}),
                    json!({"start_date":"2026-07-03"}),
                    json!({"end_date":"2026-07-03"}),
                ] {
                    refusal(journey, fields, 422).await;
                }
                refusal(journey, json!({"authenticity_token":"invalid"}), 403).await;
                refusal(journey, json!({"viewer_id":"71002"}), 403).await;
                refusal(journey, json!({"person_id":"73002"}), 404).await;
                refusal(journey, json!({"person_id":"73005"}), 404).await;
                refusal(journey, json!({"foreign":true, "person_id":"73005"}), 403).await;
                let withdrawn = page
                    .evaluate::<bool>(
                        r#"async () => {
            const path = '/profile/guardian-declarations';
            const response = await fetch(path);
            const parsed = new DOMParser().parseFromString(await response.text(), 'text/html');
            const declaration = Array.from(parsed.querySelectorAll('article')).find(
                item => item.querySelector('h2')?.textContent.trim() === 'Synthetic dependent adult'
            );
            const form = declaration.querySelector('form[action$="/withdraw"]');
            const result = await fetch(form.getAttribute('action'), {
                method: 'POST', body: new URLSearchParams(new FormData(form))
            });
            return result.ok && result.redirected && new URL(result.url).pathname === path;
        }"#,
                        None::<()>,
                    )
                    .await
                    .unwrap();
                assert!(withdrawn);
                refusal(journey, json!({}), 404).await;
            })
        },
    )
    .await;
}

async fn download_history(journey: &Journey) -> Download {
    let page = &journey.page;
    open_report(journey, page, "en").await;
    let pending = page.expect_download(None).await.unwrap();
    page.locator(FORM)
        .locator("button[type=submit]:not([name])")
        .press("Enter", None)
        .await
        .unwrap();
    pending.wait().await.unwrap()
}

async fn download_history_text(journey: &Journey) -> String {
    pdf_text(download_history(journey).await).await
}

async fn episode_example(journey: &Journey, name: &str) -> Download {
    let download = download_history(journey).await;
    let directory = std::path::Path::new("docs/screenshots/gp-history");
    tokio::fs::create_dir_all(directory).await.unwrap();
    tokio::fs::copy(
        download.path().await.unwrap().unwrap(),
        directory.join(format!("{name}.pdf")),
    )
    .await
    .unwrap();
    download
}

async fn seed_report_conditions(journey: &Journey) {
    use med_tracker::models::_entities::{conditions, health_event_conditions, health_events};
    let now = chrono::Utc::now().naive_utc();
    for (title, person_id, resolved, source) in [
        ("Synthetic migraine", 73003, false, None),
        ("Synthetic migraine", 73003, false, Some("unknown")),
        ("Synthetic injury", 73003, true, Some("consultation")),
        ("Date only", 73003, false, None),
        ("Service only", 73003, false, None),
        ("Unrelated history", 73003, true, None),
        ("Earlier history", 73003, true, None),
        ("Other person condition", 73001, false, None),
    ] {
        let year = if title == "Earlier history" {
            2025
        } else {
            2026
        };
        let date = chrono::NaiveDate::from_ymd_opt(year, 6, 11).unwrap();
        let consultation = source == Some("consultation");
        let condition = conditions::ActiveModel {
            household_id: Set(72001),
            person_id: Set(person_id),
            portable_id: Set(uuid::Uuid::new_v4().to_string()),
            title: Set(title.into()),
            activity_status: Set(if resolved { 2 } else { 0 }),
            certainty: Set(if source.is_some() { 2 } else { 0 }),
            provenance: Set(if source == Some("unknown") { 2 } else { 0 }),
            diagnostic_source: Set(source.map(str::to_owned)),
            consulted_on: Set(if title == "Date only" {
                chrono::NaiveDate::from_ymd_opt(2026, 6, 18)
            } else {
                consultation.then_some(date)
            }),
            service_type: Set(if title == "Service only" {
                Some("Independent service".into())
            } else {
                consultation.then(|| "Synthetic clinic".into())
            }),
            clinician_name: Set(consultation.then(|| "Private clinician".into())),
            practice_name: Set(consultation.then(|| "Private practice".into())),
            ended_on: Set(resolved.then_some(date)),
            notes: Set(Some("Private condition note".into())),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(&journey.admin)
        .await
        .unwrap();
        if !matches!(title, "Synthetic injury" | "Earlier history") {
            continue;
        }
        for episode in ["Initial visit", "Review visit"] {
            let event = health_events::ActiveModel {
                household_id: Set(72001),
                person_id: Set(person_id),
                portable_id: Set(uuid::Uuid::new_v4().to_string()),
                event_kind: Set(0),
                title: Set(episode.into()),
                started_on: Set(date),
                ended_on: Set(Some(date)),
                tags: Set(json!([])),
                medical_help_sought: Set(false),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(&journey.admin)
            .await
            .unwrap();
            health_event_conditions::ActiveModel {
                household_id: Set(72001),
                person_id: Set(person_id),
                health_event_id: Set(event.id),
                condition_id: Set(condition.id),
                notes: Set(Some("Private link note".into())),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(&journey.admin)
            .await
            .unwrap();
        }
    }
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn health_history_pdf_scopes_conditions_and_separates_reporting_from_diagnosis() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                seed_history(journey).await;
                assert!(!download_history_text(journey).await.contains("conditions"));
                seed_report_conditions(journey).await;
                let text = download_history_text(journey).await;
                for fact in [
                    "Synthetic migraine",
                    "Active",
                    "Suspected",
                    "Person-reported",
                    "Synthetic injury",
                    "Resolved",
                    "Confirmed",
                    "Clinician-documented",
                    "Consultation",
                    "Synthetic clinic",
                    "Consultation date: 18 June 2026",
                    "Service type: Independent service",
                    "Initial visit",
                    "Review visit",
                ] {
                    assert!(text.contains(&compact(fact)), "missing {fact}");
                }
                assert_eq!(text.matches("syntheticmigraine").count(), 2);
                assert_eq!(text.matches("clinician-documented").count(), 1);
                assert_eq!(text.matches("unknown").count(), 1);
                assert_eq!(text.matches("syntheticclinic").count(), 1);
                for excluded in [
                    "Other person condition",
                    "Unrelated history",
                    "Earlier history",
                    "Private clinician",
                    "Private practice",
                    "Private condition note",
                    "Private link note",
                ] {
                    assert!(!text.contains(&compact(excluded)), "unexpected {excluded}");
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn health_history_pdf_episode_preserves_dated_updates_for_an_overlapping_episode() {
    use med_tracker::models::_entities::{health_event_entries, health_events};
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                seed_history(journey).await;
                let now = chrono::Utc::now().naive_utc();
                let event = health_events::ActiveModel {
                    household_id: Set(72001),
                    person_id: Set(73003),
                    portable_id: Set(uuid::Uuid::new_v4().to_string()),
                    event_kind: Set(0),
                    title: Set("Synthetic episode".into()),
                    started_on: Set("2025-06-29".parse().unwrap()),
                    ended_on: Set(Some("2025-07-03".parse().unwrap())),
                    tags: Set(json!([])),
                    medical_help_sought: Set(true),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                for (day, title, body, contact) in [
                    ("2025-07-02", "Return call", "Advice recorded", true),
                    ("2025-06-30", "First symptoms", "Unable to sleep", false),
                ] {
                    health_event_entries::ActiveModel {
                        household_id: Set(72001),
                        person_id: Set(73003),
                        health_event_id: Set(event.id),
                        portable_id: Set(uuid::Uuid::new_v4().to_string()),
                        entry_kind: Set(if contact { 2 } else { 1 }),
                        occurred_on: Set(day.parse().unwrap()),
                        occurred_time: Set(
                            contact.then(|| chrono::NaiveTime::from_hms_opt(10, 25, 0).unwrap())
                        ),
                        time_zone: Set(contact.then(|| "Europe/London".into())),
                        title: Set(Some(title.into())),
                        body: Set(body.into()),
                        severity: Set((!contact).then_some(2)),
                        measurement_kind: Set((!contact).then(|| "Blood pressure".into())),
                        measurement_value: Set((!contact).then(|| "120/80".into())),
                        measurement_unit: Set((!contact).then(|| "mmHg".into())),
                        measurement_source: Set((!contact).then(|| "device".into())),
                        contact_kind: Set(contact.then(|| "phone_call".into())),
                        action_taken: Set(contact.then(|| "Booked review".into())),
                        action_jurisdiction: Set(contact.then(|| "uk".into())),
                        action_code: Set(contact.then(|| "nhs_111".into())),
                        action_display: Set(contact.then(|| "Earlier advice service".into())),
                        source: Set(Some(if contact { "clinician" } else { "patient" }.into())),
                        tags: Set(json!([])),
                        created_at: Set(now.and_utc().fixed_offset()),
                        updated_at: Set(now),
                        ..Default::default()
                    }
                    .insert(&journey.admin)
                    .await
                    .unwrap();
                }
                let pages = pdf_pages(episode_example(journey, "dated-updates").await).await;
                assert!(
                    pages
                        .iter()
                        .any(|page| page.contains("bookedreview") && page.contains("disclaimer"))
                );
                let text = pages.concat();
                assert!(!text.contains("00:00"));
                for fact in [
                    "Synthetic episode",
                    "2025-06-30",
                    "2025-07-02",
                    "2025-07-03",
                    "First symptoms",
                    "Unable to sleep",
                    "120/80 mmHg",
                    "Blood pressure",
                    "Measurement source: Device",
                    "Severe",
                    "Return call",
                    "Phone call",
                    "10:25 Europe/London",
                    "Source: Person",
                    "Source: Clinician",
                    "Advice recorded",
                    "Care action: Earlier advice service",
                    "Booked review",
                ] {
                    assert_eq!(text.matches(compact(fact).as_str()).count(), 1, "{fact}");
                }
                assert!(text.find("firstsymptoms").unwrap() < text.find("returncall").unwrap());
                assert_eq!(text.matches("120/80").count(), 1);
                assert_eq!(text.matches("earlieradviceservice").count(), 1);
                assert!(!text.contains("nhs_111") && !text.contains("nhs111"));
                assert!(!text.contains("weeklyweightaverages"));
                health_event_entries::ActiveModel {
                    household_id: Set(72001),
                    person_id: Set(73003),
                    health_event_id: Set(event.id),
                    portable_id: Set(uuid::Uuid::new_v4().to_string()),
                    entry_kind: Set(1),
                    occurred_on: Set("2025-07-01".parse().unwrap()),
                    body: Set(String::new()),
                    measurement_kind: Set(Some("Synthetic reading".into())),
                    measurement_value: Set(Some("37.40".into())),
                    tags: Set(json!([])),
                    created_at: Set(now.and_utc().fixed_offset()),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                let pages = pdf_pages(episode_example(journey, "unitless-reading").await).await;
                assert!(
                    pages
                        .iter()
                        .any(|page| page.contains("bookedreview") && page.contains("disclaimer"))
                );
                let text = pages.concat();
                assert_eq!(text.matches("37.40").count(), 1);
                assert_eq!(text.matches("syntheticreading").count(), 1);
                assert!(!text.contains("37.40°") && !text.contains("37.40mmhg"));
                assert!(!text.contains("00:00"));
                assert_eq!(text.matches("measurementsource:").count(), 1);
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn health_history_pdf_episode_keeps_every_dated_note_across_pages() {
    use med_tracker::models::_entities::{health_event_entries, health_events};
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                seed_history(journey).await;
                let now = chrono::Utc::now().naive_utc();
                let first = chrono::NaiveDate::from_ymd_opt(2025, 8, 1).unwrap();
                let episode = health_events::ActiveModel {
                    household_id: Set(72001),
                    person_id: Set(73003),
                    portable_id: Set(uuid::Uuid::new_v4().to_string()),
                    event_kind: Set(0),
                    title: Set("Synthetic ongoing episode".into()),
                    started_on: Set(first),
                    tags: Set(json!([])),
                    medical_help_sought: Set(false),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                let entries = (0..80)
                    .rev()
                    .map(|number| health_event_entries::ActiveModel {
                        household_id: Set(72001),
                        person_id: Set(73003),
                        health_event_id: Set(episode.id),
                        portable_id: Set(uuid::Uuid::new_v4().to_string()),
                        entry_kind: Set(0),
                        occurred_on: Set(first + chrono::Duration::days(number)),
                        body: Set(format!(
                            "Marker{number:03} {}End{number:03}",
                            "Synthetic daily note with a diary update and a second sentence. "
                                .repeat(if number == 31 { 96 } else { 1 })
                        )),
                        tags: Set(json!([])),
                        created_at: Set(now.and_utc().fixed_offset()),
                        updated_at: Set(now),
                        ..Default::default()
                    });
                health_event_entries::Entity::insert_many(entries)
                    .exec(&journey.admin)
                    .await
                    .unwrap();
                let pages = pdf_pages(episode_example(journey, "long-episode").await).await;
                assert!(pages.last().unwrap().contains("disclaimer"));
                assert_ne!(
                    pages.iter().position(|p| p.contains("marker031")),
                    pages.iter().position(|p| p.contains("end031"))
                );
                let text = pages.concat();
                for word in ["daily", "diary", "sentence."] {
                    assert_eq!(text.matches(word).count(), 175, "{word}");
                }
                let mut cursor = 0;
                for number in 0..80 {
                    for marker in [format!("marker{number:03}"), format!("end{number:03}")] {
                        assert_eq!(text.matches(&marker).count(), 1, "{marker}");
                        let position = text.find(&marker).unwrap();
                        assert!(position >= cursor, "out-of-order text at {marker}");
                        cursor = position + marker.len();
                    }
                }
                assert!(pages.iter().filter(|page| page.contains("marker")).count() >= 2);
            })
        },
    )
    .await;
}
