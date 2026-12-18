use super::*;
use med_tracker::models::_entities::{people, security_audit_events};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn input_value<'a>(root: scraper::ElementRef<'a>, selector: &str) -> Option<&'a str> {
    root.select(&scraper::Selector::parse(selector).unwrap())
        .next()
        .and_then(|field| field.attr("value"))
}

#[tokio::test]
async fn weekly_weight_pdf_requires_one_authorised_explicit_download_choice() -> TestResult {
    use scraper::{Html, Selector};

    let (fixture, boot) = boot_request_fixture().await;
    let person = people::Entity::find_by_id(fixture.account.person_id)
        .one(&fixture.admin)
        .await?
        .ok_or("missing report subject")?;
    let url = format!("/households/{}/reports", fixture.household.slug);
    let download = format!("{url}/health-history");
    let collection = format!("/api/v1/households/{}/measurements", fixture.household.id);
    let token = fixture.token().await;
    let mut viewer = server(&boot);
    viewer.save_cookies();
    select_request_household(&mut viewer, &fixture, &boot).await?;
    let mut second = server(&boot);
    second.save_cookies();
    install_browser_session(&mut second, &boot, fixture.foreign.account.id).await;
    for (person_id, local, value, unit) in [
        (
            person.portable_id.as_str(),
            "2025-12-29T09:00:00Z",
            "130.51",
            "kg",
        ),
        (
            person.portable_id.as_str(),
            "2025-12-30T09:00:00Z",
            "70",
            "kg",
        ),
        (
            person.portable_id.as_str(),
            "2025-12-30T10:00:00Z",
            "176.36980975",
            "[lb_av]",
        ),
        (
            person.portable_id.as_str(),
            "2025-12-31T09:00:00Z",
            "85.62",
            "kg",
        ),
        (
            person.portable_id.as_str(),
            "2026-01-12T09:00:00Z",
            "81.43",
            "kg",
        ),
        (
            person.portable_id.as_str(),
            "2026-01-19T09:00:00Z",
            "80.71",
            "kg",
        ),
        (
            person.portable_id.as_str(),
            "2026-01-26T09:00:00Z",
            "81.08",
            "kg",
        ),
        (
            person.portable_id.as_str(),
            "2026-01-29T09:00:00Z",
            "120.17",
            "kg",
        ),
        (
            fixture.minor.portable_id.as_str(),
            "2025-12-30T09:00:00Z",
            "102.91",
            "kg",
        ),
    ] {
        let created = viewer
            .post(&collection)
            .add_header("authorization", format!("Bearer {token}"))
            .json(&json!({"measurement": {
                "portable_id": uuid::Uuid::new_v4(),
                "person_id": person_id,
                "kind": "body_weight",
                "observed_at": local,
                "time_zone": "Etc/UTC",
                "components": [{"code": "mass", "unit": unit, "value": value}],
                "note": "Synthetic private weekly-weight note"
            }}))
            .await;
        assert_eq!(created.status_code(), 201, "{}", created.text());
    }
    let reports = viewer.get(&url).await;
    assert_eq!(reports.status_code(), 200);
    let id = person.id.to_string();
    let foreign = fixture.foreign.account.person_id.to_string();
    let before = "2025-12-30";
    let after = "2026-01-28";
    let get = viewer.get(&format!(
        "{download}?person_id={id}&start_date={before}&end_date={after}&weekly_weight=1&include_medication_takes=1"
    )).await;

    let markup = Html::parse_document(&reports.text());
    let form = markup
        .select(&Selector::parse("form[action$='/reports/health-history']").unwrap())
        .next()
        .ok_or("missing GP form")?;
    let csrf = input_value(form, "input[name=authenticity_token]").unwrap_or_default();
    let actor = input_value(form, "input[name=viewer_id]").unwrap_or_default();
    let fields = [
        ("authenticity_token", csrf),
        ("viewer_id", actor),
        ("person_id", id.as_str()),
        ("start_date", before),
        ("end_date", after),
        ("include_medication_takes", "1"),
    ];
    let post = |request: &TestServer| {
        request
            .post(&download)
            .add_header("sec-fetch-site", "same-origin")
    };
    let ordinary = post(&viewer).form(&fields).await;
    let mut chosen = fields.to_vec();
    chosen.push(("weekly_weight", "1"));
    let included = post(&viewer).form(&chosen).await;
    let mut long_range = chosen.clone();
    long_range[3].1 = "2025-01-27";
    let long_pdf = post(&viewer).form(&long_range).await;
    for response in [&get, &ordinary, &included, &long_pdf] {
        assert_eq!(response.status_code(), 200, "{}", response.text());
        assert_eq!(response.header("content-type"), "application/pdf");
        assert_eq!(response.header("cache-control"), "no-store");
        assert!(response.as_bytes().starts_with(b"%PDF-"));
    }

    for response in [&ordinary, &included] {
        let request_id = response.header("x-request-id");
        let audit = security_audit_events::Entity::find()
            .filter(security_audit_events::Column::HouseholdId.eq(fixture.household.id))
            .filter(security_audit_events::Column::RequestId.eq(request_id.to_str()?))
            .filter(security_audit_events::Column::EventType.eq("health_history_report.downloaded"))
            .one(&fixture.admin)
            .await?
            .ok_or("missing protected download audit")?;
        assert_eq!(audit.actor_account_id, Some(fixture.account.id));
        let metadata = audit.metadata.to_string();
        for detail in [
            "80.31",
            "81.43",
            "102.91",
            "Synthetic private weekly-weight note",
        ] {
            assert!(!metadata.contains(detail));
        }
    }

    let main_start = "form[data-reports-dates] input[name=start_date]";
    let export = Selector::parse("form[action$='/reports/health-history']").unwrap();
    let alert = Selector::parse("[role=alert]").unwrap();
    let persisted_consent = Selector::parse("input[name=weekly_weight]").unwrap();
    for fields in [&fields[..], &chosen[..]] {
        for (start, end, error) in [
            (
                "2026-01-13",
                "2025-12-30",
                "End date must be on or after start date.",
            ),
            (
                "2025-01-26",
                "2026-01-28",
                "GP health history date range cannot exceed 366 days.",
            ),
        ] {
            let mut form = fields.to_vec();
            form[3].1 = start;
            form[4].1 = end;
            let rejected = post(&viewer).form(&form).await;
            assert_eq!(rejected.status_code(), 422, "{}", rejected.text());
            assert_eq!(rejected.header("cache-control"), "no-store");
            let recovered = Html::parse_document(&rejected.text());
            assert!(
                recovered
                    .select(&alert)
                    .any(|node| node.text().collect::<String>().contains(error))
            );
            assert_eq!(
                input_value(recovered.root_element(), main_start),
                input_value(markup.root_element(), main_start),
            );
            let draft = recovered
                .select(&export)
                .next()
                .ok_or("missing recoverable GP form")?;
            assert_eq!(
                input_value(draft, "select[name=person_id] option[selected]"),
                Some(id.as_str())
            );
            assert_eq!(input_value(draft, "input[name=start_date]"), Some(start));
            assert_eq!(input_value(draft, "input[name=end_date]"), Some(end));
            assert!(draft.select(&persisted_consent).next().is_none());
        }
    }

    let mut rejected = Vec::new();
    for (index, value) in [
        (0, "invalid"),
        (1, foreign.as_str()),
        (2, foreign.as_str()),
        (3, "2025-2-01"),
        (6, "yes"),
    ] {
        let mut bad = chosen.clone();
        bad[index].1 = value;
        rejected.push(post(&viewer).form(&bad).await);
    }
    rejected.push(
        post(&viewer)
            .text(format!(
                "{}&weekly_weight=0",
                serde_urlencoded::to_string(&chosen)?
            ))
            .content_type("application/x-www-form-urlencoded")
            .await,
    );
    rejected.push(post(&second).form(&chosen).await);

    fixture
        .membership_state(fixture.membership.permissions_version + 1, true)
        .await;
    rejected.push(post(&viewer).form(&chosen).await);
    for response in rejected {
        assert!(
            !response.status_code().is_success(),
            "{:?}",
            response.status_code()
        );
        assert!(!response.as_bytes().starts_with(b"%PDF-"));
    }
    drop(second);
    drop(viewer);
    close_request(fixture, boot).await;
    Ok(())
}

