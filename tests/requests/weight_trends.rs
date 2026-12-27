use super::*;
use med_tracker::models::_entities::{
    household_memberships, people, security_audit_events, versions,
};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn field<'a>(html: &'a str, name: &str) -> &'a str {
    html.split(&format!("name=\"{name}\" value=\""))
        .nth(1)
        .and_then(|suffix| suffix.split('"').next())
        .unwrap_or_else(|| panic!("missing field {name}"))
}

#[tokio::test]
async fn standalone_measurement_rejects_draft_from_another_viewer() -> TestResult {
    let (fixture, boot) = boot_request_fixture().await;
    let now = chrono::Utc::now();
    household_memberships::ActiveModel {
        household_id: Set(fixture.household.id),
        person_id: Set(fixture.foreign.account.person_id),
        role: Set("member".into()),
        status: Set("active".into()),
        joined_at: Set(now.naive_utc()),
        created_at: Set(now.naive_utc()),
        updated_at: Set(now.naive_utc()),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await?;
    let measurements = format!(
        "/households/{}/people/{}/measurements",
        fixture.household.slug, fixture.minor.id
    );
    let entry = format!("{measurements}?record=true&kind=temperature&locale=en");
    let mut first = server(&boot);
    first.save_cookies();
    select_request_household(&mut first, &fixture, &boot).await?;
    let first_opening = first.get(&entry).await;
    assert_eq!(first_opening.status_code(), 200, "{}", first_opening.text());
    let first_draft = first_opening.text();

    let mut second = server(&boot);
    second.save_cookies();
    install_browser_session(&mut second, &boot, fixture.foreign.account.id).await;
    let second_opening = second.get(&entry).await;
    assert_eq!(
        second_opening.status_code(),
        200,
        "{}",
        second_opening.text()
    );
    let second_draft = second_opening.text();

    let first_viewer_id = fixture.account.id.to_string();
    let observed_at = format!("{}T09:00", now.date_naive() - chrono::Days::new(1));
    let private_note = "Synthetic private temperature draft";
    let crossed = second
        .post(&measurements)
        .add_header("sec-fetch-site", "same-origin")
        .form(&[
            (
                "authenticity_token",
                field(&second_draft, "authenticity_token"),
            ),
            ("viewer_id", first_viewer_id.as_str()),
            ("person_id", field(&first_draft, "person_id")),
            ("action", "create"),
            ("standalone", "true"),
            ("kind", "temperature"),
            ("id", field(&first_draft, "id")),
            ("zone", "Etc/UTC"),
            ("local", observed_at.as_str()),
            ("temperature_unit", "Cel"),
            ("temperature", "37.19"),
            ("note", private_note),
        ])
        .await;
    assert_eq!(crossed.status_code(), 403, "{}", crossed.text());
    assert!(!crossed.text().contains(private_note));
    assert_eq!(field(&first_draft, "viewer_id"), first_viewer_id);
    assert_eq!(
        field(&second_draft, "viewer_id"),
        fixture.foreign.account.id.to_string()
    );
    let history = first
        .get(&format!("{measurements}?kind=temperature&locale=en"))
        .await;
    assert_eq!(history.status_code(), 200, "{}", history.text());
    assert!(!history.text().contains(private_note));
    assert!(!history.text().contains(field(&first_draft, "id")));
    Ok(())
}

#[tokio::test]
async fn standalone_measurement_weight_returns_to_trends() -> TestResult {
    let (fixture, boot) = boot_request_fixture().await;
    let measurements = format!(
        "/households/{}/people/{}/measurements",
        fixture.household.slug, fixture.minor.id
    );
    let mut viewer = server(&boot);
    viewer.save_cookies();
    select_request_household(&mut viewer, &fixture, &boot).await?;
    let opening = viewer
        .get(&format!("{measurements}?record=true&locale=en"))
        .await;
    assert_eq!(opening.status_code(), 200, "{}", opening.text());
    let draft = opening.text();
    let viewer_id = fixture.account.id.to_string();
    let date = chrono::Utc::now().date_naive() - chrono::Days::new(1);
    let observed_at = format!("{date}T09:00");
    let saved = viewer
        .post(&measurements)
        .add_header("sec-fetch-site", "same-origin")
        .form(&[
            ("authenticity_token", field(&draft, "authenticity_token")),
            ("viewer_id", viewer_id.as_str()),
            ("person_id", field(&draft, "person_id")),
            ("action", "create"),
            ("standalone", "true"),
            ("kind", "body_weight"),
            ("id", field(&draft, "id")),
            ("zone", "Etc/UTC"),
            ("local", observed_at.as_str()),
            ("unit", "kg"),
            ("value", "32.15"),
            ("note", "Synthetic private weight note"),
            ("locale", "en"),
        ])
        .await;
    assert_eq!(saved.status_code(), 303, "{}", saved.text());
    assert_eq!(
        saved.header("location").to_str()?,
        format!("{measurements}/trend?locale=en")
    );
    let trend = format!("{measurements}/trend");
    let health = format!("{}/health", measurements.trim_end_matches("/measurements"));
    for (key, choice, visible) in [
        ("period", "calendar_week", true),
        ("display", "direction_only", false),
        ("period", "rolling_7d", false),
        ("display", "readings_and_average", true),
        ("period", "calendar_week", true),
    ] {
        let shell = viewer.get(&trend).await.text();
        let response = viewer
            .post(&trend)
            .add_header("sec-fetch-site", "same-origin")
            .form(&[
                ("authenticity_token", field(&shell, "authenticity_token")),
                ("viewer_id", field(&shell, "viewer_id")),
                ("person_id", field(&shell, "person_id")),
                ("saved_display", field(&shell, "saved_display")),
                ("saved_period", field(&shell, "saved_period")),
                (key, choice),
            ])
            .await;
        assert_eq!(response.status_code(), 303, "{}", response.text());
        let overview = viewer.get(&health).await;
        assert_eq!(overview.status_code(), 200);
        assert_eq!(overview.text().contains("32.15 kg"), visible, "{choice}");
        assert!(!overview.text().contains("Synthetic private weight note"));
    }
    Ok(())
}

#[tokio::test]
async fn weight_trend_preferences_bind_viewer_person_and_current_choices() -> TestResult {
    let (fixture, boot) = boot_request_fixture().await;
    let person = people::Entity::find_by_id(fixture.account.person_id)
        .one(&fixture.admin)
        .await?
        .ok_or("missing subject")?;
    let trend = |person_id| {
        format!(
            "/households/{}/people/{person_id}/measurements/trend",
            fixture.household.slug
        )
    };
    let own = trend(person.id);
    let other_person = trend(fixture.minor.id);
    let mut viewer = server(&boot);
    viewer.save_cookies();
    select_request_household(&mut viewer, &fixture, &boot).await?;
    let opening = viewer.get(&own).await;
    assert_eq!(opening.status_code(), 200, "{}", opening.text());
    let direction_request_id = opening.header("x-request-id").to_str()?.to_owned();
    assert_eq!(opening.header("cache-control"), "no-store");
    let original = opening.text();
    assert_eq!(field(&original, "saved_display"), "direction_only");
    assert_eq!(field(&original, "saved_period"), "rolling_7d");
    let post = |request: &TestServer| {
        request
            .post(&own)
            .add_header("sec-fetch-site", "same-origin")
    };
    let form = [
        ("authenticity_token", field(&original, "authenticity_token")),
        ("viewer_id", field(&original, "viewer_id")),
        ("person_id", person.portable_id.as_str()),
        ("saved_display", "direction_only"),
        ("saved_period", "rolling_7d"),
        ("display", "average_only"),
    ];
    let saved = post(&viewer).form(&form).await;
    assert_eq!(saved.status_code(), 303, "{}", saved.text());
    let replay = post(&viewer).form(&form).await;
    assert_eq!(replay.status_code(), 409, "{}", replay.text());
    let substituted = viewer
        .post(&other_person)
        .add_header("sec-fetch-site", "same-origin")
        .form(&form)
        .await;
    assert_eq!(substituted.status_code(), 403, "{}", substituted.text());

    let owner_choice = viewer.get(&own).await.text();
    assert_eq!(field(&owner_choice, "saved_display"), "average_only");
    let other_choice = viewer.get(&other_person).await.text();
    assert_eq!(field(&other_choice, "saved_display"), "direction_only");
    let period = post(&viewer)
        .form(&[
            (
                "authenticity_token",
                field(&owner_choice, "authenticity_token"),
            ),
            ("viewer_id", field(&owner_choice, "viewer_id")),
            ("person_id", person.portable_id.as_str()),
            ("saved_display", "average_only"),
            ("saved_period", "rolling_7d"),
            ("period", "calendar_week"),
        ])
        .await;
    assert_eq!(period.status_code(), 303, "{}", period.text());
    let both = viewer.get(&own).await.text();
    assert_eq!(field(&both, "saved_display"), "average_only");
    assert_eq!(field(&both, "saved_period"), "calendar_week");

    let token = fixture.token().await;
    let household_profile = format!("/api/v1/households/{}/profile", fixture.household.id);
    for (endpoint, zone) in [
        (household_profile.as_str(), "Europe/Paris"),
        ("/api/v1/auth/profile", "Europe/London"),
    ] {
        let updated = viewer
            .patch(endpoint)
            .add_header("authorization", format!("Bearer {token}"))
            .json(&json!({"profile": {"time_zone": zone}}))
            .await;
        assert_eq!(updated.status_code(), 200, "{}", updated.text());
        assert!(!updated.text().contains("weight_trends"));
        let request_id = updated.header("x-request-id");
        let audit = versions::Entity::find()
            .filter(versions::Column::RequestId.eq(request_id.to_str()?))
            .filter(versions::Column::ItemType.eq("Account"))
            .one(&fixture.admin)
            .await?
            .ok_or("missing account preferences audit")?;
        for value in [audit.object, audit.object_changes].into_iter().flatten() {
            assert!(
                !value.contains("weight_trends"),
                "private preference in account audit"
            );
        }
    }
    let retained = viewer.get(&own).await.text();
    assert_eq!(field(&retained, "saved_display"), "average_only");
    assert_eq!(field(&retained, "saved_period"), "calendar_week");

    let now = chrono::Utc::now().naive_utc();
    household_memberships::ActiveModel {
        household_id: Set(fixture.household.id),
        person_id: Set(fixture.foreign.account.person_id),
        role: Set("member".into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await?;
    let mut second = server(&boot);
    second.save_cookies();
    install_browser_session(&mut second, &boot, fixture.foreign.account.id).await;
    let second_opening = second.get(&own).await;
    assert_eq!(
        second_opening.status_code(),
        200,
        "{}",
        second_opening.text()
    );
    let second_html = second_opening.text();
    assert_eq!(field(&second_html, "saved_display"), "direction_only");
    assert_eq!(field(&second_html, "saved_period"), "rolling_7d");
    let mut switched = form;
    switched[0].1 = field(&second_html, "authenticity_token");
    let wrong_viewer = post(&second).form(&switched).await;
    assert_eq!(wrong_viewer.status_code(), 403, "{}", wrong_viewer.text());

    let entry = own.replace("/trend", "/new");
    let first_draft = viewer.get(&entry).await;
    assert_eq!(first_draft.status_code(), 200, "{}", first_draft.text());
    let first_draft = first_draft.text();
    let second_draft = second.get(&entry).await;
    assert_eq!(second_draft.status_code(), 200, "{}", second_draft.text());
    let second_draft = second_draft.text();
    let write = |request: &TestServer| {
        request
            .post(&entry)
            .add_header("sec-fetch-site", "same-origin")
    };
    let mut draft = [
        (
            "authenticity_token",
            field(&second_draft, "authenticity_token"),
        ),
        ("viewer_id", field(&first_draft, "viewer_id")),
        ("person_id", person.portable_id.as_str()),
        ("action", "create"),
        ("id", field(&first_draft, "id")),
        ("zone", "Etc/UTC"),
        ("local", ""),
        ("unit", "kg"),
        ("value", "76.312"),
        ("note", "Synthetic unauthorized draft"),
    ];
    let date = chrono::Utc::now().date_naive() - chrono::Days::new(1);
    let observed_at = format!("{date}T09:00");
    draft[6].1 = &observed_at;
    let crossed = write(&second).form(&draft).await;
    assert_eq!(crossed.status_code(), 403, "{}", crossed.text());
    assert!(!crossed.text().contains("Synthetic unauthorized draft"));

    draft[0].1 = field(&first_draft, "authenticity_token");
    draft[3].1 = "edit";
    let wrong_action = write(&viewer).form(&draft).await;
    assert_eq!(wrong_action.status_code(), 422, "{}", wrong_action.text());
    assert!(!wrong_action.text().contains("Synthetic unauthorized draft"));

    draft[3].1 = "create";
    draft[9].1 = "Synthetic authorized draft";
    let invalid = write(&viewer).form(&draft).await;
    assert_eq!(invalid.status_code(), 422, "{}", invalid.text());
    let invalid_html = invalid.text();
    assert_eq!(field(&invalid_html, "id"), field(&first_draft, "id"));
    draft[0].1 = field(&invalid_html, "authenticity_token");
    draft[8].1 = "76.31";
    let entered = write(&viewer).form(&draft).await;
    assert_eq!(entered.status_code(), 303, "{}", entered.text());
    assert!(
        entered
            .header("location")
            .to_str()?
            .contains("/measurements/trend")
    );
    let retried = write(&viewer).form(&draft).await;
    assert_eq!(retried.status_code(), 303, "{}", retried.text());
    let history_url = own.replace("/trend", "");
    let history = viewer.get(&history_url).await.text();
    assert_eq!(history.matches("Synthetic authorized draft").count(), 1);

    let stale_version = format!("\"{}:2\"", draft[4].1);
    let stale = viewer
        .post(&history_url)
        .add_header("sec-fetch-site", "same-origin")
        .form(&[
            ("authenticity_token", field(&history, "authenticity_token")),
            ("person_id", person.portable_id.as_str()),
            ("action", "delete"),
            ("id", draft[4].1),
            ("etag", stale_version.as_str()),
        ])
        .await;
    assert_eq!(stale.status_code(), 409, "{}", stale.text());
    let stale_html = stale.text();
    assert!(stale_html.contains("76.31 kg"));
    assert!(!stale_html.contains("name=\"action\" value=\"create\""));

    let live = viewer.get(&own).await.text();
    let stamp = live
        .split("data-stamp=\"")
        .nth(1)
        .and_then(|suffix| suffix.split('"').next())
        .ok_or("missing chart stamp")?;
    let chart_url = format!("{own}?part=chart&stamp={stamp}");
    let state_url = format!("{own}?part=state&stamp={stamp}");
    let chart = viewer.get(&chart_url).await;
    assert_eq!(chart.status_code(), 200, "{}", chart.text());
    assert!(chart.text().contains("76.31"));
    let state = viewer.get(&state_url).await;
    assert_eq!(state.status_code(), 200, "{}", state.text());
    assert_eq!(state.json::<Value>(), json!({"stamp": stamp}));
    let audits = security_audit_events::Entity::find()
        .filter(security_audit_events::Column::HouseholdId.eq(fixture.household.id))
        .filter(security_audit_events::Column::RequestId.is_in([
            direction_request_id.as_str(),
            chart.header("x-request-id").to_str()?,
            state.header("x-request-id").to_str()?,
        ]))
        .all(&fixture.admin)
        .await?;
    assert_eq!(audits.len(), 2, "SSR and fragment reads, but no state poll");
    for audit in audits {
        assert_eq!(audit.actor_account_id, Some(fixture.account.id));
        assert_ne!(
            audit.request_id.as_deref(),
            Some(state.header("x-request-id").to_str()?)
        );
        assert_eq!(audit.metadata["outcome"], "success");
        assert_eq!(
            audit.audit_context["authentication_method"],
            "browser_session"
        );
        for private in [
            "76.31",
            stamp,
            "average_only",
            "calendar_week",
            "Synthetic authorized draft",
        ] {
            assert!(!audit.metadata.to_string().contains(private));
            assert!(!audit.audit_context.to_string().contains(private));
        }
    }
    let pending_entry = viewer.get(&entry).await.text();
    draft[0].1 = field(&pending_entry, "authenticity_token");
    draft[4].1 = field(&pending_entry, "id");
    draft[9].1 = "Draft held through membership withdrawal";

    fixture
        .membership_state(fixture.membership.permissions_version + 1, true)
        .await;
    let after_withdrawal = post(&viewer).form(&form).await;
    assert!(
        matches!(after_withdrawal.status_code().as_u16(), 401 | 403 | 404),
        "{}",
        after_withdrawal.text()
    );
    for url in [&chart_url, &state_url] {
        let denied = viewer.get(url).await;
        assert!(
            matches!(denied.status_code().as_u16(), 401 | 403 | 404),
            "{}",
            denied.text()
        );
        assert_eq!(denied.header("cache-control"), "no-store");
        assert!(!denied.text().contains("76.31") && !denied.text().contains(stamp));
    }
    let denied_draft = write(&viewer).form(&draft).await;
    assert!(
        matches!(denied_draft.status_code().as_u16(), 401 | 403 | 404),
        "{}",
        denied_draft.text()
    );
    assert!(
        !denied_draft
            .text()
            .contains("Draft held through membership withdrawal")
    );
    drop(second);
    drop(viewer);
    close_request(fixture, boot).await;
    Ok(())
}

#[tokio::test]
async fn weight_trend_chart_preserves_scale_privacy_and_breaks_uncomparable_windows() -> TestResult
{
    use scraper::{Html, Selector};

    let (fixture, boot) = boot_request_fixture().await;
    let person = people::Entity::find_by_id(fixture.account.person_id)
        .one(&fixture.admin)
        .await?
        .ok_or("missing subject")?;
    let url = format!(
        "/households/{}/people/{}/measurements/trend",
        fixture.household.slug, person.id
    );
    let collection = format!("/api/v1/households/{}/measurements", fixture.household.id);
    let mut viewer = server(&boot);
    viewer.save_cookies();
    select_request_household(&mut viewer, &fixture, &boot).await?;
    let token = fixture.token().await;
    let selected = chrono::Utc::now().date_naive() - chrono::Days::new(1);
    for (days, hour, mass) in [
        (800, "09", "82.2"),
        (9, "09", "89.5"),
        (7, "09", "74.5"),
        (7, "10", "75.3"),
        (0, "09", "80.5"),
    ] {
        let date = selected - chrono::Days::new(days);
        let response = viewer
            .post(&collection)
            .add_header("authorization", format!("Bearer {token}"))
            .json(&json!({"measurement": {
                "portable_id": uuid::Uuid::new_v4(),
                "person_id": person.portable_id,
                "kind": "body_weight",
                "observed_at": format!("{date}T{hour}:00:00Z"),
                "time_zone": "Etc/UTC",
                "components": [{"code": "mass", "unit": "kg", "value": mass}]
            }}))
            .await;
        assert_eq!(response.status_code(), 201, "{}", response.text());
    }

    let selection = format!("{url}?point={selected}");
    let original = viewer.get(&selection).await.text();
    let svg = Selector::parse("svg path[stroke-width='3']").unwrap();
    let ticks = Selector::parse("svg text[text-anchor='end'][dy]").unwrap();
    let parse = |markup: &str| {
        let doc = Html::parse_document(markup);
        let line = doc
            .select(&svg)
            .next()
            .unwrap()
            .attr("d")
            .unwrap()
            .to_owned();
        let labels = doc
            .select(&ticks)
            .map(|tick| tick.text().collect::<String>())
            .collect::<Vec<_>>();
        (line, labels)
    };
    let mut problems = Vec::new();
    if !original.contains("Up overall") || parse(&original).0.matches('M').count() != 2 {
        problems.push("direction connected across two windows supported by the same day");
    }

    let mut shell = original;
    let mut scales = Vec::new();
    for display in ["readings_and_average", "average_only"] {
        let saved = viewer
            .post(&url)
            .add_header("sec-fetch-site", "same-origin")
            .form(&[
                ("authenticity_token", field(&shell, "authenticity_token")),
                ("viewer_id", field(&shell, "viewer_id")),
                ("person_id", person.portable_id.as_str()),
                ("saved_display", field(&shell, "saved_display")),
                ("saved_period", field(&shell, "saved_period")),
                ("display", display),
            ])
            .await;
        assert_eq!(saved.status_code(), 303, "{}", saved.text());
        shell = viewer.get(&selection).await.text();
        let stamp = shell
            .split("data-stamp=\"")
            .nth(1)
            .and_then(|suffix| suffix.split('"').next())
            .unwrap();
        let fragment = viewer
            .get(&format!("{selection}&part=chart&stamp={stamp}"))
            .await;
        assert_eq!(fragment.status_code(), 200, "{}", fragment.text());
        scales.push(parse(&fragment.text()));
        let history = viewer
            .get(&format!("{url}?part=chart&personal=1&stamp={stamp}"))
            .await;
        assert_eq!(history.status_code(), 200);
        let body = history.text();
        assert!(body.contains("3-reading average"));
        assert!(body.contains("76.77 kg"));
        assert_eq!(body.contains("82.20 kg"), display == "readings_and_average");
        assert_eq!(body.contains("89.50 kg"), display == "readings_and_average");
        assert_eq!(body.contains("80.50 kg"), display == "readings_and_average");
    }
    assert_eq!(
        scales[0], scales[1],
        "numeric overlays changed plot geometry"
    );
    assert!(!scales[1].1.is_empty(), "missing numeric axis labels");
    if scales[1]
        .1
        .iter()
        .any(|tick| tick == "74.5" || tick == "89.5")
    {
        problems.push("average-only axis exposed an individual extreme");
    }
    assert!(problems.is_empty(), "{problems:?}");
    drop(viewer);
    close_request(fixture, boot).await;
    Ok(())
}
