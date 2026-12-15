use super::*;
use med_tracker::models::_entities::{household_memberships, people, versions};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn field<'a>(html: &'a str, name: &str) -> &'a str {
    html.split(&format!("name=\"{name}\" value=\""))
        .nth(1)
        .and_then(|suffix| suffix.split('"').next())
        .unwrap_or_else(|| panic!("missing field {name}"))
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
