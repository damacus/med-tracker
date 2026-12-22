use super::*;
use scraper::{Html, Selector};

async fn dose(app: &Application, timestamp: &str) -> i64 {
    let now = chrono::Utc::now().naive_utc();
    medication_takes::ActiveModel {
        household_id: Set(app.fixture.household.id),
        person_medication_id: Set(Some(app.fixture.assignment.id)),
        taken_from_medication_id: Set(Some(app.fixture.medication.id)),
        dose_amount: Set(app.fixture.assignment.dose_amount),
        dose_unit: Set(app.fixture.assignment.dose_unit.clone()),
        taken_at: Set(Some(timestamp.parse().unwrap())),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap()
    .id
}

fn assert_revision(document: &Html, action: &str, expected: &str) {
    let selector = Selector::parse(&format!("form[action='{action}'] input[name=etag]")).unwrap();
    let values: Vec<_> = document
        .select(&selector)
        .map(|node| node.value().attr("value"))
        .collect();
    assert_eq!(values, [Some(expected)], "revision for {action}");
}

fn assert_only_option(document: &Html, field: &str, id: i64) {
    let selector = Selector::parse(&format!("select[name={field}] option")).unwrap();
    let values: Vec<_> = document
        .select(&selector)
        .map(|node| node.value().attr("value").unwrap())
        .collect();
    assert_eq!(values, [id.to_string()], "eligible options for {field}");
}

#[tokio::test]
async fn episode_get_preserves_mixed_links_inverse_relation_and_api_revisions() {
    let app = Application::new().await;
    let person = app.fixture.adult.id;
    let token = app.token().await;
    let base = format!(
        "{}/api/v1/households/{}",
        app.origin, app.fixture.household.id
    );
    let path = journal_episode(&app, person, &token).await;
    let id = path.rsplit('/').next().unwrap();
    let resource = format!("health_events/{id}");
    let create = async |route: &str, body: Value| {
        let reply = app
            .client
            .post(format!("{base}/{route}"))
            .bearer_auth(&token)
            .json(&body)
            .send()
            .await
            .unwrap();
        Application::assert_status(reply, 201).await["data"]["id"]
            .as_i64()
            .unwrap()
    };
    let read = async || {
        let result = app
            .client
            .get(format!(
                "{base}/{resource}?include_entries=true&include_details=true"
            ))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(result.status().as_u16(), 200);
        let etag = result.headers()["etag"].to_str().unwrap().to_owned();
        (result.json::<Value>().await.unwrap()["data"].take(), etag)
    };
    let episode = async |title: &str| {
        create(
            "health_events",
            json!({"health_event": {
                "person_id": person.to_string(), "event_kind": "illness",
                "title": title, "started_on": "2026-06-20"
            }}),
        )
        .await
    };
    let later = episode("Synthetic later episode").await;
    let alternative = episode("Synthetic unlinked episode").await;
    create(
        &format!("health_events/{later}/relations"),
        json!({"health_event_relation":{
            "related_health_event_id": id, "relation_kind":"previous_episode"
        }}),
    )
    .await;
    let (inverse, first_etag) = read().await;
    assert_eq!(inverse["related_episodes"][0]["relation_kind"], "follow_up");
    assert_eq!(
        inverse["related_episodes"][0]["related_health_event_id"],
        later
    );
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (cookie, html) = platform::form_page(&app, &cookie, &path).await;
    let document = Html::parse_document(&html);
    let relation = Selector::parse("section[aria-labelledby=related-episodes-heading] li").unwrap();
    let item = document.select(&relation).next().expect("inverse relation");
    assert!(item.text().any(|text| text.contains("Follow-up")));
    let prefix = format!("/households/{}/people/{person}", app.fixture.household.slug);
    let link = Selector::parse(&format!(
        "a[href='{prefix}/health_events/{later}?locale=en']"
    ))
    .unwrap();
    assert_eq!(
        item.select(&link).next().unwrap().inner_html(),
        "Synthetic later episode"
    );
    assert_revision(&document, &format!("{path}/delete"), &first_etag);

    let condition = async |title: &str| {
        create(
            "conditions",
            json!({"condition":{
                "person_id":person.to_string(), "title":title, "activity_status":"active",
                "certainty":"confirmed", "provenance":"clinician_documented"
            }}),
        )
        .await
    };
    let linked = condition("Synthetic linked condition").await;
    let unlinked = condition("Synthetic unlinked condition").await;
    create(
        &format!("{resource}/conditions"),
        json!({"health_event_condition":{
            "condition_id": linked.to_string()
        }}),
    )
    .await;
    let taken = dose(&app, "2026-06-19T10:00:00").await;
    let available = dose(&app, "2026-06-18T10:00:00").await;
    let dose_link = create(
        &format!("{resource}/dose_links"),
        json!({"health_event_dose_link":{
            "medication_take_id":taken.to_string()
        }}),
    )
    .await;
    let entry = app
        .client
        .post(format!("{base}/{resource}/entries"))
        .bearer_auth(&token)
        .json(&json!({"health_event_entry": {
            "entry_kind": "note", "occurred_on": "2026-06-18", "body": "Synthetic update"
        }}))
        .send()
        .await
        .unwrap();
    assert_eq!(entry.status().as_u16(), 201);
    let entry_etag = entry.headers()["etag"].to_str().unwrap().to_owned();
    let entry_id = entry.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();
    let (event, event_etag) = read().await;
    assert_ne!(event_etag, first_etag);
    assert_ne!(event_etag, entry_etag);
    assert_eq!(event["conditions"][0]["condition_id"], linked);
    assert_eq!(event["dose_links"][0]["medication_take_id"], taken);
    let portable = format!(
        "/households/{}/people/{}/health_events/{}?locale=en",
        app.fixture.household.slug,
        app.fixture.adult.portable_id,
        event["portable_id"].as_str().unwrap()
    );
    let (_, html) = platform::form_page(&app, &cookie, &portable).await;
    let document = Html::parse_document(&html);
    let link =
        Selector::parse(&format!("a[href='{prefix}/conditions/{linked}?locale=en']")).unwrap();
    assert_eq!(
        document.select(&link).next().unwrap().inner_html(),
        "Synthetic linked condition"
    );
    let timeline = Selector::parse("#episode-timeline [data-health-update]").unwrap();
    let order: Vec<_> = document
        .select(&timeline)
        .map(|item| item.value().attr("id").unwrap())
        .collect();
    assert_eq!(
        order,
        [
            format!("dose-link-{dose_link}"),
            format!("entry-{entry_id}"),
            "episode-onset".to_owned()
        ]
    );
    assert_only_option(&document, "condition_id", unlinked);
    assert_only_option(&document, "medication_take_id", available);
    assert_only_option(&document, "related_health_event_id", alternative);
    for action in ["entries", "close", "relations", "conditions", "dose_links"] {
        assert_revision(&document, &format!("{path}/{action}"), &event_etag);
    }
    for (kind, target) in [
        ("conditions", linked),
        ("relations", later),
        ("dose_links", dose_link),
    ] {
        assert_revision(
            &document,
            &format!("{path}/{kind}/{target}/delete"),
            &event_etag,
        );
    }
    assert_revision(
        &document,
        &format!("{path}/entries/{entry_id}/delete"),
        &entry_etag,
    );
    app.close().await;
}
