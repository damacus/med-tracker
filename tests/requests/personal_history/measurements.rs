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
            "components": [{"code": "mass", "value": "76.256", "unit": "kg"}]
        }
    });
    let created = browser
        .post(&base)
        .add_header("authorization", format!("Bearer {token}"))
        .json(&reading)
        .await;
    assert_eq!(created.status_code(), 201, "{}", created.text());
    let overview = browser
        .get(&format!(
            "/households/{}/people/{}/health",
            fixture.household.slug, person.id
        ))
        .await;
    assert_eq!(overview.status_code(), 200);
    assert!(overview.text().contains("76.26 kg") && !overview.text().contains("76.256"));
    assert!(!overview.text().contains("Hide figures"));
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
    assert!(!household_read.text().contains("76.256"));

    let retained = browser.get(&personal).await;
    assert_eq!(retained.status_code(), 200, "{}", retained.text());
    assert_eq!(retained.header("cache-control"), "no-store");
    let request_id = retained.header("x-request-id");
    let audit = audits(&fixture, request_id.to_str()?).await;
    assert_eq!(audit.len(), 1);
    assert_ledger_outcome(&fixture, &audit[0], "success").await?;
    let payload: Value = retained.json();
    assert_eq!(payload["data"][0]["portable_id"], json!(id));
    assert_eq!(payload["data"][0]["components"][0]["value"], "76.256");
    assert_eq!(payload["data"][0]["created_by"], person.name);
    let care_history = browser
        .get(&format!("/profile/care-history/{}", person.id))
        .await;
    assert_eq!(care_history.status_code(), 200, "{}", care_history.text());
    assert!(care_history.text().contains(&personal));
    assert!(!care_history.text().contains("76.256"));
    let rendered = browser
        .get(&personal)
        .add_header("accept", "text/html")
        .await;
    assert_eq!(rendered.status_code(), 200, "{}", rendered.text());
    assert!(rendered.text().contains("76.26 kg"));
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
    assert!(!denied.text().contains("76.256"));
    drop(stranger);
    drop(browser);
    close_request(fixture, boot).await;
    Ok(())
}

#[tokio::test]
async fn personal_measurement_json_download_follows_the_subject() -> TestResult {
    let (fixture, boot) = boot_request_fixture().await;
    let token = fixture.token().await;
    let person = people::Entity::find_by_id(fixture.account.person_id)
        .one(&fixture.admin)
        .await?
        .ok_or("missing subject")?;
    let export = format!("/profile/care-history/{}/measurements/export", person.id);
    let mut browser = server(&boot);
    browser.save_cookies();
    install_browser_session(&mut browser, &boot, fixture.account.id).await;
    let base = format!("/api/v1/households/{}/measurements", fixture.household.id);
    let id = uuid::Uuid::new_v4();
    let created = browser
        .post(&base)
        .add_header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "measurement": {
                "portable_id": id,
                "person_id": person.portable_id,
                "kind": "temperature",
                "observed_at": "2026-10-25T01:30:00+01:00",
                "time_zone": "Europe/London",
                "components": [{"code": "temperature", "value": "98.6", "unit": "[degF]"}],
                "context": {"site": "oral"},
                "note": "private synthetic note"
            }
        }))
        .await;
    assert_eq!(created.status_code(), 201, "{}", created.text());
    fixture
        .membership_state(fixture.membership.permissions_version + 1, true)
        .await;

    let retained = browser.get(&export).await;
    assert_eq!(retained.status_code(), 200, "{}", retained.text());
    assert_eq!(retained.header("cache-control"), "no-store");
    assert!(
        retained
            .header("content-disposition")
            .to_str()?
            .starts_with("attachment;")
    );
    let request_id = retained.header("x-request-id");
    let audit = audits(&fixture, request_id.to_str()?).await;
    assert_eq!(audit.len(), 1);
    assert_ledger_outcome(&fixture, &audit[0], "success").await?;
    let payload: Value = retained.json();
    assert_eq!(payload["version"], 1);
    assert_eq!(payload["person_id"], person.portable_id);
    let rows = payload["measurements"]
        .as_array()
        .ok_or("missing measurements")?;
    assert_eq!(rows.len(), 1);
    let actual = &rows[0];
    assert_eq!(actual["portable_id"], json!(id));
    assert_eq!(
        actual["components"][0],
        json!({"code": "temperature", "value": "98.6", "unit": "[degF]"})
    );
    assert_eq!(
        actual["normalised_components"][0],
        json!({"code": "temperature", "value": "37", "unit": "Cel"})
    );
    assert_eq!(actual["observed_at"], "2026-10-25T01:30:00+01:00");
    assert_eq!(actual["local_date"], "2026-10-25");
    assert_eq!(actual["time_zone"], "Europe/London");
    assert_eq!(actual["context"]["site"], "oral");
    assert_eq!(actual["created_by"], person.name);
    assert_eq!(actual["note"], Value::Null);

    let base = format!("/profile/care-history/{}/measurements", person.id);
    let overview = browser
        .get(&format!("{base}?overview=true"))
        .add_header("accept", "text/html")
        .await;
    assert_eq!(overview.status_code(), 200, "{}", overview.text());
    assert!(overview.text().contains("Temperature"));
    assert!(overview.text().contains("Download measurement JSON"));
    assert!(overview.text().contains(&export));
    assert!(!overview.text().contains("98.6"));
    let history = browser
        .get(&format!("{base}?kind=temperature"))
        .add_header("accept", "text/html")
        .await;
    assert_eq!(history.status_code(), 200, "{}", history.text());
    assert!(history.text().contains("98.6 °F"));
    assert!(history.text().contains("01:30 +01:00"));

    let stale = browser.get(&format!("{export}?note_id={id}:2")).await;
    assert_eq!(stale.status_code(), 409);
    assert!(!stale.text().contains("private synthetic note"));
    let selected = browser.get(&format!("{export}?note_id={id}:1")).await;
    assert_eq!(selected.status_code(), 200);
    assert_eq!(
        selected.json::<Value>()["measurements"][0]["note"],
        "private synthetic note"
    );

    let mut stranger = server(&boot);
    stranger.save_cookies();
    install_browser_session(&mut stranger, &boot, fixture.foreign.account.id).await;
    let denied = stranger.get(&export).await;
    assert_eq!(denied.status_code(), 403, "{}", denied.text());
    assert!(!denied.text().contains("98.6"));
    drop(stranger);
    drop(browser);
    close_request(fixture, boot).await;
    Ok(())
}
