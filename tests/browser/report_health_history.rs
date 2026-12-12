use crate::harness;
use chrono::NaiveDate;
use med_tracker::models::_entities::{health_events, medication_takes, security_audit_events};
use playwright_rs::{expect, protocol::Viewport};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, QueryOrder, Set};
use serde_json::Value;
use std::collections::HashMap;

const REPORTS: &str = "/households/persistence-fixture/reports";
const FORM: &str = "form[action$='/reports/health-history']";
const DATES: &str = "start_date=2026-07-01&end_date=2026-07-02";
const FILENAME: &str = "medtracker-health-history-2026-07-01-to-2026-07-02.pdf";

async fn seed_history(journey: &harness::Journey) {
    for (person, date, title) in [
        (73001, 2, "Selected history entry"),
        (73002, 2, "Another person's entry"),
        (73001, 3, "Later history entry"),
    ] {
        let day = NaiveDate::from_ymd_opt(2026, 7, date).unwrap();
        let recorded_at = day.and_hms_opt(12, 0, 0).unwrap();
        health_events::ActiveModel {
            household_id: Set(72001),
            person_id: Set(person),
            event_kind: Set(0),
            title: Set(title.into()),
            started_on: Set(day),
            ended_on: Set(Some(day)),
            created_at: Set(recorded_at),
            updated_at: Set(recorded_at),
            portable_id: Set(uuid::Uuid::new_v4().to_string()),
            ..Default::default()
        }
        .insert(&journey.admin)
        .await
        .unwrap();
    }
    let recorded_at = NaiveDate::from_ymd_opt(2026, 7, 2)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    medication_takes::ActiveModel {
        household_id: Set(72001),
        person_medication_id: Set(Some(81001)),
        taken_from_medication_id: Set(Some(80001)),
        taken_at: Set(Some(recorded_at)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(17, 0))),
        dose_unit: Set(Some("tablet".into())),
        created_at: Set(recorded_at),
        updated_at: Set(recorded_at),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        ..Default::default()
    }
    .insert(&journey.admin)
    .await
    .unwrap();
}

