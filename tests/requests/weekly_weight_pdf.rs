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
