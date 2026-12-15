use super::*;

#[tokio::test]
async fn personal_history_measurements_follow_subject_after_leaving_household() -> TestResult {
    let (fixture, boot) = boot_request_fixture().await;
    let token = fixture.token().await;
    let person = people::Entity::find_by_id(fixture.account.person_id)
        .one(&fixture.admin)
        .await?
        .ok_or("missing subject")?;
    let personal = format!("/profile/care-history/{}/measurements", person.id);
    let mut browser = server(&boot);
    browser.save_cookies();
    install_browser_session(&mut browser, &boot, fixture.account.id).await;
    let empty = browser.get(&personal).await;
    assert_eq!(empty.status_code(), 200, "{}", empty.text());
    let payload: Value = empty.json();
    assert_eq!(payload["data"], json!([]));

    let base = format!("/api/v1/households/{}/measurements", fixture.household.id);
    let id = uuid::Uuid::new_v4();
    let reading = json!({
        "measurement": {
            "portable_id": id,
            "person_id": person.portable_id,
            "kind": "body_weight",
            "observed_at": "2026-10-25T01:30:00+01:00",
            "time_zone": "Europe/London",
            "components": [{"code": "mass", "value": "76.25", "unit": "kg"}]
        }
    });
    let created = browser
        .post(&base)
        .add_header("authorization", format!("Bearer {token}"))
        .json(&reading)
        .await;
    assert_eq!(created.status_code(), 201, "{}", created.text());
    let household_view = format!(
        "/households/{}/people/{}/measurements",
        fixture.household.slug, person.id
    );
    for (action, hidden) in [("hide", true), ("show", false), ("hide", true)] {
        let page = browser.get(&household_view).await;
        assert_eq!(page.status_code(), 200, "{}", page.text());
        let html = page.text();
        let csrf = administration_overview::authenticity_token(&html)
            .ok_or("missing preference CSRF token")?;
        let updated = browser
            .post(&household_view)
            .add_header("sec-fetch-site", "same-origin")
            .form(&[
                ("authenticity_token", csrf),
                ("person_id", person.portable_id.as_str()),
                ("action", action),
            ])
            .await;
        assert_eq!(updated.status_code(), 303, "{}", updated.text());
        let history = browser.get(&personal).await;
        assert_eq!(history.status_code(), 200, "{}", history.text());
        let payload: Value = history.json();
        assert_eq!(payload["hidden"], hidden);
        assert_eq!(
            payload["data"]
                .as_array()
                .ok_or("missing history")?
                .is_empty(),
            hidden
        );
        let html = browser
            .get(&personal)
            .add_header("accept", "text/html")
            .await;
        assert_eq!(html.status_code(), 200, "{}", html.text());
        assert_eq!(html.text().contains("76.25"), !hidden);
    }
    fixture
        .membership_state(fixture.membership.permissions_version + 1, true)
        .await;

    let household_read = browser
        .get(&format!("{base}/{id}"))
        .add_header("authorization", format!("Bearer {token}"))
        .await;
    assert!(
        matches!(household_read.status_code().as_u16(), 401 | 403 | 404),
        "{}",
        household_read.text()
    );
    assert!(!household_read.text().contains("76.25"));

    let hidden = browser.get(&personal).await;
    assert_eq!(hidden.status_code(), 200, "{}", hidden.text());
    assert_eq!(hidden.json::<Value>()["data"], json!([]));
    let hidden_page = browser
        .get(&personal)
        .add_header("accept", "text/html")
        .await
        .text();
    assert!(!hidden_page.contains("76.25"));
    let csrf = administration_overview::authenticity_token(&hidden_page)
        .ok_or("missing personal preference CSRF token")?;
    let subject = person.id.to_string();
    let unrelated = fixture.foreign.account.person_id.to_string();
    for (authenticity, route_person, form_person) in [
        ("invalid-token", &subject, &subject),
        (csrf, &subject, &unrelated),
        (csrf, &unrelated, &unrelated),
    ] {
        let denied = browser
            .post(&format!(
                "/profile/care-history/{route_person}/measurements"
            ))
            .add_header("sec-fetch-site", "same-origin")
            .form(&[
                ("authenticity_token", authenticity),
                ("person_id", form_person.as_str()),
                ("action", "show"),
            ])
            .await;
        assert_eq!(denied.status_code(), 403, "{}", denied.text());
        assert!(!denied.text().contains("76.25"));
    }
    let shown = browser
        .post(&personal)
        .add_header("sec-fetch-site", "same-origin")
        .form(&[
            ("authenticity_token", csrf),
            ("person_id", subject.as_str()),
            ("action", "show"),
        ])
        .await;
    assert_eq!(shown.status_code(), 303, "{}", shown.text());

    let retained = browser.get(&personal).await;
    assert_eq!(retained.status_code(), 200, "{}", retained.text());
    assert_eq!(retained.header("cache-control"), "no-store");
    let request_id = retained.header("x-request-id");
    let audit = audits(&fixture, request_id.to_str()?).await;
    assert_eq!(audit.len(), 1);
    assert_ledger_outcome(&fixture, &audit[0], "success").await?;
    let payload: Value = retained.json();
    assert_eq!(payload["data"][0]["portable_id"], json!(id));
    assert_eq!(payload["data"][0]["components"][0]["value"], "76.25");
    assert_eq!(payload["data"][0]["created_by"], person.name);
    let care_history = browser
        .get(&format!("/profile/care-history/{}", person.id))
        .await;
    assert_eq!(care_history.status_code(), 200, "{}", care_history.text());
    assert!(care_history.text().contains(&personal));
    assert!(!care_history.text().contains("76.25"));
    let rendered = browser
        .get(&personal)
        .add_header("accept", "text/html")
        .await;
    assert_eq!(rendered.status_code(), 200, "{}", rendered.text());
    assert!(rendered.text().contains("76.25 kg"));
    assert!(rendered.text().contains("2026-10-25"));
    assert!(rendered.text().contains("01:30 +01:00"));
    assert!(
        rendered
            .text()
            .contains(&format!("Recorded by {}", person.name))
    );

    let mut stranger = server(&boot);
    stranger.save_cookies();
    install_browser_session(&mut stranger, &boot, fixture.foreign.account.id).await;
    let denied = stranger.get(&personal).await;
    assert_eq!(denied.status_code(), 403, "{}", denied.text());
    assert!(!denied.text().contains("76.25"));
    drop(stranger);
    drop(browser);
    close_request(fixture, boot).await;
    Ok(())
}