#[tokio::test]
async fn measurement_report_download_keeps_one_pressure_pair_per_row_and_notes_opt_in() -> TestResult
{
    use scraper::{Html, Selector};

    let (fixture, boot) = boot_request_fixture().await;
    let person = people::Entity::find_by_id(fixture.account.person_id)
        .one(&fixture.admin)
        .await?
        .ok_or("missing report subject")?;
    let mut viewer = server(&boot);
    viewer.save_cookies();
    select_request_household(&mut viewer, &fixture, &boot).await?;
    let portable_id = uuid::Uuid::new_v4();
    let collection = format!("/api/v1/households/{}/measurements", fixture.household.id);
    let bearer = fixture.token().await;
    let created = viewer
        .post(&collection)
        .add_header("authorization", format!("Bearer {bearer}"))
        .json(&json!({"measurement": {
            "portable_id": portable_id,
            "person_id": person.portable_id,
            "kind": "blood_pressure",
            "observed_at": "2025-10-26T01:30:00+01:00",
            "time_zone": "Europe/London",
            "components": [
                {"code":"systolic", "unit":"mm[Hg]", "value":"127"},
                {"code":"diastolic", "unit":"mm[Hg]", "value":"83"},
                {"code":"pulse", "unit":"/min", "value":"67"}
            ],
            "note": "Synthetic private report note"
        }}))
        .await;
    assert_eq!(created.status_code(), 201, "{}", created.text());

    let report = format!(
        "/households/{}/reports/measurements",
        fixture.household.slug
    );
    let page = viewer.get(&report).await;
    assert_eq!(page.status_code(), 200, "{}", page.text());
    assert!(!page.text().contains("Synthetic private report note"));
    let welsh = viewer
        .get(&format!("{report}?locale=cy"))
        .add_header("accept-language", "en")
        .await;
    assert_eq!(welsh.status_code(), 200, "{}", welsh.text());
    assert!(welsh.text().contains("Adroddiad mesuriadau"));
    let document = Html::parse_document(&page.text());
    let form = document
        .select(&Selector::parse("form[action$='/reports/measurements']").unwrap())
        .next()
        .ok_or("missing measurement report form")?;
    let id = person.id.to_string();
    let fields = [
        (
            "authenticity_token",
            input_value(form, "input[name=authenticity_token]").ok_or("missing CSRF")?,
        ),
        (
            "viewer_id",
            input_value(form, "input[name=viewer_id]").ok_or("missing viewer")?,
        ),
        ("person_id", id.as_str()),
        ("start_date", "2025-10-25"),
        ("end_date", "2025-10-27"),
        ("blood_pressure", "1"),
        ("output", "csv"),
    ];
    let download = viewer
        .post(&report)
        .add_header("sec-fetch-site", "same-origin")
        .form(&fields)
        .await;
    assert_eq!(download.status_code(), 200, "{}", download.text());
    assert_eq!(download.header("content-type"), "text/csv; charset=utf-8");
    assert_eq!(download.header("cache-control"), "no-store");
    let csv = download.text();
    assert_eq!(csv.lines().count(), 2);
    for expected in [
        portable_id.to_string().as_str(),
        "127",
        "83",
        "67",
        "Europe/London",
        "+01:00",
    ] {
        assert!(
            csv.contains(expected),
            "the pressure row omitted {expected}"
        );
    }
    assert!(!csv.contains("Synthetic private report note"));
    let selected_note = format!("{portable_id}:1");
    let mut fields = fields.to_vec();
    fields.push(("note_id", &selected_note));
    let with_note = viewer
        .post(&report)
        .add_header("sec-fetch-site", "same-origin")
        .form(&fields)
        .await;
    assert_eq!(with_note.status_code(), 200);
    assert!(with_note.text().contains("Synthetic private report note"));

    let corrected = viewer
        .patch(&format!("{collection}/{portable_id}"))
        .add_header("authorization", format!("Bearer {bearer}"))
        .add_header("if-match", created.header("etag"))
        .json(&json!({"measurement": {
            "kind": "blood_pressure",
            "observed_at": "2025-10-26T01:30:00+01:00",
            "time_zone": "Europe/London",
            "components": [
                {"code":"systolic", "unit":"mm[Hg]", "value":"127"},
                {"code":"diastolic", "unit":"mm[Hg]", "value":"83"},
                {"code":"pulse", "unit":"/min", "value":"67"}
            ],
            "context": {"arm":"left", "posture":"seated"},
            "note": "Replacement private report note"
        }}))
        .await;
    assert_eq!(corrected.status_code(), 200, "{}", corrected.text());
    let stale = viewer
        .post(&report)
        .add_header("sec-fetch-site", "same-origin")
        .form(&fields)
        .await;
    assert_eq!(stale.status_code(), 409, "{}", stale.text());
    assert!(!stale.text().contains("Replacement private report note"));

    fields.pop();
    fields.push(("temperature", "1"));
    let zip = viewer
        .post(&report)
        .add_header("sec-fetch-site", "same-origin")
        .form(&fields)
        .await;
    assert_eq!(zip.status_code(), 200, "{}", zip.text());
    assert_eq!(zip.header("content-type"), "application/zip");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip.as_bytes()))?;
    assert_eq!(archive.len(), 2);
    let mut pressure_csv = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("blood_pressure.csv")?,
        &mut pressure_csv,
    )?;
    assert_eq!(pressure_csv.lines().count(), 2);
    assert!(pressure_csv.contains(&portable_id.to_string()));
    assert!(!pressure_csv.contains("Replacement private report note"));
    assert_eq!(
        archive.by_name("temperature.csv")?.name()?,
        "temperature.csv"
    );

    fields[6] = ("output", "preview");
    fields.push(("readings", "1"));
    fields.push(("units", "imperial"));
    let contextual = viewer
        .post(&report)
        .add_header("sec-fetch-site", "same-origin")
        .form(&fields)
        .await;
    assert_eq!(contextual.status_code(), 200, "{}", contextual.text());
    assert!(contextual.text().contains("Left"));
    assert!(contextual.text().contains("Seated"));
    assert!(
        !contextual
            .text()
            .contains("Replacement private report note")
    );
    fields[6] = ("output", "pdf");
    let pdf = viewer
        .post(&report)
        .add_header("sec-fetch-site", "same-origin")
        .form(&fields)
        .await;
    assert_eq!(pdf.status_code(), 200, "{}", pdf.text());
    assert_eq!(pdf.header("content-type"), "application/pdf");
    assert_eq!(pdf.header("cache-control"), "no-store");
    assert!(pdf.as_bytes().starts_with(b"%PDF-"));

    fixture
        .membership_state(fixture.membership.permissions_version + 1, true)
        .await;
    for output in ["csv", "pdf"] {
        fields[6] = ("output", output);
        let revoked = viewer
            .post(&report)
            .add_header("sec-fetch-site", "same-origin")
            .form(&fields)
            .await;
        assert!(!revoked.status_code().is_success());
        assert!(!revoked.as_bytes().starts_with(b"%PDF-"));
        assert!(!revoked.text().contains("Replacement private report note"));
    }
    close_request(fixture, boot).await;
    Ok(())
}