fn assert_pdf_text(path: &std::path::Path, include_takes: bool) {
    let output = std::process::Command::new("pdftotext")
        .arg(path)
        .arg("-")
        .output()
        .expect("Poppler pdftotext required for MEDTRACKER_VERIFY_REPORT_PDF");
    assert!(output.status.success());
    let content = String::from_utf8(output.stdout).unwrap();
    let text = content.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(text.contains("Synthetic adult"), "{text}");
    assert!(text.contains("2026-07-01"), "{text}");
    assert!(text.contains("2026-07-02"), "{text}");
    assert!(text.contains("Selected history entry"), "{text}");
    assert!(!text.contains("Later history entry"), "{text}");
    assert!(!text.contains("Another person's entry"), "{text}");
    assert_eq!(
        text.contains("Medication administrations appendix"),
        include_takes,
        "{text}"
    );
    assert_eq!(
        text.split_whitespace()
            .any(|word| matches!(word, "17" | "17.00")),
        include_takes,
        "{text}"
    );
}

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn health_history_download_is_keyboard_accessible_and_audited() {
    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| {
        Box::pin(async move {
            seed_history(journey).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            let url = format!("{}{REPORTS}?person_id=73001&{DATES}", journey.origin);
            let form = page.locator(FORM);
            let checkbox = form.locator("input[type=checkbox]");
            let submit = form.locator("button[type=submit]");
            for (size, width, height, include) in [
                ("desktop", 1440, 1000, false),
                ("mobile", 390, 844, true),
            ] {
                page.set_viewport_size(Viewport { width, height }).await.unwrap();
                assert!(page.goto(&url, None).await.unwrap().unwrap().ok());
                expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
                expect(form.locator("select option[value='73002']")).to_have_count(0).await.unwrap();
                expect(form.locator("select option[value='73005']")).to_have_count(0).await.unwrap();
                assert!(!checkbox.is_checked().await.unwrap());
                checkbox.focus().await.unwrap();
                if include {
                    page.keyboard().press("Space", None).await.unwrap();
                    assert!(checkbox.is_checked().await.unwrap());
                }
                page.keyboard().press("Tab", None).await.unwrap();
                expect(submit.clone()).to_be_focused().await.unwrap();
                page.evaluate::<bool>(
                    "() => { document.getElementById('gp-title').scrollIntoView({block:'start'}); return true; }",
                    None::<()>,
                ).await.unwrap();
                harness::capture(page, &format!("health-history-reports-{size}")).await;
                let pending = page.expect_download(Some(15_000.0)).await.unwrap();
                page.keyboard().press("Enter", None).await.unwrap();
                let download = pending.wait().await.unwrap();
                assert_eq!(download.suggested_filename(), FILENAME);
                let path = download.path().await.unwrap().unwrap();
                let bytes = std::fs::read(&path).unwrap();
                assert!(bytes.starts_with(b"%PDF-1.7"));
                assert!(bytes.windows(b"/FontFile2".len()).any(|window| window == b"/FontFile2"));
                if std::env::var_os("MEDTRACKER_VERIFY_REPORT_PDF").is_some() {
                    assert_pdf_text(&path, include);
                }
            }

            let request = page.context().unwrap().request().await.unwrap();
            let response = request.get(
                &format!("{}{REPORTS}/health-history?person_id=73001&{DATES}&include_medication_takes=0", journey.origin),
                None,
            ).await.unwrap();
            assert_eq!(response.status(), 200);
            let headers = response.headers();
            assert_eq!(headers["content-type"], "application/pdf");
            assert_eq!(headers["content-disposition"], format!("attachment; filename=\"{FILENAME}\""));
            assert_eq!(headers["cache-control"], "no-store");

            let events = security_audit_events::Entity::find()
                .filter(security_audit_events::Column::HouseholdId.eq(72001))
                .filter(security_audit_events::Column::EventType.eq("health_history_report.downloaded"))
                .order_by_asc(security_audit_events::Column::Id)
                .all(&journey.admin)
                .await.unwrap();
            assert_eq!(events.len(), 3);
            for (event, include) in events.iter().zip([false, true, false]) {
                assert_eq!(event.actor_account_id, Some(71001));
                assert_eq!(event.metadata["person_id"], 73001);
                assert_eq!(event.metadata["start_date"], "2026-07-01");
                assert_eq!(event.metadata["end_date"], "2026-07-02");
                assert_eq!(event.metadata["include_medication_takes"], include);
                assert_eq!(event.metadata["format"], "pdf");
                assert_eq!(event.metadata["outcome"], "success");
            }
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn health_history_rejects_inaccessible_people_and_retains_invalid_filters() {
    harness::journey(Viewport { width: 390, height: 844 }, |journey| {
        Box::pin(async move {
            harness::sign_in(journey).await;
            let page = &journey.page;
            let url = format!("{}{REPORTS}/health-history", journey.origin);
            for person in [73002, 73005, i64::MAX] {
                let response = page.goto(&format!("{url}?person_id={person}&{DATES}"), None)
                    .await.unwrap().unwrap();
                assert_eq!(response.status(), 404);
                assert!(!response.all_headers().await.unwrap().contains_key("content-disposition"));
            }

            let form = page.locator(FORM);
            for (start, end, field, message) in [
                ("2026-07-1", "2026-07-02", "start_date", "Enter a start date in YYYY-MM-DD format."),
                ("2026-07-01", "2026-07-2", "end_date", "Enter an end date in YYYY-MM-DD format."),
                ("2026-07-03", "2026-07-02", "end_date", "End date must be on or after start date."),
                ("2025-07-01", "2026-07-03", "end_date", "Report date range cannot exceed 366 days."),
            ] {
                let response = page.goto(
                    &format!("{url}?person_id=73001&start_date={start}&end_date={end}&include_medication_takes=1"),
                    None,
                ).await.unwrap().unwrap();
                assert_eq!(response.status(), 422);
                assert!(!response.all_headers().await.unwrap().contains_key("content-disposition"));
                expect(form.locator("[role=alert]")).to_contain_text(message).await.unwrap();
                expect(form.locator("select")).to_have_value("73001").await.unwrap();
                for (name, value) in [("start_date", start), ("end_date", end)] {
                    expect(form.locator(&format!("[name={name}]"))).to_have_value(value).await.unwrap();
                }
                expect(form.locator("input[type=checkbox]")).to_be_checked().await.unwrap();
                let invalid = form.locator(&format!("[name={field}]"));
                expect(invalid.clone()).to_have_attribute("aria-invalid", "true").await.unwrap();
                expect(invalid).to_have_attribute("aria-describedby", "health-history-error").await.unwrap();
            }
            assert!(
                security_audit_events::Entity::find()
                    .filter(security_audit_events::Column::HouseholdId.eq(72001))
                    .filter(security_audit_events::Column::EventType.eq("health_history_report.downloaded"))
                    .one(&journey.admin)
                    .await.unwrap()
                    .is_none()
            );
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn health_history_form_labels_and_validation_are_localised() {
    harness::journey(Viewport { width: 390, height: 844 }, |journey| {
        Box::pin(async move {
            harness::sign_in(journey).await;
            let page = &journey.page;
            for (language, source) in [
                ("en", include_str!("../../assets/reports/locales/en.yml")),
                ("cy", include_str!("../../assets/reports/locales/cy.yml")),
                ("ga", include_str!("../../assets/reports/locales/ga.yml")),
                ("es", include_str!("../../assets/reports/locales/es.yml")),
                ("pt", include_str!("../../assets/reports/locales/pt.yml")),
            ] {
                let catalogue: Value = serde_yaml_ng::from_str(source).unwrap();
                let labels = &catalogue[language]["reports"]["browser"];
                page.set_extra_http_headers(HashMap::from([("Accept-Language".into(), language.into())]))
                    .await.unwrap();
                let response = page.goto(
                    &format!("{}{REPORTS}/health-history?person_id=73001&start_date=2026-07-03&end_date=2026-07-02", journey.origin),
                    None,
                ).await.unwrap().unwrap();
                assert_eq!(response.status(), 422);
                expect(page.locator("html")).to_have_attribute("lang", language).await.unwrap();
                let form = page.locator(FORM);
                for (key, selector) in [
                    ("person_label", "label:has(select)"),
                    ("start_date_label", "label:has([name=start_date])"),
                    ("end_date_label", "label:has([name=end_date])"),
                    ("include_medication_takes", "label:has(input[type=checkbox])"),
                    ("download", "button[type=submit]"),
                ] {
                    expect(form.locator(selector)).to_contain_text(labels[key].as_str().unwrap()).await.unwrap();
                }
                expect(form.locator("[role=alert]"))
                    .to_contain_text(labels["errors"]["date_order"].as_str().unwrap()).await.unwrap();
            }
        })
    }).await;
}
