use super::*;
use med_tracker::models::_entities::{health_event_entries, medication_dose_occurrences};

#[tokio::test]
async fn health_timeline_preserves_episode_clocks_and_date_only_precision() -> TestResult {
    let (fixture, boot) = boot_request_fixture().await;
    let person_id = fixture.account.person_id;
    let began = "2026-10-24".parse::<chrono::NaiveDate>()?;
    let ended = "2026-10-25".parse::<chrono::NaiveDate>()?;
    let now = chrono::Utc::now().naive_utc();
    let episode = health_events::ActiveModel {
        household_id: Set(fixture.household.id),
        person_id: Set(person_id),
        started_on: Set(began),
        started_time: Set(Some("23:15:00".parse()?)),
        ended_on: Set(Some(ended)),
        ended_time: Set(Some("04:30:00".parse()?)),
        time_zone: Set(Some("Europe/Paris".into())),
        event_kind: Set(0),
        title: Set("Fictional timed episode title".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await?;
    let date_only = health_events::ActiveModel {
        household_id: Set(fixture.household.id),
        person_id: Set(person_id),
        started_on: Set(ended),
        event_kind: Set(0),
        title: Set("Fictional date-only episode title".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await?;
    let timeline = format!("/profile/care-history/{person_id}/timeline");
    let mut browser = server(&boot);
    browser.save_cookies();
    install_browser_session(&mut browser, &boot, fixture.account.id).await;
    let response = browser
        .get(&format!("{timeline}?from={began}&to={ended}&kind=episodes"))
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    let html = response.text();
    assert!(!html.contains(&episode.title) && !html.contains(&date_only.title));
    let ended_row = format!("row-episode-ended-{}", episode.id);
    let date_only_row = format!("row-episode-began-{}", date_only.id);
    let end_position = html.find(&ended_row).ok_or("missing timed end row")?;
    let date_only_position = html.find(&date_only_row).ok_or("missing date-only row")?;
    assert!(
        end_position < date_only_position,
        "timed rows precede date-only rows"
    );
    assert!(
        html.contains("23:15 +02:00 Europe/Paris"),
        "missing original start clock"
    );
    assert!(
        html.contains("04:30 +01:00 Europe/Paris"),
        "missing original end clock"
    );
    let date_only_link = html[date_only_position..].split("</a>").next().unwrap();
    assert!(date_only_link.contains("Time not recorded"));
    let source = browser
        .get(&format!("{timeline}/source/episode-ended/{}", episode.id))
        .await;
    assert_eq!(source.status_code(), 200, "{}", source.text());
    assert!(source.text().contains("04:30") && source.text().contains("Europe/Paris"));
    drop(browser);
    close_request(fixture, boot).await;
    Ok(())
}

#[tokio::test]
async fn health_timeline_projects_neutral_rows_and_rechecks_source_access() -> TestResult {
    let (fixture, boot) = boot_request_fixture().await;
    let person_id = fixture.account.person_id;
    let now = chrono::Utc::now();
    let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 12).ok_or("invalid fixture day")?;
    let episode = health_events::ActiveModel {
        household_id: Set(fixture.household.id),
        person_id: Set(person_id),
        started_on: Set(day - chrono::Days::new(90)),
        event_kind: Set(0),
        title: Set("Fictional private episode title".into()),
        created_at: Set(now.naive_utc()),
        updated_at: Set(now.naive_utc()),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await?;
    let entry = health_event_entries::ActiveModel {
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        household_id: Set(fixture.household.id),
        person_id: Set(person_id),
        health_event_id: Set(episode.id),
        occurred_on: Set(day),
        body: Set("Fictional private journal text".into()),
        recorded_by_membership_id: Set(Some(fixture.membership.id)),
        created_at: Set(now.fixed_offset()),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await?;
    let history = format!("/profile/care-history/{person_id}");
    let timeline = format!("{history}/timeline");
    let page = format!("{timeline}?from={day}&to={day}&kind=notes");
    let source = format!("{timeline}/source/note/{}", entry.id);
    let mut browser = server(&boot);
    browser.save_cookies();
    install_browser_session(&mut browser, &boot, fixture.account.id).await;
    let response = browser.get(&page).await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    assert_eq!(response.header("cache-control"), "no-store");
    let html = response.text();
    assert!(html.contains("Health timeline"));
    assert!(html.contains("Time not recorded"));
    assert!(html.contains("Journal entry"));
    assert!(html.contains(&source));
    assert!(!html.contains(&episode.title));
    assert!(!html.contains(&entry.body));
    let audit = audits(&fixture, response.header("x-request-id").to_str()?).await;
    assert_eq!(audit.len(), 1);
    assert_ledger_outcome(&fixture, &audit[0], "success").await?;
    let history = browser.get(&history).await;
    assert!(history.text().contains(&timeline));
    let response = browser.get(&source).await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    assert_eq!(response.header("cache-control"), "no-store");
    assert!(response.text().contains(&entry.body));
    let mut stranger = server(&boot);
    stranger.save_cookies();
    install_browser_session(&mut stranger, &boot, fixture.foreign.account.id).await;
    for path in [&page, &source] {
        let denied = stranger.get(path).await;
        assert_eq!(denied.status_code(), 403, "{}", denied.text());
        assert_eq!(denied.header("cache-control"), "no-store");
        assert!(!denied.text().contains(&episode.title));
        assert!(!denied.text().contains(&entry.body));
    }
    drop(stranger);
    drop(browser);
    close_request(fixture, boot).await;
    Ok(())
}

#[tokio::test]
async fn health_timeline_uses_the_care_day_and_only_current_dose_outcomes() -> TestResult {
    let (fixture, boot) = boot_request_fixture().await;
    let mut household = fixture.household.clone().into_active_model();
    household.timezone = Set("Europe/Paris".into());
    household.update(&fixture.admin).await?;
    let taken_at = "2026-12-11T23:30:00".parse::<chrono::NaiveDateTime>()?;
    let due_at = "2026-12-12T07:00:00".parse::<chrono::NaiveDateTime>()?;
    let day = due_at.date();
    let recorded_at = due_at + chrono::Duration::days(2);
    let assignment = person_medications::Entity::find()
        .filter(person_medications::Column::PersonId.eq(fixture.account.person_id))
        .one(&fixture.admin)
        .await?
        .ok_or("missing assignment")?;
    let take = medication_takes::ActiveModel {
        household_id: Set(fixture.household.id),
        person_medication_id: Set(Some(assignment.id)),
        taken_from_medication_id: Set(Some(fixture.medication.id)),
        taken_at: Set(Some(taken_at)),
        created_at: Set(taken_at),
        updated_at: Set(taken_at),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await?;
    for (position, outcome, take_id, resolution) in [
        (1, "taken", Some(take.id), Some(taken_at)),
        (2, "not_taken", None, Some(recorded_at)),
        (3, "open", None, None),
    ] {
        medication_dose_occurrences::ActiveModel {
            household_id: Set(fixture.household.id),
            person_medication_id: Set(Some(assignment.id)),
            portable_id: Set(uuid::Uuid::new_v4().to_string()),
            window_starts_on: Set(day),
            window_ends_on: Set(Some(day)),
            scheduled_at: Set(Some(due_at)),
            position: Set(position),
            outcome: Set(outcome.into()),
            medication_take_id: Set(take_id),
            resolved_at: Set(resolution),
            resolved_by_membership_id: Set(resolution.map(|_| fixture.membership.id)),
            created_at: Set(taken_at),
            updated_at: Set(recorded_at),
            ..Default::default()
        }
        .insert(&fixture.admin)
        .await?;
    }
    let mut browser = server(&boot);
    browser.save_cookies();
    install_browser_session(&mut browser, &boot, fixture.account.id).await;
    let response = browser
        .get(&format!(
            "/profile/care-history/{}/timeline?from={day}&to={day}&kind=doses",
            fixture.account.person_id,
        ))
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    let html = response.text();
    assert!(html.contains("00:30"));
    assert_eq!(html.matches(">Dose taken</a>").count(), 1);
    assert_eq!(html.matches(">Not taken</a>").count(), 1);
    assert!(html.contains("08:00"));
    let window_starts_on = day - chrono::Days::new(3);
    let window_ends_on = day - chrono::Days::new(1);
    medication_dose_occurrences::ActiveModel {
        household_id: Set(fixture.household.id),
        person_medication_id: Set(Some(assignment.id)),
        portable_id: Set(uuid::Uuid::new_v4().to_string()),
        window_starts_on: Set(window_starts_on),
        window_ends_on: Set(Some(window_ends_on)),
        position: Set(4),
        outcome: Set("not_taken".into()),
        resolved_at: Set(Some(recorded_at)),
        resolved_by_membership_id: Set(Some(fixture.membership.id)),
        created_at: Set(taken_at),
        updated_at: Set(recorded_at),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await?;
    let timeline = format!(
        "/profile/care-history/{}/timeline",
        fixture.account.person_id
    );
    let recorded_day = recorded_at.date();
    let response = browser
        .get(&format!(
            "{timeline}?from={recorded_day}&to={recorded_day}&kind=doses"
        ))
        .await;
    let html = response.text();
    assert_eq!(response.status_code(), 200, "{html}");
    assert_eq!(html.matches(">Not taken</a>").count(), 1);
    let refusal = html
        .split_once(">Not taken</a>")
        .and_then(|(_, rest)| rest.split_once("</li>"))
        .map(|(row, _)| row)
        .ok_or("missing refusal row")?;
    assert!(refusal.contains("Recorded") && refusal.contains("08:00"));
    assert!(refusal.contains(&window_starts_on.to_string()));
    assert!(refusal.contains(&window_ends_on.to_string()));
    let empty = browser
        .get(&format!(
            "{timeline}?from={window_starts_on}&to={window_ends_on}&kind=doses"
        ))
        .await;
    assert_eq!(empty.status_code(), 200);
    assert!(!empty.text().contains(">Not taken</a>"));

    let transition = "2026-10-25";
    let mut administrations = Vec::new();
    for clock in ["00:30:00", "01:30:00"] {
        let instant = format!("{transition}T{clock}").parse::<chrono::NaiveDateTime>()?;
        let take = medication_takes::ActiveModel {
            household_id: Set(fixture.household.id),
            person_medication_id: Set(Some(assignment.id)),
            taken_from_medication_id: Set(Some(fixture.medication.id)),
            taken_at: Set(Some(instant)),
            created_at: Set(instant),
            updated_at: Set(instant),
            ..Default::default()
        }
        .insert(&fixture.admin)
        .await?;
        administrations.push(format!("row-administration-{}", take.id));
    }
    let response = browser
        .get(&format!(
            "{timeline}?from={transition}&to={transition}&kind=doses"
        ))
        .await;
    let html = response.text();
    assert_eq!(response.status_code(), 200, "{html}");
    assert!(html.contains("02:30 +01:00 Europe/Paris"));
    assert!(html.contains("02:30 +02:00 Europe/Paris"));
    let earlier = html
        .find(&administrations[0])
        .ok_or("missing earlier dose")?;
    let later = html.find(&administrations[1]).ok_or("missing later dose")?;
    assert!(later < earlier);
    drop(browser);
    close_request(fixture, boot).await;
    Ok(())
}

#[tokio::test]
async fn health_timeline_weight_visibility_is_saved_and_checked_on_source_reads() -> TestResult {
    let (fixture, boot) = boot_request_fixture().await;
    let person = people::Entity::find_by_id(fixture.account.person_id)
        .one(&fixture.admin)
        .await?
        .ok_or("missing subject")?;
    let readings: Vec<_> = (0..45).map(|_| uuid::Uuid::new_v4()).collect();
    let reading = readings[0];
    let mut viewer = server(&boot);
    viewer.save_cookies();
    install_browser_session(&mut viewer, &boot, fixture.account.id).await;
    let measurements = format!("/api/v1/households/{}/measurements", fixture.household.id);
    let token = fixture.token().await;
    let attributes = |reading, value| {
        json!({"measurement": {
            "portable_id": reading,
            "person_id": person.portable_id,
            "kind": "body_weight",
            "observed_at": "2026-12-12T08:30:00+00:00",
            "time_zone": "Europe/London",
            "components": [{"code": "mass", "value": value, "unit": "kg"}]
        }})
    };
    for id in &readings {
        let created = viewer
            .post(&measurements)
            .add_header("authorization", format!("Bearer {token}"))
            .json(&attributes(*id, "76.256"))
            .await;
        assert_eq!(created.status_code(), 201, "{}", created.text());
    }
    let timeline = format!("/profile/care-history/{}/timeline", person.id);
    let query = "?from=2026-12-12&to=2026-12-12&kind=measurements";
    let page = format!("{timeline}{query}");
    let source = format!("{timeline}/source/weight/{reading}");
    let get_page = |browser: &TestServer| browser.get(&page);
    let hidden = get_page(&viewer).await;
    assert_eq!(hidden.status_code(), 200, "{}", hidden.text());
    assert!(hidden.text().contains("Weight recorded"));
    assert_eq!(hidden.text().matches(">Show weights</button>").count(), 1);
    assert!(!hidden.text().contains("76.256") && !hidden.text().contains("76.26"));
    let (first_readings, next_page) = measurement_page(&hidden.text(), &timeline)?;
    let next = viewer.get(&next_page.ok_or("missing next page")?).await;
    assert_eq!(next.status_code(), 200);
    assert_eq!(next.text().matches(">Show weights</button>").count(), 1);
    assert!(!next.text().contains("76.26"));
    let (last_readings, last_link) = measurement_page(&next.text(), &timeline)?;
    assert!(last_link.is_none());
    assert!(first_readings.is_disjoint(&last_readings));
    assert_eq!(
        first_readings
            .union(&last_readings)
            .copied()
            .collect::<BTreeSet<_>>(),
        readings.into_iter().collect()
    );
    let update = |browser: &TestServer, html: &str, show: &str| {
        let mut fields = ["authenticity_token", "viewer", "subject", "revision"]
            .map(|name| {
                (
                    name,
                    html.split(&format!("name=\"{name}\" value=\""))
                        .nth(1)
                        .and_then(|rest| rest.split('"').next())
                        .expect("visibility form field"),
                )
            })
            .to_vec();
        fields.push(("visible", show));
        browser
            .post(&format!("{timeline}/weights{query}"))
            .add_header("sec-fetch-site", "same-origin")
            .form(&fields)
    };
    let hidden_source = viewer.get(&source).await;
    assert_eq!(hidden_source.status_code(), 200);
    assert!(!hidden_source.text().contains("76.26"));
    assert_eq!(
        update(&viewer, &hidden.text(), "true").await.status_code(),
        303
    );
    let mut second_session = server(&boot);
    second_session.save_cookies();
    install_browser_session(&mut second_session, &boot, fixture.account.id).await;
    let shown = get_page(&second_session).await;
    assert!(shown.text().contains("76.26 kg"));
    let shown_html = shown.text();
    let shown_stamp = shown_html
        .split("data-timeline-state=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .ok_or("missing authority stamp")?;
    let authority = format!("{timeline}/authority");
    let check = |browser: &TestServer| {
        browser
            .get(&authority)
            .add_header("x-medtracker-timeline-state", shown_stamp)
    };
    let current = check(&second_session).await;
    assert_eq!(current.status_code(), 204);
    assert_eq!(current.header("cache-control"), "no-store");
    assert_eq!(check(&viewer).await.status_code(), 409);
    assert!(
        second_session
            .get(&source)
            .await
            .text()
            .contains("76.26 kg")
    );
    let clinical = format!("{measurements}/{reading}");
    let original = viewer
        .get(&clinical)
        .add_header("authorization", format!("Bearer {token}"))
        .await;
    let original: Value = original.json();
    let mut correction = attributes(reading, "83.14");
    let fields = correction["measurement"]
        .as_object_mut()
        .ok_or("invalid fixture reading")?;
    fields.remove("person_id");
    fields.remove("portable_id");
    let corrected = viewer
        .patch(&clinical)
        .add_header("authorization", format!("Bearer {token}"))
        .add_header(
            "if-match",
            original["data"]["etag"].as_str().ok_or("missing ETag")?,
        )
        .json(&correction)
        .await;
    assert_eq!(corrected.status_code(), 200, "{}", corrected.text());
    assert!(viewer.get(&source).await.text().contains("83.14 kg"));
    assert_eq!(
        update(&second_session, &shown.text(), "false")
            .await
            .status_code(),
        303
    );
    assert_eq!(check(&second_session).await.status_code(), 409);
    for html in [
        viewer.get(&source).await.text(),
        get_page(&viewer).await.text(),
    ] {
        assert!(!html.contains("76.26") && !html.contains("83.14") && !html.contains(" kg"));
    }
    assert_eq!(
        update(&viewer, &hidden.text(), "true").await.status_code(),
        409
    );
    let body: Value = corrected.json();
    let deleted = viewer
        .delete(&clinical)
        .add_header("authorization", format!("Bearer {token}"))
        .add_header(
            "if-match",
            body["data"]["etag"]
                .as_str()
                .ok_or("missing updated ETag")?,
        )
        .await;
    assert_eq!(deleted.status_code(), 204);
    assert_eq!(viewer.get(&source).await.status_code(), 404);
    drop(second_session);
    drop(viewer);
    close_request(fixture, boot).await;
    Ok(())
}

fn measurement_page(
    html: &str,
    timeline: &str,
) -> Result<(BTreeSet<uuid::Uuid>, Option<String>), Box<dyn std::error::Error>> {
    let content = html
        .split_once("<template data-private-care-template>")
        .and_then(|(_, rest)| rest.split_once("</template>"))
        .ok_or("missing timeline template")?
        .0;
    let document = scraper::Html::parse_fragment(content);
    let links = scraper::Selector::parse("a[href]").map_err(|_| "invalid link selector")?;
    let reading_prefix = format!("{timeline}/source/weight/");
    let page_prefix = format!("{timeline}?");
    let mut weights = BTreeSet::new();
    let mut next = None;
    for link in document
        .select(&links)
        .filter_map(|link| link.value().attr("href"))
    {
        if let Some(reading_id) = link
            .strip_prefix(&reading_prefix)
            .and_then(|path| path.split('?').next())
        {
            assert!(weights.insert(reading_id.parse()?));
        }
        if link.starts_with(&page_prefix) && link.contains("after=") {
            next = Some(link.to_owned());
        }
    }
    Ok((weights, next))
}