#[tokio::test]
async fn measurement_report_preserves_hidden_weight_until_explicit_disclosure() -> TestResult {
    use scraper::{Html, Selector};

    let (fixture, boot) = boot_request_fixture().await;
    let person = people::Entity::find_by_id(fixture.account.person_id)
        .one(&fixture.admin)
        .await?
        .ok_or("missing report subject")?;
    let mut viewer = server(&boot);
    viewer.save_cookies();
    select_request_household(&mut viewer, &fixture, &boot).await?;
    let collection = format!("/api/v1/households/{}/measurements", fixture.household.id);
    let bearer = fixture.token().await;
    let created = viewer
        .post(&collection)
        .add_header("authorization", format!("Bearer {bearer}"))
        .json(&json!({"measurement": {
            "portable_id": uuid::Uuid::new_v4(),
            "person_id": person.portable_id,
            "kind": "body_weight",
            "observed_at": "2025-10-26T01:30:00+01:00",
            "time_zone": "Europe/London",
            "components": [{"code": "mass", "unit": "kg", "value": "79.876"}]
        }}))
        .await;
    assert_eq!(created.status_code(), 201, "{}", created.text());

    let report = format!(
        "/households/{}/reports/measurements",
        fixture.household.slug
    );
    let page = viewer.get(&report).await;
    assert_eq!(page.status_code(), 200, "{}", page.text());
    let document = Html::parse_document(&page.text());
    let form = document
        .select(&Selector::parse("form[action$='/reports/measurements']").unwrap())
        .next()
        .ok_or("missing measurement report form")?;
    let id = person.id.to_string();
    let mut fields = vec![
        (
            "authenticity_token",
            input_value(form, "input[name=authenticity_token]").ok_or("missing CSRF")?,
        ),
        (
            "viewer_id",
            input_value(form, "input[name=viewer_id]").ok_or("missing viewer")?,
        ),
        ("person_id", id.as_str()),
        ("start_date", "2025-10-25"),
        ("end_date", "2025-10-27"),
        ("body_weight", "1"),
        ("summary", "1"),
        ("readings", "1"),
        ("charts", "1"),
        ("output", "preview"),
    ];
    let preview = viewer
        .post(&report)
        .add_header("sec-fetch-site", "same-origin")
        .form(&fields)
        .await;
    assert_eq!(preview.status_code(), 200, "{}", preview.text());
    assert!(!preview.text().contains("79.876"));
    assert!(preview.text().contains("Weight figures are hidden"));
    *fields.last_mut().ok_or("missing report output")? = ("output", "csv");
    let blocked = viewer
        .post(&report)
        .add_header("sec-fetch-site", "same-origin")
        .form(&fields)
        .await;
    assert_eq!(blocked.status_code(), 403);
    assert!(!blocked.text().contains("79.876"));
    fields.push(("reveal_weight", "1"));
    fields.push(("reveal_weight_person", "0"));
    let mismatched = viewer
        .post(&report)
        .add_header("sec-fetch-site", "same-origin")
        .form(&fields)
        .await;
    assert_eq!(mismatched.status_code(), 403);
    fields.last_mut().unwrap().1 = id.as_str();
    let download = viewer
        .post(&report)
        .add_header("sec-fetch-site", "same-origin")
        .form(&fields)
        .await;
    assert_eq!(download.status_code(), 200, "{}", download.text());
    assert!(download.text().contains("79.876"));

    for (field, value) in &mut fields {
        match *field {
            "output" => *value = "preview",
            "summary" | "charts" | "readings" => *value = "0",
            _ => {}
        }
    }
    fields.push(("weight_average", "calendar_week"));
    let averages = viewer
        .post(&report)
        .add_header("sec-fetch-site", "same-origin")
        .form(&fields)
        .await;
    assert_eq!(averages.status_code(), 200, "{}", averages.text());
    let markup = averages.text();
    assert!(markup.contains("Calendar-week Weight averages"));
    assert!(markup.contains("data-weight-average"));
    let document = Html::parse_document(&markup);
    let tables = Selector::parse("table").unwrap();
    let mut tables = document.select(&tables);
    let average_table = tables.next().ok_or("missing weekly average table")?;
    let cells = average_table.text().collect::<String>();
    assert!(cells.contains("Average (kg)"));
    assert!(cells.contains("79.876"));
    assert!(
        tables.next().is_none(),
        "an individual reading table was shown"
    );
    close_request(fixture, boot).await;
    Ok(())
}
