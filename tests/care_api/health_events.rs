#[path = "health_events/care_actions.rs"]
mod care_actions;
#[path = "health_events/dose_link_audit.rs"]
mod dose_link_audit;
#[path = "health_events/episode_link_parity.rs"]
mod episode_link_parity;
#[path = "health_events/episode_read_authority.rs"]
mod episode_read_authority;
#[path = "health_events/validation.rs"]
mod validation;

use super::*;
use med_tracker::models::_entities::medications;
use sea_orm::sea_query::{Expr as QueryExpr, ExprTrait as _, Func as QueryFunc, Query};

#[tokio::test]
async fn episode_detail_batches_entry_reads() {
    use med_tracker::models::{access, care::health_events::browser};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let mut app = Application::new().await;
    let token = app.token().await;
    let person = app.fixture.adult.id;
    let path = journal_episode(&app, person, &token).await;
    let id = path.rsplit('/').next().unwrap();
    let url = format!(
        "{}/api/v1/households/{}/health_events/{id}/entries",
        app.origin, app.fixture.household.id
    );
    let reads = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&reads);
    app.context.db.set_metric_callback(move |info| {
        if info.statement.sql.starts_with("SELECT ") {
            observed.fetch_add(1, Ordering::Relaxed);
        }
    });
    let mut expected = Vec::new();
    let mut counts = Vec::new();
    for day in 17..=19 {
        let response = app
            .client
            .post(&url)
            .bearer_auth(&token)
            .json(&json!({"health_event_entry": {
                "entry_kind": "note",
                "occurred_on": format!("2026-06-{day}"),
                "body": format!("Update {day}")
            }}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 201);
        let etag = response.headers()["etag"].to_str().unwrap().to_owned();
        let entry_id = response.json::<Value>().await.unwrap()["data"]["id"]
            .as_i64()
            .unwrap();
        expected.insert(0, (entry_id, etag));
        let tenant = access::begin(
            &app.context.db,
            &app.fixture.scope(),
            app.context.config.settings.as_ref(),
        )
        .await
        .unwrap();
        reads.store(0, Ordering::Relaxed);
        let detail = browser::show(
            &app.context,
            &tenant,
            person,
            id,
            browser::DosePage::default(),
        )
        .await
        .unwrap();
        counts.push(reads.load(Ordering::Relaxed));
        tenant.commit().await.unwrap();
        let actual = detail
            .entries
            .into_iter()
            .map(|entry| (entry.id, entry.etag))
            .collect::<Vec<_>>();
        assert_eq!(actual, expected);
    }
    assert_eq!(counts, vec![counts[0]; 3]);
    app.close().await;
}

#[tokio::test]
async fn health_episode_journal_record_authority_can_append_but_other_tenant_cannot() {
    let app = Application::new().await;
    let token = app.token().await;
    let path = journal_episode(&app, app.fixture.minor.id, &token).await;
    let cookie = platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email).await;
    let (cookie, html) = platform::form_page(&app, &cookie, &path).await;
    assert!(html.contains("Add update"));
    assert!(!html.contains("End episode"));
    let mut form = JournalForm::from_html(&html);
    let foreign = path.replace(&app.fixture.household.slug, "unrelated-household");
    form.body = "Rejected household update";
    let response = form.post(&app, &cookie, &foreign).await;
    assert!([403, 404].contains(&response.status().as_u16()));
    assert!(
        !response
            .text()
            .await
            .unwrap()
            .contains("Original [episode] note")
    );
    let wrong_person = path.replace(
        &format!("/people/{}/", app.fixture.minor.id),
        &format!("/people/{}/", app.fixture.adult.id),
    );
    assert_eq!(
        form.post(&app, &cookie, &wrong_person)
            .await
            .status()
            .as_u16(),
        404
    );
    form.body = "Record-only journal update";
    let response = form.post(&app, &cookie, &path).await;
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(response.url().path(), path);
    let html = response.text().await.unwrap();
    assert!(html.contains("Record-only journal update"));
    assert!(html.contains("Original [episode] note\nSecond line"));
    assert!(!html.contains("Rejected household update"));
    app.close().await;
}

#[tokio::test]
async fn health_episode_journal_rejects_invalid_stale_and_closed_updates() {
    let app = Application::new().await;
    let token = app.token().await;
    let path = journal_episode(&app, app.fixture.adult.id, &token).await;
    let id = path.rsplit('/').next().unwrap();
    let endpoint = format!(
        "{}/api/v1/households/{}/health_events/{id}",
        app.origin, app.fixture.household.id
    );
    let before = app
        .client
        .get(&endpoint)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(before.status().as_u16(), 200);
    let previous = before.headers()["etag"].clone();
    assert!(
        before.json::<Value>().await.unwrap()["data"]
            .get("entries")
            .is_none()
    );
    let cookie = platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email).await;
    let (cookie, html) = platform::form_page(&app, &cookie, &path).await;
    assert!(html.contains("Add update"));
    let mut form = JournalForm::from_html(&html);
    let open = form.clone();
    for (date, time, body) in [
        ("2026-06-16", "", "Before episode start"),
        ("2099-12-31", "", "After today"),
        ("2026-06-19", "24:00", "Invalid time"),
        ("2026-06-19", "", "Invalid\0body"),
        ("2026-06-19", "", "   "),
    ] {
        form.date = date;
        form.time = time;
        form.body = body;
        assert_eq!(form.post(&app, &cookie, &path).await.status().as_u16(), 422);
    }
    let updated_since = chrono::Utc::now().to_rfc3339();
    let response = open.post(&app, &cookie, &path).await;
    assert_eq!(response.status().as_u16(), 200);
    let current = JournalForm::from_html(&response.text().await.unwrap());
    assert_ne!(current.etag, open.etag);
    let after = app
        .client
        .get(format!("{endpoint}?include_entries=true"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(after.status().as_u16(), 200);
    assert_eq!(after.headers()["cache-control"], "no-store");
    let revision = after.headers()["etag"].clone();
    assert_ne!(revision, previous);
    let data = after.json::<Value>().await.unwrap()["data"].clone();
    assert_eq!(data["notes"], "Original [episode] note\nSecond line");
    assert_eq!(data["entries"].as_array().unwrap().len(), 1);
    let entry = &data["entries"][0];
    assert_eq!(entry["occurred_on"], "2026-06-19");
    assert_eq!(entry["body"], open.body);
    assert_eq!(entry["occurred_time"], Value::Null);
    assert_eq!(entry["time_zone"], Value::Null);
    let collection = endpoint.rsplit_once('/').unwrap().0;
    let mut changes_url = reqwest::Url::parse(collection).unwrap();
    changes_url
        .query_pairs_mut()
        .append_pair("updated_since", &updated_since)
        .append_pair("include_entries", "true");
    let changes = app
        .client
        .get(changes_url)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(changes.status().as_u16(), 200);
    assert!(
        changes.json::<Value>().await.unwrap()["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|change| change["id"] == data["id"] && change["entries"] == data["entries"])
    );
    let stale = app
        .client
        .patch(&endpoint)
        .bearer_auth(&token)
        .header("if-match", previous)
        .json(&json!({"health_event":{"title":"Rejected stale title"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(stale.status().as_u16(), 409);
    let moved = app
        .client
        .patch(&endpoint)
        .bearer_auth(&token)
        .header("if-match", revision)
        .json(&json!({"health_event":{"person_id":app.fixture.minor.id.to_string()}}))
        .send()
        .await
        .unwrap();
    assert!([403, 422].contains(&moved.status().as_u16()));
    assert_eq!(open.post(&app, &cookie, &path).await.status().as_u16(), 409);
    assert_eq!(
        open.end(&app, &cookie, &path, "2026-06-19")
            .await
            .status()
            .as_u16(),
        409
    );
    assert_eq!(
        current
            .end(&app, &cookie, &path, "2026-06-18")
            .await
            .status()
            .as_u16(),
        422
    );
    let closed = current.end(&app, &cookie, &path, "2026-06-19").await;
    assert_eq!(closed.status().as_u16(), 200);
    let html = closed.text().await.unwrap();
    assert!(!html.contains("Add update"));
    assert!(html.contains(open.body));
    assert_eq!(
        current.post(&app, &cookie, &path).await.status().as_u16(),
        409
    );
    app.close().await;
}

#[tokio::test]
async fn health_episode_journal_requires_opt_in_for_api_entries() {
    let app = Application::new().await;
    let token = app.token().await;
    let path = journal_episode(&app, app.fixture.adult.id, &token).await;
    let id = path.rsplit('/').next().unwrap();
    let household = format!(
        "{}/api/v1/households/{}",
        app.origin, app.fixture.household.id
    );
    let collection = format!("{household}/health_events");
    let endpoint = format!("{collection}/{id}");
    let cookie = platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email).await;
    let (cookie, html) = platform::form_page(&app, &cookie, &path).await;
    let form = JournalForm::from_html(&html);
    assert_eq!(form.post(&app, &cookie, &path).await.status().as_u16(), 200);

    let default = app
        .client
        .get(&endpoint)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(default.status().as_u16(), 200);
    let revision = default.headers()["etag"].clone();
    let legacy = default.json::<Value>().await.unwrap()["data"].clone();
    let expected_fields = [
        "ended_on",
        "event_kind",
        "id",
        "medication_ids",
        "medication_portable_ids",
        "notes",
        "person_id",
        "person_portable_id",
        "portable_id",
        "severity",
        "started_on",
        "title",
        "updated_at",
    ];
    assert_eq!(
        legacy
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>(),
        expected_fields.into_iter().collect(),
    );

    for (url, shown) in [
        (collection.clone(), false),
        (format!("{collection}?include_entries=true"), true),
    ] {
        let reply = app
            .client
            .get(url)
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(reply.status().as_u16(), 200);
        let body = reply.json::<Value>().await.unwrap();
        let item = body["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == legacy["id"])
            .unwrap();
        assert_eq!(item.get("entries").is_some(), shown);
    }

    let opt_in = app
        .client
        .get(format!("{endpoint}?include_entries=true"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(opt_in.status().as_u16(), 200);
    assert_eq!(opt_in.headers()["etag"], revision);
    let data = opt_in.json::<Value>().await.unwrap()["data"].clone();
    assert_eq!(data["entries"][0]["body"], form.body);

    for route in ["sync/snapshot", "mobile_snapshot"] {
        let sync = app
            .client
            .get(format!("{household}/{route}"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(sync.status().as_u16(), 200);
        let body = sync.json::<Value>().await.unwrap();
        let event = body["data"]["records"]["health_events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["portable_id"] == legacy["portable_id"])
            .unwrap();
        let expected_sync_fields = [
            "ended_on",
            "etag",
            "event_kind",
            "medication_portable_ids",
            "notes",
            "person_portable_id",
            "portable_id",
            "severity",
            "started_on",
            "title",
            "updated_at",
        ];
        assert_eq!(
            event
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<std::collections::BTreeSet<_>>(),
            expected_sync_fields.into_iter().collect(),
            "{route}",
        );
        assert_eq!(event["etag"], revision.to_str().unwrap());
    }

    let patch = app
        .client
        .patch(format!("{endpoint}?include_entries=true"))
        .bearer_auth(&token)
        .header("if-match", revision)
        .json(&json!({"health_event":{"title":"Synthetic corrected title"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(patch.status().as_u16(), 200);
    let updated = patch.headers()["etag"].clone();
    assert_eq!(
        patch.json::<Value>().await.unwrap()["data"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>(),
        expected_fields.into_iter().collect(),
    );
    let refreshed = app
        .client
        .get(format!("{endpoint}?include_entries=true"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(refreshed.status().as_u16(), 200);
    assert_eq!(refreshed.headers()["etag"], updated);
    assert_eq!(
        refreshed.json::<Value>().await.unwrap()["data"]["entries"],
        data["entries"]
    );
    app.close().await;
}

#[tokio::test]
async fn health_episode_close_defaults_to_household_care_day() {
    use chrono::Timelike;
    use med_tracker::models::_entities::households;

    let app = Application::new().await;
    let token = app.token().await;
    let now = chrono::Utc::now();
    let zone: chrono_tz::Tz = if now.hour() < 10 {
        "Etc/GMT+12"
    } else {
        "Pacific/Kiritimati"
    }
    .parse()
    .unwrap();
    let today = now.with_timezone(&zone).date_naive();
    assert_ne!(today, now.date_naive());
    households::ActiveModel {
        id: Set(app.fixture.household.id),
        timezone: Set(zone.name().to_owned()),
        ..Default::default()
    }
    .update(&app.fixture.admin)
    .await
    .unwrap();

    let path = journal_episode(&app, app.fixture.adult.id, &token).await;
    let id = path.rsplit('/').next().unwrap();
    let url = format!(
        "{}/api/v1/households/{}/health_events/{id}",
        app.origin, app.fixture.household.id
    );
    let episode = app
        .client
        .get(&url)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(episode.status().as_u16(), 200);
    let closed = app
        .client
        .post(format!("{url}/close"))
        .bearer_auth(&token)
        .header("if-match", episode.headers()["etag"].clone())
        .send()
        .await
        .unwrap();
    assert_eq!(closed.status().as_u16(), 200);
    let body = closed.json::<Value>().await.unwrap();
    assert_eq!(body["data"]["ended_on"], today.to_string());
    assert_eq!(body["data"].get("ended_time"), Some(&Value::Null));
    app.close().await;
}

#[tokio::test]
async fn health_episode_journal_rollback_delete_preserves_entries() {
    use med_tracker::models::{access, entities::health_event};

    let app = Application::new().await;
    let token = app.token().await;
    let person = app.fixture.adult.id;
    let journalled = journal_episode(&app, person, &token).await;
    let empty = journal_episode(&app, person, &token).await;
    let (cookie, html) = platform::form_page(
        &app,
        &platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email).await,
        &journalled,
    )
    .await;
    let form = JournalForm::from_html(&html);
    assert_eq!(
        form.post(&app, &cookie, &journalled)
            .await
            .status()
            .as_u16(),
        200
    );
    let id = |path: &str| path.rsplit('/').next().unwrap().parse::<i64>().unwrap();

    let scope = app.fixture.scope();
    let tenant = access::begin(&app.fixture.runtime, &scope, None)
        .await
        .unwrap();
    let ordinary = health_event::Entity::delete_by_id(id(&empty))
        .exec(tenant.transaction())
        .await
        .unwrap();
    assert_eq!(ordinary.rows_affected, 1);
    tenant.commit().await.unwrap();

    let tenant = access::begin(&app.fixture.runtime, &scope, None)
        .await
        .unwrap();
    let error = health_event::Entity::delete_by_id(id(&journalled))
        .exec(tenant.transaction())
        .await
        .expect_err("the legacy delete must fail before cascading to journal entries");
    assert!(matches!(
        error.sql_err(),
        Some(sea_orm::SqlErr::ForeignKeyConstraintViolation(_))
    ));
    tenant.rollback().await.unwrap();

    let reply = app
        .client
        .get(format!(
            "{}/api/v1/households/{}/health_events/{}?include_entries=true",
            app.origin,
            app.fixture.household.id,
            id(&journalled),
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status().as_u16(), 200);
    let body = reply.json::<Value>().await.unwrap();
    assert_eq!(body["data"]["entries"][0]["body"], form.body);
    app.close().await;
}

#[derive(Clone)]
struct JournalForm {
    csrf: String,
    etag: String,
    date: &'static str,
    time: &'static str,
    body: &'static str,
}

impl JournalForm {
    fn from_html(html: &str) -> Self {
        let document = scraper::Html::parse_document(html);
        let selector =
            scraper::Selector::parse("form[action$='/entries'] input[name=etag]").unwrap();
        let etag = document
            .select(&selector)
            .next()
            .unwrap()
            .value()
            .attr("value")
            .unwrap()
            .to_owned();
        Self {
            csrf: platform::hidden_field(html, "authenticity_token"),
            etag,
            date: "2026-06-19",
            time: "",
            body: "Accepted journal note",
        }
    }

    async fn post(&self, app: &Application, cookie: &str, path: &str) -> reqwest::Response {
        platform::post_form(
            app,
            cookie,
            &format!("{path}/entries"),
            &[
                ("authenticity_token", self.csrf.as_str()),
                ("etag", self.etag.as_str()),
                ("occurred_on", self.date),
                ("occurred_time", self.time),
                ("body", self.body),
                ("locale", "en"),
            ],
        )
        .await
    }

    async fn end(
        &self,
        app: &Application,
        cookie: &str,
        path: &str,
        date: &str,
    ) -> reqwest::Response {
        platform::post_form(
            app,
            cookie,
            &format!("{path}/end"),
            &[
                ("authenticity_token", self.csrf.as_str()),
                ("etag", self.etag.as_str()),
                ("ended_on", date),
                ("locale", "en"),
            ],
        )
        .await
    }
}

async fn journal_episode(app: &Application, person: i64, token: &str) -> String {
    let response = app.client.post(format!("{}/api/v1/households/{}/health_events", app.origin, app.fixture.household.id))
        .bearer_auth(token).json(&json!({"health_event":{
            "person_id":person.to_string(), "event_kind":"illness", "title":"Synthetic episode journal",
            "started_on":"2026-06-17", "notes":"Original [episode] note\nSecond line",
        }})).send().await.unwrap();
    assert_eq!(response.status().as_u16(), 201);
    let id = response.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();
    format!(
        "/households/{}/people/{person}/health_events/{id}",
        app.fixture.household.slug
    )
}

#[tokio::test]
async fn health_episode_detail_end_preserves_the_authoritative_event() {
    let app = Application::new().await;
    let token = app.token().await;
    let endpoint = format!(
        "{}/api/v1/households/{}/health_events",
        app.origin, app.fixture.household.id
    );
    let original = app
        .client
        .post(&endpoint)
        .bearer_auth(&token)
        .json(&json!({"health_event":{
            "person_id":app.fixture.adult.id.to_string(),"event_kind":"suspected_side_effect",
            "title":"Synthetic episode detail","started_on":"2026-06-17","severity":"moderate",
            "notes":"Literal [episode] note\nSecond line",
            "medication_ids":[app.fixture.medication.id.to_string()]
        }}))
        .send()
        .await
        .unwrap();
    assert_eq!(original.status().as_u16(), 201);
    let original = original.json::<Value>().await.unwrap();
    let id = original["data"]["id"].as_i64().unwrap();
    let path = format!(
        "/households/{}/people/{}/health_events/{id}",
        app.fixture.household.slug, app.fixture.adult.id
    );
    let cookie = platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email).await;
    let (cookie, html) = platform::form_page(&app, &cookie, &path).await;
    assert!(html.contains("Literal [episode] note\nSecond line"));
    let csrf = platform::hidden_field(&html, "authenticity_token");
    let etag = episode_browser_revision(&html);
    let end = format!("{path}/end");
    for (date, revision, authenticity, expected) in [
        ("2026-06-16", etag.as_str(), csrf.as_str(), 422),
        ("9999-12-31", etag.as_str(), csrf.as_str(), 422),
        ("2026-06-19", "stale", csrf.as_str(), 409),
        ("2026-06-19", etag.as_str(), "", 403),
    ] {
        let response = platform::post_form(
            &app,
            &cookie,
            &end,
            &[
                ("authenticity_token", authenticity),
                ("etag", revision),
                ("ended_on", date),
                ("locale", "en"),
            ],
        )
        .await;
        assert_eq!(response.status().as_u16(), expected);
    }
    let wrong = path.replace(
        &format!("/people/{}/", app.fixture.adult.id),
        &format!("/people/{}/", app.fixture.minor.id),
    );
    let form = [
        ("authenticity_token", csrf.as_str()),
        ("etag", etag.as_str()),
        ("ended_on", "2026-06-19"),
        ("locale", "en"),
    ];
    let denied = platform::post_form(&app, &cookie, &format!("{wrong}/end"), &form).await;
    assert!([403, 404].contains(&denied.status().as_u16()));
    assert!(
        !denied
            .text()
            .await
            .unwrap()
            .contains("Synthetic episode detail")
    );
    let wrong_household = path.replace(&app.fixture.household.slug, "unrelated-household");
    let denied = platform::post_form(&app, &cookie, &format!("{wrong_household}/end"), &form).await;
    assert!([403, 404].contains(&denied.status().as_u16()));
    assert!(
        !denied
            .text()
            .await
            .unwrap()
            .contains("Synthetic episode detail")
    );
    let forged = [form.as_slice(), &[("notes", "Replacement")]].concat();
    assert_eq!(
        platform::post_form(&app, &cookie, &end, &forged)
            .await
            .status()
            .as_u16(),
        422
    );
    for missing in ["etag", "ended_on"] {
        let incomplete = form
            .into_iter()
            .filter(|(name, _)| *name != missing)
            .collect::<Vec<_>>();
        assert_eq!(
            platform::post_form(&app, &cookie, &end, &incomplete)
                .await
                .status()
                .as_u16(),
            422
        );
    }
    assert_eq!(episode_update_counts(&app, id).await, (0, 0));
    let response = platform::post_form(&app, &cookie, &end, &form).await;
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(response.url().path(), path);
    let fresh = app
        .client
        .get(format!("{endpoint}/{id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(fresh["data"]["ended_on"], "2026-06-19");
    for field in [
        "title",
        "started_on",
        "event_kind",
        "severity",
        "notes",
        "medication_ids",
    ] {
        assert_eq!(fresh["data"][field], original["data"][field], "{field}");
    }
    assert_eq!(
        platform::post_form(&app, &cookie, &end, &form)
            .await
            .status()
            .as_u16(),
        409
    );
    let (cookie, html) = platform::form_page(&app, &cookie, &format!("{path}/edit")).await;
    let csrf = platform::hidden_field(&html, "authenticity_token");
    let ended_etag = episode_browser_revision(&html);
    assert!(!ended_etag.is_empty() && ended_etag != etag);
    let replay = platform::post_form(
        &app,
        &cookie,
        &end,
        &[
            ("authenticity_token", &csrf),
            ("etag", &ended_etag),
            ("ended_on", "2026-06-19"),
            ("locale", "en"),
        ],
    )
    .await;
    assert_eq!(replay.status().as_u16(), 409);
    assert_eq!(episode_update_counts(&app, id).await, (1, 1));
    app.close().await;
}

fn episode_browser_revision(html: &str) -> String {
    let document = scraper::Html::parse_document(html);
    let etag = scraper::Selector::parse("input[name=etag]").unwrap();
    document
        .select(&etag)
        .next()
        .unwrap()
        .value()
        .attr("value")
        .unwrap()
        .to_owned()
}

async fn episode_update_counts(app: &Application, id: i64) -> (u64, u64) {
    use med_tracker::models::_entities::{api_change_events as change, versions as version};
    let household = app.fixture.household.id;
    let versions = version::Entity::find()
        .filter(version::Column::HouseholdId.eq(household))
        .filter(version::Column::ItemType.eq("HealthEvent"))
        .filter(version::Column::ItemId.eq(id))
        .filter(version::Column::Event.eq("update"))
        .count(&app.fixture.admin)
        .await
        .unwrap();
    let changes = change::Entity::find()
        .filter(change::Column::HouseholdId.eq(household))
        .filter(change::Column::RecordType.eq("HealthEvent"))
        .filter(change::Column::RecordId.eq(id))
        .filter(change::Column::Action.eq("update"))
        .count(&app.fixture.admin)
        .await
        .unwrap();
    (versions, changes)
}

#[tokio::test]
async fn health_episode_detail_end_rechecks_withdrawn_guardian_while_record_access_remains() {
    use med_tracker::models::_entities::carer_relationships as relationship;
    let app = Application::new().await;
    let token = app.token().await;
    let household = format!(
        "{}/api/v1/households/{}",
        app.origin, app.fixture.household.id
    );
    let child = app
        .client
        .post(format!("{household}/people"))
        .bearer_auth(&token)
        .json(
            &json!({"person":{"name":"Synthetic episode child","date_of_birth":"2020-01-01",
            "person_type":"minor","has_capacity":false,"initial_guardian_declaration":true}}),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(child.status().as_u16(), 201);
    let child_id = child.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();
    let original = json!({"health_event":{"person_id":child_id.to_string(),"event_kind":"illness",
        "title":"Synthetic guardian episode","started_on":"2026-06-17"}});
    let recorded = app
        .client
        .post(format!("{household}/health_events"))
        .bearer_auth(&token)
        .json(&original)
        .send()
        .await
        .unwrap();
    assert_eq!(recorded.status().as_u16(), 201);
    let id = recorded.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();
    let path = format!(
        "/households/{}/people/{child_id}/health_events/{id}",
        app.fixture.household.slug
    );
    let cookie = platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email).await;
    let (cookie, html) = platform::form_page(&app, &cookie, &path).await;
    let csrf = platform::hidden_field(&html, "authenticity_token");
    let etag = episode_browser_revision(&html);
    assert!(!etag.is_empty());
    let form = [
        ("authenticity_token", csrf.as_str()),
        ("etag", etag.as_str()),
        ("ended_on", "2026-06-19"),
        ("locale", "en"),
    ];
    let wrong = path.replace(
        &format!("/people/{child_id}/"),
        &format!("/people/{}/", app.fixture.adult.id),
    );
    let hidden = app
        .client
        .get(format!("{}{wrong}", app.origin))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(hidden.status().as_u16(), 404);
    assert!(
        !hidden
            .text()
            .await
            .unwrap()
            .contains("Synthetic guardian episode")
    );
    let hidden = platform::post_form(&app, &cookie, &format!("{wrong}/end"), &form).await;
    assert_eq!(hidden.status().as_u16(), 404);
    let declaration = relationship::Entity::find()
        .filter(relationship::Column::PatientId.eq(child_id))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap()
        .guardian_declaration_id
        .unwrap();
    let withdrawn = app
        .client
        .patch(format!(
            "{}/api/v1/auth/guardian-declarations/{declaration}",
            app.origin
        ))
        .bearer_auth(&token)
        .json(&json!({"guardian_declaration":{"withdrawn":true,"revision":"1"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(withdrawn.status().as_u16(), 200);
    let denied = platform::post_form(&app, &cookie, &format!("{path}/end"), &form).await;
    assert_eq!(denied.status().as_u16(), 403);
    let (_, html) = platform::form_page(&app, &cookie, &path).await;
    assert!(html.contains("Synthetic guardian episode"));
    assert!(!html.contains("End episode"));
    let can_record = app
        .client
        .post(format!("{household}/health_events"))
        .bearer_auth(&token)
        .json(&original)
        .send()
        .await
        .unwrap();
    assert_eq!(can_record.status().as_u16(), 201);
    assert_eq!(episode_update_counts(&app, id).await, (0, 0));
    app.close().await;
}

#[tokio::test]
async fn health_events_documented_routes_create_read_update_and_revoke() {
    let app = Application::new().await;
    let fixture_household_id = app.fixture.household.id;
    let fixture_person_id = app.fixture.account.person_id;
    let fixture_membership_id = app.fixture.membership.id;
    let fixture_grant_id = app.fixture.grant.id;
    let token = app.token().await;
    let endpoint = format!(
        "{}/api/v1/households/{fixture_household_id}/health_events",
        app.origin
    );
    let unauthenticated = app.client.get(&endpoint).send().await.unwrap();
    assert_eq!(unauthenticated.status().as_u16(), 401);
    assert_eq!(
        unauthenticated.headers().get("cache-control").unwrap(),
        "no-store"
    );
    assert_eq!(
        unauthenticated.headers().get("www-authenticate").unwrap(),
        "Bearer"
    );
    let response = app.client.post(&endpoint).bearer_auth(&token).json(&json!({"health_event": {
        "person_id":fixture_person_id.to_string(), "event_kind":"illness", "title":"Synthetic cold", "started_on":"2026-10-01"
    }})).send().await.unwrap();
    let status = response.status().as_u16();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    let id = body["data"]["id"].as_i64().unwrap_or(-1);
    let read = app
        .client
        .get(format!("{endpoint}/{id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let read_status = read.status().as_u16();
    assert_eq!(read.headers().get("cache-control").unwrap(), "no-store");
    assert!(read.headers().get("x-request-id").is_some());
    let etag = read
        .headers()
        .get("etag")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("missing")
        .to_owned();
    let update = app
        .client
        .patch(format!("{endpoint}/{id}"))
        .bearer_auth(&token)
        .header("if-match", etag)
        .json(&json!({"health_event":{"title":"Synthetic recovered cold","ended_on":"2026-10-03"}}))
        .send()
        .await
        .unwrap();
    let update_status = update.status().as_u16();
    med_tracker::models::_entities::person_access_grants::Entity::update_many()
        .col_expr(
            med_tracker::models::_entities::person_access_grants::Column::RevokedAt,
            sea_orm::sea_query::Expr::value(Some((chrono::Utc::now()).naive_utc())),
        )
        .filter(
            med_tracker::models::_entities::person_access_grants::Column::Id.eq(fixture_grant_id),
        )
        .filter(
            med_tracker::models::_entities::person_access_grants::Column::HouseholdId
                .eq(app.fixture.household.id),
        )
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    let retained = app
        .client
        .get(format!("{endpoint}/{id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let retained_status = retained.status().as_u16();
    med_tracker::models::_entities::household_memberships::Entity::update_many()
        .col_expr(
            med_tracker::models::_entities::household_memberships::Column::Status,
            sea_orm::sea_query::Expr::value("revoked".to_owned()),
        )
        .col_expr(
            med_tracker::models::_entities::household_memberships::Column::RevokedAt,
            sea_orm::sea_query::Expr::value(Some((chrono::Utc::now()).naive_utc())),
        )
        .col_expr(
            med_tracker::models::_entities::household_memberships::Column::PermissionsVersion,
            sea_orm::sea_query::Expr::col(
                med_tracker::models::_entities::household_memberships::Column::PermissionsVersion,
            )
            .add(1),
        )
        .filter(
            med_tracker::models::_entities::household_memberships::Column::Id
                .eq(fixture_membership_id),
        )
        .filter(
            med_tracker::models::_entities::household_memberships::Column::HouseholdId
                .eq(app.fixture.household.id),
        )
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    let denied = app
        .client
        .get(format!("{endpoint}/{id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let denied_status = denied.status().as_u16();
    assert_eq!(denied.headers().get("cache-control").unwrap(), "no-store");
    app.close().await;
    assert_eq!(
        (status, read_status, update_status, denied_status),
        (201, 200, 200, 403)
    );
    assert_eq!(retained_status, 200);
    assert_eq!(body["data"]["ended_on"], Value::Null);
}

#[tokio::test]
// Whole-run exclusive: PostgreSQL trigger functions, trigger installation and sequence privileges are unsupported by SeaORM Schema and SeaQuery Table/Query builders. The raw DDL is limited to this case and removed before closing.
async fn health_events_invalid_dates_hidden_links_and_audit_failure_are_atomic() {
    let app = Application::new().await;
    let fixture_household_id = app.fixture.household.id;
    let fixture_person_id = app.fixture.account.person_id;
    let fixture_medication_id = app.fixture.medication.id;
    let token = app.token().await;
    let endpoint = format!(
        "{}/api/v1/households/{fixture_household_id}/health_events",
        app.origin
    );
    let base = json!({"health_event":{"person_id":fixture_person_id.to_string(),"event_kind":"suspected_side_effect","title":"Synthetic reaction","started_on":"2026-10-03","medication_ids":[fixture_medication_id.to_string()]}});
    for invalid in [
        json!({"ended_on":"2026-10-01"}),
        json!({"title":" "}),
        json!({"event_kind":"unknown"}),
        json!({"medication_ids":["99999"]}),
        json!({"medication_ids":[fixture_medication_id.to_string(),fixture_medication_id.to_string()]}),
    ] {
        let mut body = base.clone();
        for (key, value) in invalid.as_object().unwrap() {
            body["health_event"][key] = value.clone();
        }
        let response = app
            .client
            .post(&endpoint)
            .bearer_auth(&token)
            .json(&body)
            .send()
            .await
            .unwrap();
        assert!([404, 422].contains(&response.status().as_u16()));
    }
    app.fixture.admin.execute_unprepared("CREATE FUNCTION reject_health_event_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.item_type='HealthEvent' THEN RAISE EXCEPTION 'Synthetic health event audit rejection'; END IF; RETURN NEW; END $$").await.unwrap();
    app.fixture.admin.execute_unprepared("CREATE TRIGGER reject_health_event_audit BEFORE INSERT ON versions FOR EACH ROW EXECUTE FUNCTION reject_health_event_audit()").await.unwrap();
    let response = app
        .client
        .post(&endpoint)
        .bearer_auth(&token)
        .json(&base)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    app.fixture
        .admin
        .execute_unprepared("DROP TRIGGER reject_health_event_audit ON versions")
        .await
        .unwrap();
    app.fixture
        .admin
        .execute_unprepared("DROP FUNCTION reject_health_event_audit()")
        .await
        .unwrap();
    app.fixture.admin.execute_unprepared("CREATE FUNCTION reject_health_event_link() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'Synthetic health event link rejection'; END $$").await.unwrap();
    app.fixture.admin.execute_unprepared("CREATE TRIGGER reject_health_event_link BEFORE INSERT ON health_event_medications FOR EACH ROW EXECUTE FUNCTION reject_health_event_link()").await.unwrap();
    let link_failure = app
        .client
        .post(&endpoint)
        .bearer_auth(&token)
        .json(&base)
        .send()
        .await
        .unwrap()
        .status()
        .as_u16();
    let row = app
        .fixture
        .admin
        .query_one_raw({
            let query = Query::select()
                .expr_as(
                    QueryExpr::expr(
                        Query::select()
                            .expr(QueryExpr::expr(QueryFunc::count(
                                sea_orm::sea_query::Expr::col(sea_orm::sea_query::Asterisk),
                            )))
                            .from("health_events")
                            .and_where(
                                QueryExpr::col("household_id")
                                    .eq(QueryExpr::val(fixture_household_id)),
                            )
                            .to_owned(),
                    ),
                    "events",
                )
                .expr_as(
                    QueryExpr::expr(
                        Query::select()
                            .expr(QueryExpr::expr(QueryFunc::count(
                                sea_orm::sea_query::Expr::col(sea_orm::sea_query::Asterisk),
                            )))
                            .from("health_event_medications")
                            .and_where(
                                QueryExpr::col("household_id")
                                    .eq(QueryExpr::val(fixture_household_id)),
                            )
                            .to_owned(),
                    ),
                    "links",
                )
                .expr_as(
                    QueryExpr::expr(
                        Query::select()
                            .expr(QueryExpr::expr(QueryFunc::count(
                                sea_orm::sea_query::Expr::col(sea_orm::sea_query::Asterisk),
                            )))
                            .from("api_change_events")
                            .and_where(
                                QueryExpr::col("household_id")
                                    .eq(QueryExpr::val(fixture_household_id))
                                    .and(
                                        QueryExpr::col("record_type")
                                            .eq(QueryExpr::val("HealthEvent")),
                                    ),
                            )
                            .to_owned(),
                    ),
                    "changes",
                )
                .expr_as(
                    QueryExpr::expr(
                        Query::select()
                            .expr(QueryExpr::expr(QueryFunc::count(
                                sea_orm::sea_query::Expr::col(sea_orm::sea_query::Asterisk),
                            )))
                            .from("versions")
                            .and_where(
                                QueryExpr::col("household_id")
                                    .eq(QueryExpr::val(fixture_household_id))
                                    .and(
                                        QueryExpr::col("item_type")
                                            .eq(QueryExpr::val("HealthEvent")),
                                    ),
                            )
                            .to_owned(),
                    ),
                    "audits",
                )
                .to_owned();
            app.fixture.admin.get_database_backend().build(&query)
        })
        .await
        .unwrap()
        .unwrap();
    let counts: Vec<i64> = ["events", "links", "changes", "audits"]
        .iter()
        .map(|key| row.try_get("", key).unwrap())
        .collect();
    app.fixture
        .admin
        .execute_unprepared(
            "DROP TRIGGER IF EXISTS reject_health_event_link ON health_event_medications",
        )
        .await
        .unwrap();
    app.fixture
        .admin
        .execute_unprepared("DROP TRIGGER IF EXISTS reject_health_event_audit ON versions")
        .await
        .unwrap();
    app.fixture
        .admin
        .execute_unprepared("DROP FUNCTION IF EXISTS reject_health_event_link()")
        .await
        .unwrap();
    app.fixture
        .admin
        .execute_unprepared("DROP FUNCTION IF EXISTS reject_health_event_audit()")
        .await
        .unwrap();
    app.close().await;
    assert_eq!((status, link_failure), (503, 503));
    assert_eq!(counts, vec![0, 0, 0, 0]);
}

#[tokio::test]
async fn health_events_record_grant_creates_but_cannot_manage_or_public_delete() {
    let app = Application::new().await;
    let fixture_household_id = app.fixture.household.id;
    let fixture_minor_id = app.fixture.minor.id;
    let fixture_membership_id = app.fixture.membership.id;
    let fixture_grant_id = app.fixture.grant.id;
    let token = app.token().await;
    med_tracker::models::_entities::person_access_grants::Entity::update_many()
        .col_expr(
            med_tracker::models::_entities::person_access_grants::Column::AccessLevel,
            sea_orm::sea_query::Expr::value("record".to_owned()),
        )
        .col_expr(
            med_tracker::models::_entities::person_access_grants::Column::PersonId,
            sea_orm::sea_query::Expr::value(fixture_minor_id),
        )
        .filter(
            med_tracker::models::_entities::person_access_grants::Column::Id.eq(fixture_grant_id),
        )
        .filter(
            med_tracker::models::_entities::person_access_grants::Column::HouseholdId
                .eq(app.fixture.household.id),
        )
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    med_tracker::models::_entities::household_memberships::Entity::update_many()
        .col_expr(
            med_tracker::models::_entities::household_memberships::Column::Role,
            sea_orm::sea_query::Expr::value("member".to_owned()),
        )
        .filter(
            med_tracker::models::_entities::household_memberships::Column::Id
                .eq(fixture_membership_id),
        )
        .filter(
            med_tracker::models::_entities::household_memberships::Column::HouseholdId
                .eq(app.fixture.household.id),
        )
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    let endpoint = format!(
        "{}/api/v1/households/{fixture_household_id}/health_events",
        app.origin
    );
    let created = app.client.post(&endpoint).bearer_auth(&token).json(&json!({"health_event":{"person_id":fixture_minor_id.to_string(),"event_kind":"illness","title":"Synthetic recorded illness","started_on":"2026-10-01"}})).send().await.unwrap();
    let status = created.status().as_u16();
    let etag = created
        .headers()
        .get("etag")
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    let body: Value = created.json().await.unwrap_or(Value::Null);
    let id = body["data"]["id"].as_i64().unwrap_or(-1);
    let update = app
        .client
        .patch(format!("{endpoint}/{id}"))
        .bearer_auth(&token)
        .header("if-match", etag)
        .json(&json!({"health_event":{"title":"Forbidden"}}))
        .send()
        .await
        .unwrap();
    let update_status = update.status().as_u16();
    let delete = app
        .client
        .delete(format!("{endpoint}/{id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let delete_status = delete.status().as_u16();
    let state = app
        .fixture
        .admin
        .query_one_raw({
            let query = Query::select()
                .expr(QueryExpr::col("title"))
                .expr_as(
                    QueryExpr::expr(
                        Query::select()
                            .expr(QueryExpr::expr(QueryFunc::count(
                                sea_orm::sea_query::Expr::col(sea_orm::sea_query::Asterisk),
                            )))
                            .from("versions")
                            .and_where(
                                QueryExpr::col("household_id")
                                    .eq(QueryExpr::val(fixture_household_id))
                                    .and(
                                        QueryExpr::col("item_type")
                                            .eq(QueryExpr::val("HealthEvent")),
                                    )
                                    .and(QueryExpr::col("item_id").eq(QueryExpr::val(id))),
                            )
                            .to_owned(),
                    ),
                    "versions",
                )
                .expr_as(
                    QueryExpr::expr(
                        Query::select()
                            .expr(QueryExpr::expr(QueryFunc::count(
                                sea_orm::sea_query::Expr::col(sea_orm::sea_query::Asterisk),
                            )))
                            .from("api_change_events")
                            .and_where(
                                QueryExpr::col("household_id")
                                    .eq(QueryExpr::val(fixture_household_id))
                                    .and(
                                        QueryExpr::col("record_type")
                                            .eq(QueryExpr::val("HealthEvent")),
                                    )
                                    .and(QueryExpr::col("record_id").eq(QueryExpr::val(id))),
                            )
                            .to_owned(),
                    ),
                    "changes",
                )
                .from("health_events")
                .and_where(
                    QueryExpr::col("household_id")
                        .eq(QueryExpr::val(fixture_household_id))
                        .and(QueryExpr::col("id").eq(QueryExpr::val(id))),
                )
                .to_owned();
            app.fixture.admin.get_database_backend().build(&query)
        })
        .await
        .unwrap()
        .unwrap();
    let title: String = state.try_get("", "title").unwrap();
    let versions: i64 = state.try_get("", "versions").unwrap();
    let changes: i64 = state.try_get("", "changes").unwrap();
    app.close().await;
    assert_eq!((status, update_status, delete_status), (201, 403, 403));
    assert_eq!(title, "Synthetic recorded illness");
    assert_eq!((versions, changes), (1, 1));
}

#[tokio::test]
async fn health_events_collection_and_request_boundaries_follow_documented_contract() {
    let app = Application::new().await;
    let fixture_account_id = app.fixture.account.id;
    let fixture_household_id = app.fixture.household.id;
    let token = app.token().await;
    let endpoint = format!(
        "{}/api/v1/households/{fixture_household_id}/health_events",
        app.origin
    );
    let unauthenticated = app
        .client
        .get(&endpoint)
        .send()
        .await
        .unwrap()
        .status()
        .as_u16();
    let collection = app
        .client
        .get(format!("{endpoint}?page=1&per_page=1"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let collection_status = collection.status().as_u16();
    let body: Value = collection.json().await.unwrap_or(Value::Null);
    let malformed = app
        .client
        .post(&endpoint)
        .bearer_auth(&token)
        .json(&json!({"other":{}}))
        .send()
        .await
        .unwrap()
        .status()
        .as_u16();
    let mut invalid_pages = Vec::new();
    let mut invalid_codes = Vec::new();
    for query in ["page=0", "per_page=101", "updated_since=invalid"] {
        let rejected = app
            .client
            .get(format!("{endpoint}?{query}"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        invalid_pages.push(rejected.status().as_u16());
        let rejected_body: Value = rejected.json().await.unwrap_or(Value::Null);
        invalid_codes.push(rejected_body["error"]["code"].clone());
    }
    let _households_72002 = med_tracker::models::_entities::households::ActiveModel {
        created_by_account_id: sea_orm::Set(Some(fixture_account_id)),
        name: sea_orm::Set("Other synthetic household".to_owned()),
        slug: sea_orm::Set(format!(
            "{}-{}",
            "health-event-foreign-household",
            uuid::Uuid::new_v4()
        )),
        timezone: sea_orm::Set("UTC".to_owned()),
        created_at: sea_orm::Set((chrono::Utc::now()).naive_utc()),
        updated_at: sea_orm::Set((chrono::Utc::now()).naive_utc()),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let foreign = app
        .client
        .get(format!(
            "{}/api/v1/households/{fixture_72002}/health_events",
            app.origin,
            fixture_72002 = _households_72002.id
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .status()
        .as_u16();
    app.close().await;
    assert_eq!(
        (unauthenticated, collection_status, malformed, foreign),
        (401, 200, 400, 403)
    );
    assert_eq!(invalid_pages, [422, 422, 422]);
    assert_eq!(
        invalid_codes,
        [
            json!("unprocessable_content"),
            json!("unprocessable_content"),
            json!("unprocessable_content")
        ]
    );
    assert_eq!(body["data"], json!([]));
    assert_eq!(body["meta"], json!({"page":1,"per_page":1,"total_count":0}));
}

#[tokio::test]
async fn health_events_put_and_stale_preconditions_preserve_links_and_audits() {
    let app = Application::new().await;
    let fixture_household_id = app.fixture.household.id;
    let fixture_person_id = app.fixture.account.person_id;
    let fixture_medication_id = app.fixture.medication.id;
    let token = app.token().await;
    let endpoint = format!(
        "{}/api/v1/households/{fixture_household_id}/health_events",
        app.origin
    );
    let created = app
        .client
        .post(&endpoint)
        .bearer_auth(&token)
        .json(&json!({"health_event":{
            "person_id":fixture_person_id.to_string(),"event_kind":"suspected_side_effect","title":"Synthetic reaction",
            "started_on":"2026-10-01","medication_ids":[fixture_medication_id.to_string()]
        }}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status().as_u16(), 201);
    let original_etag = created
        .headers()
        .get("etag")
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    let original: Value = created.json().await.unwrap();
    let id = original["data"]["id"].as_i64().unwrap();
    let resource = format!("{endpoint}/{id}");
    let missing = app
        .client
        .put(&resource)
        .bearer_auth(&token)
        .json(&json!({"health_event":{"title":"Missing precondition"}}))
        .send()
        .await
        .unwrap();
    let missing_status = missing.status().as_u16();
    let updated = app.client.put(&resource).bearer_auth(&token).header("if-match",&original_etag)
        .json(&json!({"health_event":{"title":"Synthetic updated reaction","notes":"Retained draft"}})).send().await.unwrap();
    let updated_status = updated.status().as_u16();
    let current_etag = updated
        .headers()
        .get("etag")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let stale = app
        .client
        .patch(&resource)
        .bearer_auth(&token)
        .header("if-match", &original_etag)
        .json(&json!({"health_event":{"title":"Stale title","medication_ids":[]}}))
        .send()
        .await
        .unwrap();
    let stale_status = stale.status().as_u16();
    let row = app
        .fixture
        .admin
        .query_one_raw({
            let query = Query::select()
                .expr(QueryExpr::col(("h", "title")))
                .expr_as(
                    QueryExpr::expr(
                        Query::select()
                            .expr(QueryExpr::expr(QueryFunc::count(
                                sea_orm::sea_query::Expr::col(sea_orm::sea_query::Asterisk),
                            )))
                            .from("health_event_medications")
                            .and_where(
                                QueryExpr::col("household_id")
                                    .eq(QueryExpr::val(fixture_household_id))
                                    .and(
                                        QueryExpr::col("health_event_id")
                                            .eq(QueryExpr::col(("h", "id"))),
                                    ),
                            )
                            .to_owned(),
                    ),
                    "links",
                )
                .expr_as(
                    QueryExpr::expr(
                        Query::select()
                            .expr(QueryExpr::expr(QueryFunc::count(
                                sea_orm::sea_query::Expr::col(sea_orm::sea_query::Asterisk),
                            )))
                            .from("versions")
                            .and_where(
                                QueryExpr::col("household_id")
                                    .eq(QueryExpr::val(fixture_household_id))
                                    .and(
                                        QueryExpr::col("item_type")
                                            .eq(QueryExpr::val("HealthEvent")),
                                    )
                                    .and(QueryExpr::col("item_id").eq(QueryExpr::col(("h", "id")))),
                            )
                            .to_owned(),
                    ),
                    "audits",
                )
                .from_as("health_events", "h")
                .and_where(
                    QueryExpr::col(("h", "household_id"))
                        .eq(QueryExpr::val(fixture_household_id))
                        .and(QueryExpr::col(("h", "id")).eq(QueryExpr::val(id))),
                )
                .to_owned();
            app.fixture.admin.get_database_backend().build(&query)
        })
        .await
        .unwrap()
        .unwrap();
    let title: String = row.try_get("", "title").unwrap();
    let links: i64 = row.try_get("", "links").unwrap();
    let audits: i64 = row.try_get("", "audits").unwrap();
    app.close().await;
    assert_eq!(
        (missing_status, updated_status, stale_status),
        (409, 200, 409)
    );
    assert_ne!(original_etag, current_etag);
    assert_eq!(
        (title.as_str(), links, audits),
        ("Synthetic updated reaction", 1, 2)
    );
}

#[tokio::test]
async fn health_events_participation_allows_record_and_departure_hides_subject() {
    let app = Application::new().await;
    let fixture_household_id = app.fixture.household.id;
    let fixture_person_id = app.fixture.account.person_id;
    let fixture_minor_id = app.fixture.minor.id;
    let fixture_grant_id = app.fixture.grant.id;
    let token = app.token().await;
    let _health_events_87001 = med_tracker::models::_entities::health_events::ActiveModel {
        household_id: sea_orm::Set(fixture_household_id),
        person_id: sea_orm::Set(fixture_minor_id),
        event_kind: sea_orm::Set(0),
        title: sea_orm::Set("Hidden synthetic event".to_owned()),
        started_on: sea_orm::Set("2026-10-01".parse::<chrono::NaiveDate>().unwrap()),
        created_at: sea_orm::Set((chrono::Utc::now()).naive_utc()),
        updated_at: sea_orm::Set((chrono::Utc::now()).naive_utc()),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    med_tracker::models::_entities::person_access_grants::Entity::update_many()
        .col_expr(
            med_tracker::models::_entities::person_access_grants::Column::AccessLevel,
            sea_orm::sea_query::Expr::value("view".to_owned()),
        )
        .filter(
            med_tracker::models::_entities::person_access_grants::Column::Id.eq(fixture_grant_id),
        )
        .filter(
            med_tracker::models::_entities::person_access_grants::Column::HouseholdId
                .eq(app.fixture.household.id),
        )
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    let endpoint = format!(
        "{}/api/v1/households/{fixture_household_id}/health_events",
        app.origin
    );
    let hidden = app
        .client
        .get(format!(
            "{endpoint}/{fixture_87001}",
            fixture_87001 = _health_events_87001.id
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let hidden_status = hidden.status().as_u16();
    let collection: Value = app
        .client
        .get(&endpoint)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let create = app.client.post(&endpoint).bearer_auth(&token).json(&json!({"health_event":{
        "person_id":fixture_person_id.to_string(),"event_kind":"illness","title":"Recorded participant event","started_on":"2026-10-01"
    }})).send().await.unwrap();
    let create_status = create.status().as_u16();
    med_tracker::models::_entities::household_memberships::Entity::update_many()
        .col_expr(
            med_tracker::models::_entities::household_memberships::Column::Status,
            sea_orm::sea_query::Expr::value("revoked".to_owned()),
        )
        .col_expr(
            med_tracker::models::_entities::household_memberships::Column::RevokedAt,
            sea_orm::sea_query::Expr::value(Some((chrono::Utc::now()).naive_utc())),
        )
        .col_expr(
            med_tracker::models::_entities::household_memberships::Column::PermissionsVersion,
            sea_orm::sea_query::Expr::col(
                med_tracker::models::_entities::household_memberships::Column::PermissionsVersion,
            )
            .add(1),
        )
        .filter(
            med_tracker::models::_entities::household_memberships::Column::HouseholdId
                .eq(fixture_household_id),
        )
        .filter(
            med_tracker::models::_entities::household_memberships::Column::PersonId
                .eq(fixture_minor_id),
        )
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    let departed = app
        .client
        .get(format!(
            "{endpoint}/{fixture_87001}",
            fixture_87001 = _health_events_87001.id
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let departed_status = departed.status().as_u16();
    let remaining: Value = app
        .client
        .get(&endpoint)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let rows = app
        .fixture
        .admin
        .query_one_raw({
            let query = Query::select()
                .expr_as(
                    QueryExpr::expr(
                        Query::select()
                            .expr(QueryExpr::expr(QueryFunc::count(
                                sea_orm::sea_query::Expr::col(sea_orm::sea_query::Asterisk),
                            )))
                            .from("health_events")
                            .and_where(
                                QueryExpr::col("household_id")
                                    .eq(QueryExpr::val(fixture_household_id)),
                            )
                            .to_owned(),
                    ),
                    "events",
                )
                .expr_as(
                    QueryExpr::expr(
                        Query::select()
                            .expr(QueryExpr::expr(QueryFunc::count(
                                sea_orm::sea_query::Expr::col(sea_orm::sea_query::Asterisk),
                            )))
                            .from("versions")
                            .and_where(
                                QueryExpr::col("household_id")
                                    .eq(QueryExpr::val(fixture_household_id))
                                    .and(
                                        QueryExpr::col("item_type")
                                            .eq(QueryExpr::val("HealthEvent")),
                                    ),
                            )
                            .to_owned(),
                    ),
                    "audits",
                )
                .to_owned();
            app.fixture.admin.get_database_backend().build(&query)
        })
        .await
        .unwrap()
        .unwrap();
    let events: i64 = rows.try_get("", "events").unwrap();
    let audits: i64 = rows.try_get("", "audits").unwrap();
    app.close().await;
    assert_eq!((hidden_status, create_status), (200, 201));
    assert_eq!(departed_status, 404);
    assert_eq!(collection["data"].as_array().unwrap().len(), 1);
    assert_eq!(collection["data"][0]["id"], _health_events_87001.id);
    assert_eq!(remaining["data"].as_array().unwrap().len(), 1);
    assert_eq!(remaining["meta"]["total_count"], 1);
    assert_ne!(remaining["data"][0]["id"], _health_events_87001.id);
    assert_eq!(collection["meta"]["total_count"], 1);
    assert_eq!((events, audits), (2, 1));
}

#[tokio::test]
async fn health_events_browser_role_matrix_preserves_view_record_manage_boundaries() {
    use med_tracker::models::{
        access::{self, Actor, HouseholdScope},
        care::health_events::browser,
        identity::credentials::{CredentialMethod, CredentialProvenance},
    };
    for (label, role, relationship, level, self_subject, can_create, can_manage) in [
        (
            "administrator",
            "administrator",
            "family_member",
            "manage",
            false,
            true,
            false,
        ),
        (
            "clinician",
            "member",
            "professional",
            "record",
            false,
            true,
            false,
        ),
        ("self", "member", "self", "manage", true, true, true),
        (
            "carer",
            "member",
            "professional",
            "record",
            false,
            true,
            false,
        ),
        (
            "legacy_parent",
            "member",
            "parent",
            "manage",
            false,
            true,
            false,
        ),
        (
            "participant_without_manage",
            "member",
            "parent",
            "view",
            false,
            true,
            false,
        ),
    ] {
        let app = Application::new().await;
        let fixture_account_id = app.fixture.account.id;
        let fixture_household_id = app.fixture.household.id;
        let fixture_person_id = app.fixture.account.person_id;
        let fixture_minor_id = app.fixture.minor.id;
        let fixture_membership_id = app.fixture.membership.id;
        let fixture_grant_id = app.fixture.grant.id;
        let person_id = if self_subject {
            fixture_person_id
        } else {
            fixture_minor_id
        };
        med_tracker::models::_entities::household_memberships::Entity::update_many()
            .col_expr(
                med_tracker::models::_entities::household_memberships::Column::Role,
                sea_orm::sea_query::Expr::value(role.to_owned()),
            )
            .filter(
                med_tracker::models::_entities::household_memberships::Column::Id
                    .eq(fixture_membership_id),
            )
            .filter(
                med_tracker::models::_entities::household_memberships::Column::HouseholdId
                    .eq(app.fixture.household.id),
            )
            .exec(&app.fixture.admin)
            .await
            .unwrap();
        med_tracker::models::_entities::person_access_grants::Entity::update_many()
            .col_expr(
                med_tracker::models::_entities::person_access_grants::Column::PersonId,
                sea_orm::sea_query::Expr::value(person_id),
            )
            .col_expr(
                med_tracker::models::_entities::person_access_grants::Column::RelationshipType,
                sea_orm::sea_query::Expr::value(relationship.to_owned()),
            )
            .col_expr(
                med_tracker::models::_entities::person_access_grants::Column::AccessLevel,
                sea_orm::sea_query::Expr::value(level.to_owned()),
            )
            .filter(
                med_tracker::models::_entities::person_access_grants::Column::Id
                    .eq(fixture_grant_id),
            )
            .filter(
                med_tracker::models::_entities::person_access_grants::Column::HouseholdId
                    .eq(app.fixture.household.id),
            )
            .exec(&app.fixture.admin)
            .await
            .unwrap();
        let scope = HouseholdScope {
            actor: Actor {
                account_id: fixture_account_id,
            },
            household_id: fixture_household_id,
            request_id: format!("synthetic-health-{label}"),
        };
        let provenance = CredentialProvenance {
            method: CredentialMethod::BrowserSession,
            reference: "synthetic-session".to_owned(),
        };
        let mut draft = std::collections::HashMap::from([
            ("event_kind".to_owned(), "illness".to_owned()),
            ("title".to_owned(), format!("Synthetic {label} event")),
            ("started_on".to_owned(), "2026-10-01".to_owned()),
            ("ongoing".to_owned(), "1".to_owned()),
        ]);
        let tenant = access::begin(&app.fixture.runtime, &scope, None)
            .await
            .unwrap();
        let created = browser::save(&tenant, person_id, None, &draft, &provenance).await;
        assert_eq!(created.is_ok(), can_create, "{label}: create");
        if !can_create {
            tenant.rollback().await.unwrap();
            app.close().await;
            continue;
        }
        tenant.commit().await.unwrap();
        let tenant = access::begin(&app.fixture.runtime, &scope, None)
            .await
            .unwrap();
        let events = browser::collection(&tenant, person_id).await.unwrap();
        assert_eq!(events.len(), 1, "{label}: view");
        let id = events[0].id.to_string();
        draft.insert("etag".to_owned(), events[0].etag.clone());
        draft.insert("title".to_owned(), format!("Synthetic {label} updated"));
        assert_eq!(
            browser::save(&tenant, person_id, Some(&id), &draft, &provenance)
                .await
                .is_ok(),
            can_manage,
            "{label}: edit"
        );
        tenant.rollback().await.unwrap();
        let tenant = access::begin(&app.fixture.runtime, &scope, None)
            .await
            .unwrap();
        assert_eq!(
            browser::delete(&tenant, person_id, &id, &events[0].etag, &provenance)
                .await
                .is_ok(),
            can_manage,
            "{label}: delete"
        );
        tenant.rollback().await.unwrap();
        med_tracker::models::_entities::person_access_grants::Entity::update_many()
            .col_expr(
                med_tracker::models::_entities::person_access_grants::Column::RevokedAt,
                sea_orm::sea_query::Expr::value(Some((chrono::Utc::now()).naive_utc())),
            )
            .filter(
                med_tracker::models::_entities::person_access_grants::Column::Id
                    .eq(fixture_grant_id),
            )
            .filter(
                med_tracker::models::_entities::person_access_grants::Column::HouseholdId
                    .eq(app.fixture.household.id),
            )
            .exec(&app.fixture.admin)
            .await
            .unwrap();
        let tenant = access::begin(&app.fixture.runtime, &scope, None)
            .await
            .unwrap();
        assert_eq!(
            browser::collection(&tenant, person_id).await.unwrap().len(),
            1,
            "{label}: grant-free participant view"
        );
        assert!(
            browser::save(&tenant, person_id, None, &draft, &provenance)
                .await
                .is_ok(),
            "{label}: grant-free participant record"
        );
        assert_eq!(
            access::require_person_access(&tenant, person_id, access::PersonAccess::Manage)
                .await
                .is_ok(),
            person_id == fixture_person_id,
            "{label}: only canonical self Manage remains after grant revocation"
        );
        tenant.rollback().await.unwrap();
        med_tracker::models::_entities::household_memberships::Entity::update_many().col_expr(med_tracker::models::_entities::household_memberships::Column::Status, sea_orm::sea_query::Expr::value("revoked".to_owned())).col_expr(med_tracker::models::_entities::household_memberships::Column::RevokedAt, sea_orm::sea_query::Expr::value(Some((chrono::Utc::now()).naive_utc()))).col_expr(med_tracker::models::_entities::household_memberships::Column::PermissionsVersion, sea_orm::sea_query::Expr::col(med_tracker::models::_entities::household_memberships::Column::PermissionsVersion).add(1)).filter(med_tracker::models::_entities::household_memberships::Column::HouseholdId.eq(fixture_household_id)).filter(med_tracker::models::_entities::household_memberships::Column::PersonId.eq(person_id)).exec(&app.fixture.admin).await.unwrap();
        let departed = access::begin(&app.fixture.runtime, &scope, None).await;
        if person_id == fixture_person_id {
            assert!(
                departed.is_err(),
                "{label}: departed actor must not start a household transaction"
            );
        } else {
            let tenant = departed.unwrap();
            assert!(
                browser::collection(&tenant, person_id).await.is_err(),
                "{label}: departed subject view"
            );
            assert!(
                browser::save(&tenant, person_id, None, &draft, &provenance)
                    .await
                    .is_err(),
                "{label}: departed subject record"
            );
            tenant.rollback().await.unwrap();
        }
        app.close().await;
    }
}

#[tokio::test]
async fn health_events_browser_preserves_unselectable_links_and_audits_link_changes() {
    use med_tracker::models::{
        access::{self, Actor, HouseholdScope},
        care::health_events::browser,
        identity::credentials::{CredentialMethod, CredentialProvenance},
    };
    let app = Application::new().await;
    let fixture_account_id = app.fixture.account.id;
    let fixture_household_id = app.fixture.household.id;
    let fixture_person_id = app.fixture.account.person_id;
    let fixture_medication_id = app.fixture.medication.id;
    let fixture_assignment_id = app.fixture.assignment.id;
    let token = app.token().await;
    let response = app.client.post(format!("{}/api/v1/households/{fixture_household_id}/health_events",app.origin))
        .bearer_auth(&token)
        .json(&json!({"health_event":{"person_id":fixture_person_id.to_string(),"event_kind":"suspected_side_effect","title":"Synthetic linked reaction","started_on":"2026-10-01","medication_ids":[fixture_medication_id.to_string()]}}))
        .send().await.unwrap();
    assert_eq!(response.status().as_u16(), 201);
    let body: Value = response.json().await.unwrap();
    let id = body["data"]["id"].as_i64().unwrap();
    med_tracker::models::_entities::person_medications::Entity::delete_by_id(fixture_assignment_id)
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    med_tracker::models::_entities::medications::Entity::update_many()
        .col_expr(
            med_tracker::models::_entities::medications::Column::Name,
            sea_orm::sea_query::Expr::value(Some("Renamed synthetic tablets".to_owned())),
        )
        .filter(med_tracker::models::_entities::medications::Column::Id.eq(fixture_medication_id))
        .filter(
            med_tracker::models::_entities::medications::Column::HouseholdId
                .eq(app.fixture.household.id),
        )
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    let scope = HouseholdScope {
        actor: Actor {
            account_id: fixture_account_id,
        },
        household_id: fixture_household_id,
        request_id: "synthetic-preserve-health-links".to_owned(),
    };
    let provenance = CredentialProvenance {
        method: CredentialMethod::BrowserSession,
        reference: "synthetic-session".to_owned(),
    };
    let tenant = access::begin(&app.fixture.runtime, &scope, None)
        .await
        .unwrap();
    assert!(
        browser::medication_options(&tenant, fixture_person_id)
            .await
            .unwrap()
            .is_empty()
    );
    let (_, _, etag) = browser::event(&tenant, fixture_person_id, &id.to_string())
        .await
        .unwrap();
    let mut draft = std::collections::HashMap::from([
        ("event_kind".to_owned(), "suspected_side_effect".to_owned()),
        ("title".to_owned(), "Synthetic edited reaction".to_owned()),
        ("started_on".to_owned(), "2026-10-01".to_owned()),
        ("ongoing".to_owned(), "1".to_owned()),
        ("etag".to_owned(), etag),
    ]);
    browser::save(
        &tenant,
        fixture_person_id,
        Some(&id.to_string()),
        &draft,
        &provenance,
    )
    .await
    .unwrap();
    tenant.commit().await.unwrap();
    let tenant = access::begin(&app.fixture.runtime, &scope, None)
        .await
        .unwrap();
    let (_, links, _) = browser::event(&tenant, fixture_person_id, &id.to_string())
        .await
        .unwrap();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].medication_name, "Synthetic tablets");
    tenant.rollback().await.unwrap();
    med_tracker::models::_entities::person_medications::ActiveModel {
        household_id: sea_orm::Set(fixture_household_id),
        person_id: sea_orm::Set(fixture_person_id),
        medication_id: sea_orm::Set(fixture_medication_id),
        dose_amount: sea_orm::Set(Some("2".parse::<sea_orm::prelude::Decimal>().unwrap())),
        dose_unit: sea_orm::Set(Some("tablet".to_owned())),
        position: sea_orm::Set(0),
        created_at: sea_orm::Set((chrono::Utc::now()).naive_utc()),
        updated_at: sea_orm::Set((chrono::Utc::now()).naive_utc()),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let tenant = access::begin(&app.fixture.runtime, &scope, None)
        .await
        .unwrap();
    let (_, _, etag) = browser::event(&tenant, fixture_person_id, &id.to_string())
        .await
        .unwrap();
    draft.insert("etag".to_owned(), etag);
    browser::save(
        &tenant,
        fixture_person_id,
        Some(&id.to_string()),
        &draft,
        &provenance,
    )
    .await
    .unwrap();
    tenant.commit().await.unwrap();
    let row = app
        .fixture
        .admin
        .query_one_raw({
            let query = Query::select()
                .expr(QueryExpr::col("object_changes"))
                .from("versions")
                .and_where(
                    QueryExpr::col("household_id")
                        .eq(QueryExpr::val(fixture_household_id))
                        .and(QueryExpr::col("item_type").eq(QueryExpr::val("HealthEvent")))
                        .and(QueryExpr::col("item_id").eq(QueryExpr::val(id)))
                        .and(QueryExpr::col("event").eq(QueryExpr::val("update"))),
                )
                .order_by_expr(QueryExpr::col("id"), sea_orm::sea_query::Order::Desc)
                .limit(1)
                .to_owned();
            app.fixture.admin.get_database_backend().build(&query)
        })
        .await
        .unwrap()
        .unwrap();
    let changes: String = row.try_get("", "object_changes").unwrap();
    let changes: Value = serde_json::from_str(&changes).unwrap();
    assert_eq!(
        changes["medication_links"][0][0]["medication_name"],
        "Synthetic tablets"
    );
    assert_eq!(changes["medication_links"][1], json!([]));
    app.close().await;
}

#[tokio::test]
// Whole-run exclusive: PostgreSQL trigger functions, trigger installation and sequence privileges are unsupported by SeaORM Schema and SeaQuery Table/Query builders. The raw DDL is limited to this case and removed before closing.
async fn health_events_same_second_api_edits_reject_stale_content_etags() {
    let app = Application::new().await;
    let fixture_household_id = app.fixture.household.id;
    let fixture_person_id = app.fixture.account.person_id;
    let token = app.token().await;
    let endpoint = format!(
        "{}/api/v1/households/{fixture_household_id}/health_events",
        app.origin
    );
    let created=app.client.post(&endpoint).bearer_auth(&token).json(&json!({"health_event":{
        "person_id":fixture_person_id.to_string(),"event_kind":"illness","title":"Original synthetic title","notes":"Original synthetic notes","started_on":"2026-10-01"
    }})).send().await.unwrap();
    assert_eq!(created.status().as_u16(), 201);
    let body: Value = created.json().await.unwrap();
    let id = body["data"]["id"].as_i64().unwrap();
    med_tracker::models::_entities::health_events::Entity::update_many()
        .col_expr(
            med_tracker::models::_entities::health_events::Column::UpdatedAt,
            sea_orm::sea_query::Expr::value(
                "2026-10-09T12:00:00.100"
                    .parse::<chrono::NaiveDateTime>()
                    .unwrap(),
            ),
        )
        .filter(med_tracker::models::_entities::health_events::Column::Id.eq(id))
        .filter(
            med_tracker::models::_entities::health_events::Column::HouseholdId
                .eq(app.fixture.household.id),
        )
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    app.fixture.admin.execute_unprepared("CREATE FUNCTION fixed_health_timestamp() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN NEW.updated_at := timestamp '2026-10-09 12:00:00.300'; RETURN NEW; END $$").await.unwrap();
    app.fixture.admin.execute_unprepared("CREATE TRIGGER fixed_health_timestamp BEFORE UPDATE ON health_events FOR EACH ROW EXECUTE FUNCTION fixed_health_timestamp()").await.unwrap();
    let resource = format!("{endpoint}/{id}");
    let read = app
        .client
        .get(&resource)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let original_etag = read.headers()["etag"].to_str().unwrap().to_owned();
    let original: Value = read.json().await.unwrap();
    let updated=app.client.patch(&resource).bearer_auth(&token).header("if-match",&original_etag)
        .json(&json!({"health_event":{"title":"Newer synthetic title","notes":"Newer synthetic notes"}})).send().await.unwrap();
    assert_eq!(updated.status().as_u16(), 200);
    let updated_etag = updated.headers()["etag"].to_str().unwrap().to_owned();
    let updated: Value = updated.json().await.unwrap();
    assert_eq!(
        original["data"]["updated_at"],
        updated["data"]["updated_at"]
    );
    assert_ne!(original_etag, updated_etag);
    let stale=app.client.patch(&resource).bearer_auth(&token).header("if-match",&original_etag)
        .json(&json!({"health_event":{"title":"Stale synthetic title","notes":"Stale synthetic notes"}})).send().await.unwrap();
    assert_eq!(stale.status().as_u16(), 409);
    let current: Value = app
        .client
        .get(&resource)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(current["data"]["title"], "Newer synthetic title");
    assert_eq!(current["data"]["notes"], "Newer synthetic notes");
    app.fixture
        .admin
        .execute_unprepared("DROP TRIGGER IF EXISTS fixed_health_timestamp ON health_events")
        .await
        .unwrap();
    app.fixture
        .admin
        .execute_unprepared("DROP FUNCTION IF EXISTS fixed_health_timestamp()")
        .await
        .unwrap();
    app.close().await;
}

#[tokio::test]
async fn health_events_browser_unchanged_medication_set_keeps_revision_and_snapshots() {
    use med_tracker::models::{
        access::{self, Actor, HouseholdScope},
        care::health_events::browser,
        identity::credentials::{CredentialMethod, CredentialProvenance},
    };
    let app = Application::new().await;
    let fixture_account_id = app.fixture.account.id;
    let fixture_household_id = app.fixture.household.id;
    let fixture_person_id = app.fixture.account.person_id;
    let fixture_location_id = app.fixture.location.id;
    let fixture_medication_id = app.fixture.medication.id;
    med_tracker::models::_entities::medications::Entity::update_many()
        .col_expr(
            med_tracker::models::_entities::medications::Column::Name,
            sea_orm::sea_query::Expr::value(Some("Zulu synthetic tablets".to_owned())),
        )
        .filter(med_tracker::models::_entities::medications::Column::Id.eq(fixture_medication_id))
        .filter(
            med_tracker::models::_entities::medications::Column::HouseholdId
                .eq(app.fixture.household.id),
        )
        .exec(&app.fixture.admin)
        .await
        .unwrap();
    let _medications_80002 = med_tracker::models::_entities::medications::ActiveModel {
        household_id: sea_orm::Set(fixture_household_id),
        location_id: sea_orm::Set(fixture_location_id),
        name: sea_orm::Set(Some("Alpha synthetic tablets".to_owned())),
        current_supply: sea_orm::Set(Some("10".parse::<sea_orm::prelude::Decimal>().unwrap())),
        dose_amount: sea_orm::Set(Some(2.0)),
        dose_unit: sea_orm::Set(Some("tablet".to_owned())),
        created_at: sea_orm::Set((chrono::Utc::now()).naive_utc()),
        updated_at: sea_orm::Set((chrono::Utc::now()).naive_utc()),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let _person_medications_81002 =
        med_tracker::models::_entities::person_medications::ActiveModel {
            household_id: sea_orm::Set(fixture_household_id),
            person_id: sea_orm::Set(fixture_person_id),
            medication_id: sea_orm::Set(_medications_80002.id),
            dose_amount: sea_orm::Set(Some("2".parse::<sea_orm::prelude::Decimal>().unwrap())),
            dose_unit: sea_orm::Set(Some("tablet".to_owned())),
            position: sea_orm::Set(1),
            created_at: sea_orm::Set((chrono::Utc::now()).naive_utc()),
            updated_at: sea_orm::Set((chrono::Utc::now()).naive_utc()),
            ..Default::default()
        }
        .insert(&app.fixture.admin)
        .await
        .unwrap();
    let token = app.token().await;
    let created = app
        .client
        .post(format!(
            "{}/api/v1/households/{fixture_household_id}/health_events",
            app.origin
        ))
        .bearer_auth(&token)
        .json(&json!({"health_event":{
            "person_id":fixture_person_id.to_string(),"event_kind":"suspected_side_effect","title":"Synthetic reaction",
            "notes":"","started_on":"2026-10-01","medication_ids":[fixture_medication_id.to_string(),_medications_80002.id.to_string()]
        }}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status().as_u16(), 201);
    let body: Value = created.json().await.unwrap();
    let id = body["data"]["id"].as_i64().unwrap();
    let scope = HouseholdScope {
        actor: Actor {
            account_id: fixture_account_id,
        },
        household_id: fixture_household_id,
        request_id: "synthetic-unordered-health-links".to_owned(),
    };
    let provenance = CredentialProvenance {
        method: CredentialMethod::BrowserSession,
        reference: "synthetic-session".to_owned(),
    };
    let tenant = access::begin(&app.fixture.runtime, &scope, None)
        .await
        .unwrap();
    let (_, links, etag) = browser::event(&tenant, fixture_person_id, &id.to_string())
        .await
        .unwrap();
    assert_eq!(
        links
            .iter()
            .map(|link| link.medication_id)
            .collect::<Vec<_>>(),
        vec![Some(fixture_medication_id), Some(_medications_80002.id)]
    );
    let options = browser::medication_options(&tenant, fixture_person_id)
        .await
        .unwrap();
    assert_eq!(
        options.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![_medications_80002.id, fixture_medication_id]
    );
    let draft = std::collections::HashMap::from([
        ("event_kind".to_owned(), "suspected_side_effect".to_owned()),
        ("title".to_owned(), "Synthetic reaction".to_owned()),
        ("notes".to_owned(), "".to_owned()),
        ("started_on".to_owned(), "2026-10-01".to_owned()),
        ("ongoing".to_owned(), "1".to_owned()),
        ("etag".to_owned(), etag.clone()),
        (
            format!("medication_{fixture_medication_id}"),
            "1".to_owned(),
        ),
        (
            format!("medication_{}", _medications_80002.id),
            "1".to_owned(),
        ),
    ]);
    browser::save(
        &tenant,
        fixture_person_id,
        Some(&id.to_string()),
        &draft,
        &provenance,
    )
    .await
    .unwrap();
    let (_, after_links, after_etag) = browser::event(&tenant, fixture_person_id, &id.to_string())
        .await
        .unwrap();
    assert_eq!(etag, after_etag);
    assert_eq!(links, after_links);
    tenant.commit().await.unwrap();
    let row = app
        .fixture
        .admin
        .query_one_raw({
            let query = Query::select()
                .expr_as(
                    QueryExpr::expr(
                        Query::select()
                            .expr(QueryExpr::expr(QueryFunc::count(
                                sea_orm::sea_query::Expr::col(sea_orm::sea_query::Asterisk),
                            )))
                            .from("versions")
                            .and_where(
                                QueryExpr::col("household_id")
                                    .eq(QueryExpr::val(fixture_household_id))
                                    .and(
                                        QueryExpr::col("item_type")
                                            .eq(QueryExpr::val("HealthEvent")),
                                    )
                                    .and(QueryExpr::col("item_id").eq(QueryExpr::val(id))),
                            )
                            .to_owned(),
                    ),
                    "audits",
                )
                .expr_as(
                    QueryExpr::expr(
                        Query::select()
                            .expr(QueryExpr::expr(QueryFunc::count(
                                sea_orm::sea_query::Expr::col(sea_orm::sea_query::Asterisk),
                            )))
                            .from("api_change_events")
                            .and_where(
                                QueryExpr::col("household_id")
                                    .eq(QueryExpr::val(fixture_household_id))
                                    .and(
                                        QueryExpr::col("record_type")
                                            .eq(QueryExpr::val("HealthEvent")),
                                    )
                                    .and(QueryExpr::col("record_id").eq(QueryExpr::val(id))),
                            )
                            .to_owned(),
                    ),
                    "changes",
                )
                .to_owned();
            app.fixture.admin.get_database_backend().build(&query)
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.try_get::<i64>("", "audits").unwrap(), 1);
    assert_eq!(row.try_get::<i64>("", "changes").unwrap(), 1);
    app.close().await;
}

#[tokio::test]
async fn med2_cross_person_cross_household_and_non_prn_take_link_rejected() {
    use med_tracker::models::_entities::{
        medication_dose_occurrences, person_medications, schedules,
    };
    let app = Application::new().await;
    let household_id = app.fixture.household.id;
    let adult_id = app.fixture.adult.id;
    let minor_id = app.fixture.minor.id;
    let medication_id = app.fixture.medication.id;
    let token = app.token().await;
    let now = chrono::Utc::now().naive_utc();

    // 1. Routine assignment + completed take for adult
    let routine_assign_med = app
        .fixture
        .scenario
        .medication(
            "Adult Routine Assignment",
            sea_orm::prelude::Decimal::new(20, 0),
        )
        .await;
    let routine_assignment = person_medications::ActiveModel {
        household_id: Set(household_id),
        person_id: Set(adult_id),
        medication_id: Set(routine_assign_med.id),
        administration_kind: Set(0),
        position: Set(1),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let routine_take = medication_takes::ActiveModel {
        household_id: Set(household_id),
        person_medication_id: Set(Some(routine_assignment.id)),
        taken_from_medication_id: Set(Some(routine_assign_med.id)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(now)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();

    // 2. Routine schedule + completed take + unresolved dose occurrence for adult
    let routine_schedule = schedules::ActiveModel {
        household_id: Set(household_id),
        person_id: Set(adult_id),
        medication_id: Set(medication_id),
        schedule_type: Set(0),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let routine_schedule_take = medication_takes::ActiveModel {
        household_id: Set(household_id),
        schedule_id: Set(Some(routine_schedule.id)),
        taken_from_medication_id: Set(Some(medication_id)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(now)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let unresolved_occurrence = medication_dose_occurrences::ActiveModel {
        household_id: Set(household_id),
        schedule_id: Set(Some(routine_schedule.id)),
        window_starts_on: Set(now.date()),
        window_ends_on: Set(Some(now.date())),
        position: Set(1),
        outcome: Set("open".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();

    // 3. As-needed assignment + completed take for MINOR
    let minor_prn = person_medications::ActiveModel {
        household_id: Set(household_id),
        person_id: Set(minor_id),
        medication_id: Set(medication_id),
        administration_kind: Set(1),
        position: Set(1),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let minor_prn_take = medication_takes::ActiveModel {
        household_id: Set(household_id),
        person_medication_id: Set(Some(minor_prn.id)),
        taken_from_medication_id: Set(Some(medication_id)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(now)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();

    // 4. Foreign household PRN take
    let foreign = app.fixture.foreign_household().await;
    let foreign_med = foreign
        .medication("Foreign PRN", sea_orm::prelude::Decimal::new(10, 0))
        .await;
    let foreign_prn = foreign.personal_assignment(foreign_med.id, 1).await;
    let foreign_prn_take = medication_takes::ActiveModel {
        household_id: Set(foreign.household.id),
        person_medication_id: Set(Some(foreign_prn.id)),
        taken_from_medication_id: Set(Some(foreign_med.id)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(now)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();

    // 5. Uncompleted PRN take for adult (taken_at = None)
    let prn_med = app
        .fixture
        .scenario
        .medication("Adult PRN Cross", sea_orm::prelude::Decimal::new(20, 0))
        .await;
    let adult_prn = app
        .fixture
        .scenario
        .personal_assignment(prn_med.id, 1)
        .await;
    let uncompleted_prn_take = medication_takes::ActiveModel {
        household_id: Set(household_id),
        person_medication_id: Set(Some(adult_prn.id)),
        taken_from_medication_id: Set(Some(prn_med.id)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();

    let events_url = format!(
        "{}/api/v1/households/{household_id}/health_events",
        app.origin
    );
    let created = app
        .client
        .post(&events_url)
        .bearer_auth(&token)
        .json(&json!({
            "health_event": {
                "person_id": adult_id.to_string(),
                "event_kind": "illness",
                "title": "Synthetic fever episode",
                "started_on": "2026-10-01"
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status().as_u16(), 201);
    let created_body: Value = created.json().await.unwrap();
    let event_id = created_body["data"]["id"].as_i64().unwrap();

    let dose_links_url = format!("{events_url}/{event_id}/dose_links");
    let eligible = medication_takes::ActiveModel {
        id: Default::default(),
        portable_id: Default::default(),
        taken_at: Set(Some(now)),
        ..uncompleted_prn_take.clone().into_active_model()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let cookie = platform::sign_in(&app, app.fixture.account.id, &app.fixture.account.email).await;
    for anchor in [foreign_prn_take.id, minor_prn_take.id, routine_take.id] {
        let path = format!(
            "/households/{}/people/{adult_id}/health_events/{event_id}?before_dose={anchor}",
            app.fixture.household.slug
        );
        let (_, html) = platform::form_page(&app, &cookie, &path).await;
        let picker = html
            .split_once("name=\"medication_take_id\"")
            .unwrap()
            .1
            .split_once("</select>")
            .unwrap()
            .0;
        assert!(picker.contains(&format!("value=\"{}\"", eligible.id)));
        assert_eq!(picker.matches("<option").count(), 1);
        assert!(!html.contains("Foreign PRN"));
    }
    for (label, take_id, expected_statuses) in [
        ("cross_person_prn_take", minor_prn_take.id, vec![404, 422]),
        (
            "foreign_household_prn_take",
            foreign_prn_take.id,
            vec![404, 422],
        ),
        ("routine_assignment_take", routine_take.id, vec![422]),
        ("routine_schedule_take", routine_schedule_take.id, vec![422]),
        ("uncompleted_prn_take", uncompleted_prn_take.id, vec![422]),
        (
            "unresolved_occurrence_id",
            unresolved_occurrence.id + 900_000,
            vec![404, 422],
        ),
    ] {
        let resp = app
            .client
            .post(&dose_links_url)
            .bearer_auth(&token)
            .json(&json!({"health_event_dose_link": {"medication_take_id": take_id.to_string()}}))
            .send()
            .await
            .unwrap();
        let status = resp.status().as_u16();
        assert!(
            expected_statuses.contains(&status),
            "{label} returned {status}, expected one of {expected_statuses:?}"
        );
    }

    // Also reject creating an episode directly with ineligible medication_take_ids
    let bad_create = app
        .client
        .post(&events_url)
        .bearer_auth(&token)
        .json(&json!({
            "health_event": {
                "person_id": adult_id.to_string(),
                "event_kind": "illness",
                "title": "Synthetic episode with routine take",
                "started_on": "2026-10-01",
                "medication_take_ids": [routine_take.id.to_string()]
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_create.status().as_u16(), 422);

    let link_count: i64 = app
        .fixture
        .admin
        .query_one_raw(
            app.fixture.admin.get_database_backend().build(
                &Query::select()
                    .expr_as(QueryExpr::col("id").count(), "count")
                    .from("health_event_dose_links")
                    .and_where(QueryExpr::col("household_id").eq(household_id))
                    .to_owned(),
            ),
        )
        .await
        .unwrap()
        .unwrap()
        .try_get("", "count")
        .unwrap();
    assert_eq!(link_count, 0);

    foreign.close().await;
    app.close().await;
}

#[tokio::test]
async fn med2_person_switch_race_and_stale_etag_rejected() {
    let app = Application::new().await;
    let household_id = app.fixture.household.id;
    let adult_id = app.fixture.adult.id;
    let token = app.token().await;
    let now = chrono::Utc::now().naive_utc();
    let base = format!("{}/api/v1/households/{household_id}", app.origin);

    // Create a minor ward via POST /people with initial_guardian_declaration so adult has Manage authority on minor_id
    let ward_resp = app
        .client
        .post(format!("{base}/people"))
        .bearer_auth(&token)
        .json(&json!({
            "person": {
                "name": "Synthetic switch ward",
                "date_of_birth": "2020-01-01",
                "person_type": "minor",
                "has_capacity": false,
                "initial_guardian_declaration": true
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(ward_resp.status().as_u16(), 201);
    let minor_id = ward_resp.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    let prn_med = app
        .fixture
        .scenario
        .medication("Adult PRN Switch", sea_orm::prelude::Decimal::new(20, 0))
        .await;
    let adult_prn = app
        .fixture
        .scenario
        .personal_assignment(prn_med.id, 1)
        .await;
    let prn_take = medication_takes::ActiveModel {
        household_id: Set(household_id),
        person_medication_id: Set(Some(adult_prn.id)),
        taken_from_medication_id: Set(Some(prn_med.id)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(now)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();

    let base = format!("{}/api/v1/households/{household_id}", app.origin);
    let cond_resp = app
        .client
        .post(format!("{base}/conditions"))
        .bearer_auth(&token)
        .json(&json!({
            "condition": {
                "person_id": adult_id.to_string(),
                "title": "Seasonal asthma",
                "activity_status": "active",
                "certainty": "confirmed",
                "provenance": "clinician_documented"
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(cond_resp.status().as_u16(), 201);
    let condition_id = cond_resp.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    let prev_resp = app
        .client
        .post(format!("{base}/health_events"))
        .bearer_auth(&token)
        .json(&json!({
            "health_event": {
                "person_id": adult_id.to_string(),
                "event_kind": "illness",
                "title": "Earlier episode",
                "started_on": "2026-09-01"
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(prev_resp.status().as_u16(), 201);
    let prev_id = prev_resp.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    let ev_resp = app
        .client
        .post(format!("{base}/health_events"))
        .bearer_auth(&token)
        .json(&json!({
            "health_event": {
                "person_id": adult_id.to_string(),
                "event_kind": "illness",
                "title": "Current episode",
                "started_on": "2026-10-01"
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(ev_resp.status().as_u16(), 201);
    let initial_etag = ev_resp.headers()["etag"].to_str().unwrap().to_owned();
    let event_id = ev_resp.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    // Adding an entry rotates the parent episode ETag
    let entry_resp = app
        .client
        .post(format!("{base}/health_events/{event_id}/entries"))
        .bearer_auth(&token)
        .json(&json!({
            "health_event_entry": {
                "entry_kind": "note",
                "occurred_on": "2026-10-02",
                "body": "Morning check-in"
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(entry_resp.status().as_u16(), 201);
    let entry_etag = entry_resp.headers()["etag"].to_str().unwrap().to_owned();
    let entry_id = entry_resp.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    let rotated_read = app
        .client
        .get(format!("{base}/health_events/{event_id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(rotated_read.status().as_u16(), 200);
    let rotated_etag = rotated_read.headers()["etag"].to_str().unwrap().to_owned();
    assert_ne!(rotated_etag, initial_etag);

    // Link condition, relation, dose
    let cond_link = app
        .client
        .post(format!("{base}/health_events/{event_id}/conditions"))
        .bearer_auth(&token)
        .json(&json!({"health_event_condition": {"condition_id": condition_id.to_string()}}))
        .send()
        .await
        .unwrap();
    assert_eq!(cond_link.status().as_u16(), 201);

    let rel_link = app
        .client
        .post(format!("{base}/health_events/{event_id}/relations"))
        .bearer_auth(&token)
        .json(&json!({"health_event_relation": {"related_health_event_id": prev_id.to_string(), "relation_kind": "previous_episode"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(rel_link.status().as_u16(), 201);

    let dose_link = app
        .client
        .post(format!("{base}/health_events/{event_id}/dose_links"))
        .bearer_auth(&token)
        .json(&json!({"health_event_dose_link": {"medication_take_id": prn_take.id.to_string()}}))
        .send()
        .await
        .unwrap();
    assert_eq!(dose_link.status().as_u16(), 201);
    let dose_link_id = dose_link.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    let current_read = app
        .client
        .get(format!("{base}/health_events/{event_id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let current_etag = current_read.headers()["etag"].to_str().unwrap().to_owned();

    // PATCH person_id rejected (422) when child rows exist
    let person_switch = app
        .client
        .patch(format!("{base}/health_events/{event_id}"))
        .bearer_auth(&token)
        .header("if-match", &current_etag)
        .json(&json!({"health_event": {"person_id": minor_id.to_string()}}))
        .send()
        .await
        .unwrap();
    assert_eq!(person_switch.status().as_u16(), 422);

    // Missing If-Match (428) and stale If-Match (409 sync_conflict) across child & close endpoints
    let stale_etag = "\"stale-etag\"";
    let checks = vec![
        (
            "POST",
            format!("{base}/health_events/{event_id}/close"),
            Some(json!({"health_event": {"ended_on": "2026-10-03"}})),
        ),
        (
            "PATCH",
            format!("{base}/health_events/{event_id}/entries/{entry_id}"),
            Some(json!({"health_event_entry": {"body": "Edited"}})),
        ),
        (
            "DELETE",
            format!("{base}/health_events/{event_id}/entries/{entry_id}"),
            None,
        ),
        (
            "DELETE",
            format!("{base}/health_events/{event_id}/dose_links/{dose_link_id}"),
            None,
        ),
        (
            "DELETE",
            format!("{base}/health_events/{event_id}/conditions/{condition_id}"),
            None,
        ),
        (
            "DELETE",
            format!("{base}/health_events/{event_id}/relations/{prev_id}"),
            None,
        ),
    ];
    for (method, url, body) in checks {
        for (hdr, expected) in [(None, 428), (Some(stale_etag), 409)] {
            let mut req = match method {
                "POST" => app.client.post(&url),
                "PATCH" => app.client.patch(&url),
                "DELETE" => app.client.delete(&url),
                _ => unreachable!(),
            }
            .bearer_auth(&token);
            if let Some(val) = hdr {
                req = req.header("if-match", val);
            }
            if let Some(ref b) = body {
                req = req.json(b);
            }
            let resp = req.send().await.unwrap();
            assert_eq!(resp.status().as_u16(), expected, "{method} {url} {hdr:?}");
            if expected == 409 {
                let err: Value = resp.json().await.unwrap();
                assert_eq!(err["error"]["code"], "sync_conflict");
            }
        }
    }
    let _ = entry_etag;
    app.close().await;
}

#[tokio::test]
async fn med2_record_vs_manage_authority_matrix_and_audit_versions() {
    use med_tracker::models::_entities::{audit_ledger_entries, person_medications, versions};
    let app = Application::new().await;
    let household_id = app.fixture.household.id;
    let adult_id = app.fixture.adult.id;
    let minor_id = app.fixture.minor.id;
    let medication_id = app.fixture.medication.id;
    let now = chrono::Utc::now().naive_utc();

    // Household owner WITHOUT guardian declaration has only View + Record for Minor, NOT Manage!
    let mut membership = app.fixture.membership.clone().into_active_model();
    membership.role = Set("owner".into());
    membership.update(&app.fixture.admin).await.unwrap();
    let owner_token = app.token().await;

    // Seed PRN take for minor and an existing condition + prior episode for minor (via adult/admin)
    let minor_prn = person_medications::ActiveModel {
        household_id: Set(household_id),
        person_id: Set(minor_id),
        medication_id: Set(medication_id),
        administration_kind: Set(1),
        position: Set(1),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let minor_prn_take = medication_takes::ActiveModel {
        household_id: Set(household_id),
        person_medication_id: Set(Some(minor_prn.id)),
        taken_from_medication_id: Set(Some(medication_id)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(now)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();

    let base = format!("{}/api/v1/households/{household_id}", app.origin);

    // Record user (owner without guardian declaration) CAN create Minor episode, append entry, link PRN take
    let create_ev = app
        .client
        .post(format!("{base}/health_events"))
        .bearer_auth(&owner_token)
        .json(&json!({
            "health_event": {
                "person_id": minor_id.to_string(),
                "event_kind": "illness",
                "title": "Minor earache",
                "started_on": "2026-10-01"
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(create_ev.status().as_u16(), 201);
    let ev_etag = create_ev.headers()["etag"].to_str().unwrap().to_owned();
    let event_id = create_ev.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    let create_entry = app
        .client
        .post(format!("{base}/health_events/{event_id}/entries"))
        .bearer_auth(&owner_token)
        .json(&json!({
            "health_event_entry": {
                "entry_kind": "observation",
                "occurred_on": "2026-10-01",
                "occurred_time": "09:15",
                "measurement_kind": "temperature",
                "measurement_value": "38.2",
                "measurement_unit": "C",
                "measurement_source": "manual"
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(create_entry.status().as_u16(), 201);
    let entry_etag = create_entry.headers()["etag"].to_str().unwrap().to_owned();
    let entry_id = create_entry.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    let link_dose = app
        .client
        .post(format!("{base}/health_events/{event_id}/dose_links"))
        .bearer_auth(&owner_token)
        .json(&json!({"health_event_dose_link": {"medication_take_id": minor_prn_take.id.to_string()}}))
        .send()
        .await
        .unwrap();
    assert_eq!(link_dose.status().as_u16(), 201);
    let dose_link_id = link_dose.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    // Record user MUST get 403 on Manage-only actions for Minor
    for (method, url, etag, body) in [
        (
            "PATCH",
            format!("{base}/health_events/{event_id}"),
            Some(ev_etag.as_str()),
            Some(json!({"health_event": {"title": "Edited"}})),
        ),
        (
            "POST",
            format!("{base}/health_events/{event_id}/close"),
            Some(ev_etag.as_str()),
            Some(json!({"health_event": {"ended_on": "2026-10-02"}})),
        ),
        (
            "PATCH",
            format!("{base}/health_events/{event_id}/entries/{entry_id}"),
            Some(entry_etag.as_str()),
            Some(json!({"health_event_entry": {"body": "Edited"}})),
        ),
        (
            "DELETE",
            format!("{base}/health_events/{event_id}/entries/{entry_id}"),
            Some(entry_etag.as_str()),
            None,
        ),
        (
            "DELETE",
            format!("{base}/health_events/{event_id}/dose_links/{dose_link_id}"),
            Some(ev_etag.as_str()),
            None,
        ),
        (
            "POST",
            format!("{base}/conditions"),
            None,
            Some(
                json!({"condition": {"person_id": minor_id.to_string(), "title": "Asthma", "activity_status": "active", "certainty": "suspected", "provenance": "carer_reported"}}),
            ),
        ),
    ] {
        let mut req = match method {
            "PATCH" => app.client.patch(&url),
            "POST" => app.client.post(&url),
            "DELETE" => app.client.delete(&url),
            _ => unreachable!(),
        }
        .bearer_auth(&owner_token);
        if let Some(tag) = etag {
            req = req.header("if-match", tag);
        }
        if let Some(b) = body {
            req = req.json(&b);
        }
        let resp = req.send().await.unwrap();
        assert_eq!(resp.status().as_u16(), 403, "{method} {url}");
    }

    // Adult self-manage succeeds for Condition CRUD + episode PATCH/close/entry edit + produces versions & audit_ledger_entries
    let cond = app
        .client
        .post(format!("{base}/conditions"))
        .bearer_auth(&owner_token)
        .json(&json!({
            "condition": {
                "person_id": adult_id.to_string(),
                "title": "Migraine",
                "activity_status": "active",
                "certainty": "confirmed",
                "provenance": "patient_reported"
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(cond.status().as_u16(), 201);
    let cond_etag = cond.headers()["etag"].to_str().unwrap().to_owned();
    let cond_id = cond.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    let cond_patch = app
        .client
        .patch(format!("{base}/conditions/{cond_id}"))
        .bearer_auth(&owner_token)
        .header("if-match", &cond_etag)
        .json(&json!({"condition": {"activity_status": "in_remission"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(cond_patch.status().as_u16(), 200);

    let version_rows = versions::Entity::find()
        .filter(versions::Column::HouseholdId.eq(household_id))
        .filter(versions::Column::ItemType.eq("Condition"))
        .filter(versions::Column::ItemId.eq(cond_id))
        .all(&app.fixture.admin)
        .await
        .unwrap();
    assert_eq!(version_rows.len(), 2);
    let version_ids: Vec<i64> = version_rows.iter().map(|v| v.id).collect();
    let ledger_count = audit_ledger_entries::Entity::find()
        .filter(audit_ledger_entries::Column::SourceTable.eq("versions"))
        .filter(audit_ledger_entries::Column::SourceId.is_in(version_ids))
        .count(&app.fixture.admin)
        .await
        .unwrap();
    assert_eq!(ledger_count, 2);

    app.close().await;
}

#[tokio::test]
async fn med2_close_episode_preserves_linked_takes_stock_and_conditions() {
    let app = Application::new().await;
    let household_id = app.fixture.household.id;
    let adult_id = app.fixture.adult.id;
    let token = app.token().await;
    let now = chrono::Utc::now().naive_utc();

    let prn_med = app
        .fixture
        .scenario
        .medication("Adult PRN Close", sea_orm::prelude::Decimal::new(20, 0))
        .await;
    let medication_id = prn_med.id;
    let adult_prn = app
        .fixture
        .scenario
        .personal_assignment(medication_id, 1)
        .await;
    let prn_take = medication_takes::ActiveModel {
        household_id: Set(household_id),
        person_medication_id: Set(Some(adult_prn.id)),
        taken_from_medication_id: Set(Some(medication_id)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(2, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some("2026-09-28T10:00:00".parse().unwrap())),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let second = medication_takes::ActiveModel {
        id: Default::default(),
        portable_id: Default::default(),
        taken_at: Set(Some("2026-10-03T10:00:00".parse().unwrap())),
        ..prn_take.clone().into_active_model()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let supply_before = medications::Entity::find_by_id(medication_id)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap()
        .current_supply;

    let base = format!("{}/api/v1/households/{household_id}", app.origin);
    let cond = app
        .client
        .post(format!("{base}/conditions"))
        .bearer_auth(&token)
        .json(&json!({
            "condition": {
                "person_id": adult_id.to_string(),
                "title": "Asthma",
                "activity_status": "active",
                "certainty": "confirmed",
                "provenance": "clinician_documented"
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(cond.status().as_u16(), 201);
    let condition_id = cond.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    let ev = app
        .client
        .post(format!("{base}/health_events"))
        .bearer_auth(&token)
        .json(&json!({
            "health_event": {
                "person_id": adult_id.to_string(),
                "event_kind": "illness",
                "title": "Wheeze flare",
                "started_on": "2026-10-01",
                "condition_ids": [condition_id.to_string()],
                "medication_take_ids": [prn_take.id.to_string(), second.id.to_string()]
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(ev.status().as_u16(), 201);
    let ev_etag = ev.headers()["etag"].to_str().unwrap().to_owned();
    let ev_body: Value = ev.json().await.unwrap();
    let event_id = ev_body["data"]["id"].as_i64().unwrap();
    let ev_body = app
        .client
        .get(format!(
            "{base}/health_events/{event_id}?include_details=true"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let links = ev_body["data"]["dose_links"].as_array().unwrap();
    assert_eq!(links.len(), 2);
    let dose_link_id = links
        .iter()
        .find(|link| link["medication_take_id"] == prn_take.id)
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let other = app
        .client
        .post(format!("{base}/health_events"))
        .bearer_auth(&token)
        .json(&json!({"health_event": {
            "person_id": adult_id.to_string(), "event_kind":"illness",
            "title":"Earlier episode", "started_on":"2026-09-27",
            "medication_take_ids":[prn_take.id.to_string()]
        }}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let other_id = other["data"]["id"].as_i64().unwrap();

    let closed = app
        .client
        .post(format!("{base}/health_events/{event_id}/close"))
        .bearer_auth(&token)
        .header("if-match", &ev_etag)
        .json(&json!({"health_event": {"ended_on": "2026-10-05", "ended_time": "18:30"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(closed.status().as_u16(), 200);
    let closed_etag = closed.headers()["etag"].to_str().unwrap().to_owned();
    let closed_body: Value = closed.json().await.unwrap();
    assert_eq!(closed_body["data"]["ended_on"], "2026-10-05");
    assert_eq!(closed_body["data"]["ended_time"], "18:30:00");
    assert_eq!(closed_body["data"]["ongoing"], false);
    assert_eq!(
        closed_body["data"]["conditions"].as_array().unwrap().len(),
        1
    );

    let cond_after = app
        .client
        .get(format!("{base}/conditions/{condition_id}"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(cond_after["data"]["activity_status"], "active");
    assert_eq!(cond_after["data"]["ended_on"], Value::Null);

    // Unlink dose -> take & stock remain untouched
    let unlinked = app
        .client
        .delete(format!(
            "{base}/health_events/{event_id}/dose_links/{dose_link_id}"
        ))
        .bearer_auth(&token)
        .header("if-match", &closed_etag)
        .send()
        .await
        .unwrap();
    assert_eq!(unlinked.status().as_u16(), 200);

    for (episode, take) in [(event_id, second), (other_id, prn_take)] {
        let detail = app
            .client
            .get(format!(
                "{base}/health_events/{episode}?include_details=true"
            ))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        let links = detail["data"]["dose_links"].as_array().unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0]["medication_take_id"], take.id);
        assert_eq!(
            medication_takes::Entity::find_by_id(take.id)
                .one(&app.fixture.admin)
                .await
                .unwrap()
                .unwrap(),
            take
        );
    }
    assert_eq!(
        medications::Entity::find_by_id(medication_id)
            .one(&app.fixture.admin)
            .await
            .unwrap()
            .unwrap()
            .current_supply,
        supply_before
    );
    app.close().await;
}

#[tokio::test]
async fn med2_legacy_date_only_no_invented_times_and_same_day_ordering() {
    let app = Application::new().await;
    let household_id = app.fixture.household.id;
    let adult_id = app.fixture.adult.id;
    let token = app.token().await;
    let base = format!("{}/api/v1/households/{household_id}", app.origin);

    // Date-only event
    let ev = app
        .client
        .post(format!("{base}/health_events"))
        .bearer_auth(&token)
        .json(&json!({
            "health_event": {
                "person_id": adult_id.to_string(),
                "event_kind": "illness",
                "title": "Date-only episode",
                "started_on": "2026-10-02"
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(ev.status().as_u16(), 201);
    let ev_body: Value = ev.json().await.unwrap();
    let event_id = ev_body["data"]["id"].as_i64().unwrap();
    let detailed = app
        .client
        .get(format!(
            "{base}/health_events/{event_id}?include_details=true"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(detailed["data"].get("started_time"), Some(&Value::Null));
    assert_eq!(detailed["data"].get("ended_time"), Some(&Value::Null));

    // Mixed same-day entries: 09:15 observation, untimed note, 19:30 care_contact, 00:00 observation
    for payload in [
        json!({"health_event_entry": {"entry_kind": "observation", "occurred_on": "2026-10-02", "occurred_time": "09:15", "measurement_kind": "temperature", "measurement_value": "38.1", "measurement_unit": "C", "measurement_source": "manual"}}),
        json!({"health_event_entry": {"entry_kind": "note", "occurred_on": "2026-10-02", "body": "Untimed note"}}),
        json!({"health_event_entry": {"entry_kind": "care_contact", "occurred_on": "2026-10-02", "occurred_time": "19:30", "contact_kind": "gp_visit", "clinician_name": "Dr Khan", "practice_name": "Bay Medical Centre"}}),
        json!({"health_event_entry": {"entry_kind": "observation", "occurred_on": "2026-10-02", "occurred_time": "00:00", "measurement_kind": "temperature", "measurement_value": "37.4", "measurement_unit": "C", "measurement_source": "manual"}}),
    ] {
        let resp = app
            .client
            .post(format!("{base}/health_events/{event_id}/entries"))
            .bearer_auth(&token)
            .json(&payload)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status().as_u16(), 201);
    }

    let entries = app
        .client
        .get(format!("{base}/health_events/{event_id}/entries"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let times: Vec<Value> = entries["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["occurred_time"].clone())
        .collect();
    assert_eq!(
        times,
        vec![
            Value::Null,
            json!("19:30:00"),
            json!("09:15:00"),
            json!("00:00:00")
        ]
    );

    let report = app
        .client
        .get(format!(
            "{base}/reports/health_history?person_id={adult_id}&start_date=2026-10-01&end_date=2026-10-05"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let gp_event = &report["data"]["chronology"][0];
    assert_eq!(gp_event["started_time"], Value::Null);
    assert_eq!(gp_event["ended_time"], Value::Null);
    let gp_times: Vec<Value> = gp_event["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["occurred_time"].clone())
        .collect();
    assert_eq!(
        gp_times,
        vec![
            Value::Null,
            json!("00:00:00"),
            json!("09:15:00"),
            json!("19:30:00")
        ]
    );

    app.close().await;
}

fn med2_ai_gated_server(
    gate: Option<(
        tokio::sync::oneshot::Sender<()>,
        std::sync::mpsc::Receiver<()>,
    )>,
    entry_id: i64,
    dose_link_id: i64,
) -> (u16, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = count.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let mut gate = gate;
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            use std::io::{BufRead as _, Read as _};
            observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(4)))
                .unwrap();
            let mut reader = std::io::BufReader::new(&stream);
            let mut length = None;
            for line in reader.by_ref().lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                if let Some((key, value)) = line.split_once(':')
                    && key.eq_ignore_ascii_case("content-length")
                {
                    length = Some(value.trim().parse::<usize>().unwrap());
                }
            }
            let mut buffer = vec![0; length.unwrap()];
            reader.read_exact(&mut buffer).unwrap();
            let request = String::from_utf8(buffer).unwrap();
            assert!(!request.contains("medication_take_portable_id"));
            assert!(!request.contains("clinician_name"));
            if let Some((entered, release)) = gate.take() {
                let _ = entered.send(());
                let _ = release.recv_timeout(std::time::Duration::from_secs(4));
            }
            let summary_json = json!({
                "summary_text": "Factual timeline summary: fever logged on 2026-10-01 with one linked as-needed dose.",
                "source_entry_ids": [entry_id, 999_999],
                "source_dose_link_ids": [dose_link_id, 999_998]
            });
            let body =
                json!({"choices":[{"message":{"content": summary_json.to_string()}}]}).to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
        }
    });
    (port, count)
}

#[tokio::test]
async fn med2_ai_summary_adr0021_zero_send_and_withdrawal_lock() {
    // Part A: feature disabled -> 404, 0 outbound calls
    let (off_port, off_count) = med2_ai_gated_server(None, 1, 1);
    let app_off = Application::new_configured(
        Some("synthetic-dose-occurrence-signing-key"),
        move |settings| {
            settings["ai_health_summaries"] = json!({"enabled": false});
            settings["ai_medication_help"] = json!({
                "enabled": false,
                "provider": "openai",
                "api_key": "synthetic-ai-key",
                "model": "gpt-4o",
                "api_base_url": format!("http://127.0.0.1:{off_port}/v1/")
            });
        },
    )
    .await;
    let mut hh = app_off.fixture.household.clone().into_active_model();
    hh.subscription_plan = Set("family_plus".into());
    hh.ai_suggestions_enabled = Set(true);
    hh.update(&app_off.fixture.admin).await.unwrap();
    let off_token = app_off.token().await;
    let off_ev = app_off
        .client
        .post(format!("{}/api/v1/households/{}/health_events", app_off.origin, app_off.fixture.household.id))
        .bearer_auth(&off_token)
        .json(&json!({"health_event": {"person_id": app_off.fixture.adult.id.to_string(), "event_kind": "illness", "title": "Cold", "started_on": "2026-10-01"}}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let off_id = off_ev["data"]["id"].as_i64().unwrap();
    assert_eq!(
        app_off
            .client
            .post(format!(
                "{}/api/v1/households/{}/health_events/{off_id}/ai_summary",
                app_off.origin, app_off.fixture.household.id
            ))
            .bearer_auth(&off_token)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        404
    );
    assert_eq!(
        app_off
            .client
            .get(format!(
                "{}/api/v1/households/{}/health_events/{off_id}/ai_summary",
                app_off.origin, app_off.fixture.household.id
            ))
            .bearer_auth(&off_token)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        404
    );
    assert_eq!(off_count.load(std::sync::atomic::Ordering::SeqCst), 0);
    app_off.close().await;

    // Part B: enabled + family_plus + consent, plus hallucinated ID stripping & mid-flight withdrawal race

    let app = Application::new_configured(
        Some("synthetic-dose-occurrence-signing-key"),
        move |settings| {
            settings["ai_health_summaries"] = json!({"enabled": true});
            settings["ai_medication_help"] = json!({
                "enabled": false,
                "provider": "openai",
                "api_key": "synthetic-ai-key",
                "model": "gpt-4o",
                "api_base_url": "http://127.0.0.1:9/v1/"
            });
        },
    )
    .await;
    let household_id = app.fixture.household.id;
    let adult_id = app.fixture.adult.id;
    let token = app.token().await;
    let now = chrono::Utc::now().naive_utc();

    let prn_med = app
        .fixture
        .scenario
        .medication("Adult PRN AI", sea_orm::prelude::Decimal::new(20, 0))
        .await;
    let adult_prn = app
        .fixture
        .scenario
        .personal_assignment(prn_med.id, 1)
        .await;
    let prn_take = medication_takes::ActiveModel {
        household_id: Set(household_id),
        person_medication_id: Set(Some(adult_prn.id)),
        taken_from_medication_id: Set(Some(prn_med.id)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(now)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();

    let base = format!("{}/api/v1/households/{household_id}", app.origin);
    let ev = app
        .client
        .post(format!("{base}/health_events"))
        .bearer_auth(&token)
        .json(&json!({"health_event": {"person_id": adult_id.to_string(), "event_kind": "illness", "title": "Fever", "started_on": "2026-10-01", "medication_take_ids": [prn_take.id.to_string()]}}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let event_id = ev["data"]["id"].as_i64().unwrap();
    let ev = app
        .client
        .get(format!(
            "{base}/health_events/{event_id}?include_details=true"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let dose_link_id = ev["data"]["dose_links"][0]["id"].as_i64().unwrap();
    let entry = app
        .client
        .post(format!("{base}/health_events/{event_id}/entries"))
        .bearer_auth(&token)
        .json(&json!({"health_event_entry": {"entry_kind": "note", "occurred_on": "2026-10-01", "body": "Fever started"}}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let entry_id = entry["data"]["id"].as_i64().unwrap();

    // Unpaid plan -> 404
    assert_eq!(
        app.client
            .post(format!("{base}/health_events/{event_id}/ai_summary"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        404
    );

    // Upgrade to family_plus, consent still false -> 404
    let mut hh = app.fixture.household.clone().into_active_model();
    hh.subscription_plan = Set("family_plus".into());
    hh.ai_suggestions_enabled = Set(false);
    hh.update(&app.fixture.admin).await.unwrap();
    assert_eq!(
        app.client
            .post(format!("{base}/health_events/{event_id}/ai_summary"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        404
    );

    // Enable consent and start mock server on a fresh port configured in app_settings
    let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let (live_port, live_count) =
        med2_ai_gated_server(Some((entered_tx, release_rx)), entry_id, dose_link_id);
    let mut hh = app.fixture.household.clone().into_active_model();
    hh.subscription_plan = Set("family_plus".into());
    hh.ai_suggestions_enabled = Set(true);
    hh.update(&app.fixture.admin).await.unwrap();

    // Also test a non-gated run first with a second server
    let (ok_port, ok_count) = med2_ai_gated_server(None, entry_id, dose_link_id);
    let ok_app = Application::new_configured(
        Some("synthetic-dose-occurrence-signing-key"),
        move |settings| {
            settings["ai_health_summaries"] = json!({"enabled": true});
            settings["ai_medication_help"] = json!({
                "enabled": false,
                "provider": "openai",
                "api_key": "synthetic-ai-key",
                "model": "gpt-4o",
                "api_base_url": format!("http://127.0.0.1:{ok_port}/v1/")
            });
        },
    )
    .await;
    let mut ok_hh = ok_app.fixture.household.clone().into_active_model();
    ok_hh.subscription_plan = Set("family_plus".into());
    ok_hh.ai_suggestions_enabled = Set(true);
    ok_hh.update(&ok_app.fixture.admin).await.unwrap();
    let ok_token = ok_app.token().await;
    let ok_base = format!(
        "{}/api/v1/households/{}",
        ok_app.origin, ok_app.fixture.household.id
    );
    let ok_med = ok_app
        .fixture
        .scenario
        .medication("OK PRN AI", sea_orm::prelude::Decimal::new(20, 0))
        .await;
    let ok_prn = ok_app
        .fixture
        .scenario
        .personal_assignment(ok_med.id, 1)
        .await;
    let ok_take = medication_takes::ActiveModel {
        household_id: Set(ok_app.fixture.household.id),
        person_medication_id: Set(Some(ok_prn.id)),
        taken_from_medication_id: Set(Some(ok_med.id)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(now)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&ok_app.fixture.admin)
    .await
    .unwrap();
    let ok_ev = ok_app
        .client
        .post(format!("{ok_base}/health_events"))
        .bearer_auth(&ok_token)
        .json(&json!({"health_event": {"person_id": ok_app.fixture.adult.id.to_string(), "event_kind": "illness", "title": "Fever", "started_on": "2026-10-01", "medication_take_ids": [ok_take.id.to_string()]}}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let ok_event_id = ok_ev["data"]["id"].as_i64().unwrap();
    let ok_ev = ok_app
        .client
        .get(format!(
            "{ok_base}/health_events/{ok_event_id}?include_details=true"
        ))
        .bearer_auth(&ok_token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let ok_dose_link_id = ok_ev["data"]["dose_links"][0]["id"].as_i64().unwrap();
    let created_entry = ok_app
        .client
        .post(format!("{ok_base}/health_events/{ok_event_id}/entries"))
        .bearer_auth(&ok_token)
        .json(&json!({"health_event_entry": {"entry_kind": "note", "occurred_on": "2026-10-01", "body": "Fever started"}}))
        .send()
        .await
        .unwrap();
    let entry_etag = created_entry.headers()["etag"].clone();
    let ok_entry_id = created_entry.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    // Ensure the mock server returns ok_entry_id and ok_dose_link_id -> use a dedicated server for ok_app
    let (ok2_port, ok2_count) = med2_ai_gated_server(None, ok_entry_id, ok_dose_link_id);
    let mut ok2_cfg = ok_app.context.config.clone();
    ok2_cfg.settings.as_mut().unwrap()["ai_medication_help"]["api_base_url"] =
        json!(format!("http://127.0.0.1:{ok2_port}/v1/"));
    let ok2_boot = med_tracker::app::App::boot(
        loco_rs::boot::StartMode::ServerOnly,
        &loco_rs::environment::Environment::Test,
        ok2_cfg,
    )
    .await
    .unwrap();
    let ok2_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ok2_origin = format!("http://{}", ok2_listener.local_addr().unwrap());
    let ok2_server = tokio::spawn(async move {
        axum::serve(
            ok2_listener,
            ok2_boot
                .router
                .unwrap()
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap();
    });
    let summary_resp = ok_app
        .client
        .post(format!(
            "{ok2_origin}/api/v1/households/{}/health_events/{ok_event_id}/ai_summary",
            ok_app.fixture.household.id
        ))
        .bearer_auth(&ok_token)
        .send()
        .await
        .unwrap();
    assert_eq!(summary_resp.status().as_u16(), 200);
    let summary_body: Value = summary_resp.json().await.unwrap();
    assert_eq!(summary_body["data"]["is_ai_generated"], true);
    assert_eq!(summary_body["data"]["label"], "AI summary");
    assert_eq!(
        summary_body["data"]["source_entry_ids"],
        json!([ok_entry_id])
    );
    assert_eq!(
        summary_body["data"]["source_dose_link_ids"],
        json!([ok_dose_link_id])
    );
    assert_eq!(ok2_count.load(std::sync::atomic::Ordering::SeqCst), 1);

    let summary_url = format!(
        "{ok2_origin}/api/v1/households/{}/health_events/{ok_event_id}/ai_summary",
        ok_app.fixture.household.id
    );
    let correction = ok_app
        .client
        .patch(format!(
            "{ok_base}/health_events/{ok_event_id}/entries/{ok_entry_id}"
        ))
        .bearer_auth(&ok_token)
        .header("if-match", entry_etag)
        .json(&json!({"health_event_entry":{"body":"Corrected history"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(correction.status().as_u16(), 200);
    let stale = ok_app
        .client
        .get(&summary_url)
        .bearer_auth(&ok_token)
        .send()
        .await
        .unwrap();
    assert_eq!(stale.status().as_u16(), 404);
    let patient = ok_app.fixture.minor.id;
    let other = ok_app.client.post(format!("{ok_base}/health_events")).bearer_auth(&ok_token)
       .json(&json!({"health_event":{"person_id":patient.to_string(),"event_kind":"illness","title":"Cold","started_on":"2026-10-01"}})).send().await.unwrap().json::<Value>().await.unwrap()["data"]["id"].as_i64().unwrap();
    let other_url = format!("{ok_base}/health_events/{other}");
    ok_app.client.post(format!("{other_url}/entries")).bearer_auth(&ok_token)
       .json(&json!({"health_event_entry":{"entry_kind":"note","occurred_on":"2026-10-01","body":"Cold"}})).send().await.unwrap().error_for_status().unwrap();
    use med_tracker::models::_entities::household_memberships as participants;
    use sea_orm::{QuerySelect as _, TransactionTrait as _};
    let revocation = ok_app.fixture.admin.begin().await.unwrap();
    med_tracker::models::_entities::households::Entity::find_by_id(ok_app.fixture.household.id)
        .lock_exclusive()
        .one(&revocation)
        .await
        .unwrap()
        .unwrap();
    participants::Entity::update_many()
        .col_expr(participants::Column::Status, QueryExpr::value("revoked"))
        .col_expr(
            participants::Column::RevokedAt,
            QueryExpr::value(chrono::Utc::now().naive_utc()),
        )
        .col_expr(
            participants::Column::PermissionsVersion,
            QueryExpr::col(participants::Column::PermissionsVersion).add(1),
        )
        .filter(participants::Column::HouseholdId.eq(ok_app.fixture.household.id))
        .filter(participants::Column::PersonId.eq(patient))
        .exec(&revocation)
        .await
        .unwrap();
    let pending = ok_app
        .client
        .post(format!("{other_url}/ai_summary"))
        .bearer_auth(&ok_token);
    let sending = tokio::spawn(async move { pending.send().await.unwrap() });
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    assert!(!sending.is_finished());
    revocation.commit().await.unwrap();
    let denied = sending.await.unwrap();
    assert!(matches!(denied.status().as_u16(), 403 | 404));
    assert_eq!(ok_count.load(std::sync::atomic::Ordering::SeqCst), 0);

    // Mid-flight consent withdrawal lock test
    let mut race_cfg = app.context.config.clone();
    race_cfg.settings.as_mut().unwrap()["ai_medication_help"]["api_base_url"] =
        json!(format!("http://127.0.0.1:{live_port}/v1/"));
    let race_boot = med_tracker::app::App::boot(
        loco_rs::boot::StartMode::ServerOnly,
        &loco_rs::environment::Environment::Test,
        race_cfg,
    )
    .await
    .unwrap();
    let race_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let race_origin = format!("http://{}", race_listener.local_addr().unwrap());
    let race_server = tokio::spawn(async move {
        axum::serve(
            race_listener,
            race_boot
                .router
                .unwrap()
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap();
    });
    let client_a = app.client.clone();
    let req_url = format!(
        "{race_origin}/api/v1/households/{household_id}/health_events/{event_id}/ai_summary"
    );
    let tok_a = token.clone();
    let gen_handle = tokio::spawn(async move {
        client_a
            .post(req_url)
            .bearer_auth(&tok_a)
            .send()
            .await
            .unwrap()
    });
    tokio::time::timeout(std::time::Duration::from_secs(3), entered_rx)
        .await
        .unwrap()
        .unwrap();
    let client_b = app.client.clone();
    let withdraw_url = format!("{race_origin}/api/v1/households/{household_id}/admin/settings");
    let tok_b = token.clone();
    let withdraw_handle = tokio::spawn(async move {
        client_b
            .patch(withdraw_url)
            .bearer_auth(&tok_b)
            .json(&json!({"household": {"ai_suggestions_enabled": false}}))
            .send()
            .await
            .unwrap()
    });
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    assert!(
        !withdraw_handle.is_finished(),
        "settings update must block behind shared lock during outbound call"
    );
    release_tx.send(()).unwrap();
    let gen_res = gen_handle.await.unwrap();
    let withdraw_res = withdraw_handle.await.unwrap();
    assert_eq!(withdraw_res.status().as_u16(), 200);
    // Outbound returned during shared lock; persistence re-check saw consent withdrawn -> 404 or no persisted row!
    let get_after = app
        .client
        .get(format!(
            "{race_origin}/api/v1/households/{household_id}/health_events/{event_id}/ai_summary"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(get_after.status().as_u16(), 404);
    assert_eq!(live_count.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(gen_res.status().as_u16(), 404);
    let persisted = med_tracker::models::_entities::health_event_summaries::Entity::find()
        .filter(
            med_tracker::models::_entities::health_event_summaries::Column::HouseholdId
                .eq(household_id),
        )
        .filter(
            med_tracker::models::_entities::health_event_summaries::Column::HealthEventId
                .eq(event_id),
        )
        .count(&app.fixture.admin)
        .await
        .unwrap();
    assert_eq!(persisted, 0);

    race_server.abort();
    ok2_server.abort();
    ok_app.close().await;
    app.close().await;
}

#[tokio::test]
async fn med2_sync_batches_replay_downgrade_and_snapshot_etag_parity() {
    let app = Application::new().await;
    let household_id = app.fixture.household.id;
    let adult_id = app.fixture.adult.id;
    let token = app.token().await;
    let now = chrono::Utc::now().naive_utc();

    // Create minor ward with real guardian declaration + carer relationship via POST /people
    let ward_resp = app
        .client
        .post(format!(
            "{}/api/v1/households/{household_id}/people",
            app.origin
        ))
        .bearer_auth(&token)
        .json(&json!({
            "person": {
                "name": "Synthetic sync ward",
                "date_of_birth": "2020-01-01",
                "person_type": "minor",
                "has_capacity": false,
                "initial_guardian_declaration": true
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(ward_resp.status().as_u16(), 201);
    let minor_id = ward_resp.json::<Value>().await.unwrap()["data"]["id"]
        .as_i64()
        .unwrap();
    use sea_orm::sea_query::{Expr as QueryExpr, Query};
    let decl_id: i64 = app
        .fixture
        .admin
        .query_one_raw(
            app.fixture.admin.get_database_backend().build(
                &Query::select()
                    .column("id")
                    .from("guardian_declarations")
                    .and_where(QueryExpr::col("subject_person_id").eq(minor_id))
                    .to_owned(),
            ),
        )
        .await
        .unwrap()
        .unwrap()
        .try_get("", "id")
        .unwrap();

    let prn_med = app
        .fixture
        .scenario
        .medication("Adult PRN Sync", sea_orm::prelude::Decimal::new(20, 0))
        .await;
    let adult_prn = app
        .fixture
        .scenario
        .personal_assignment(prn_med.id, 1)
        .await;
    let prn_take = medication_takes::ActiveModel {
        household_id: Set(household_id),
        person_medication_id: Set(Some(adult_prn.id)),
        taken_from_medication_id: Set(Some(prn_med.id)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(now)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();

    let sync_url = format!(
        "{}/api/v1/households/{household_id}/sync/batches",
        app.origin
    );
    let cond_batch = json!({
        "batch": {
            "operations": [{
                "resource_type": "condition",
                "action": "create",
                "attributes": {
                    "person_id": minor_id.to_string(),
                    "title": "Eczema",
                    "activity_status": "active",
                    "certainty": "confirmed",
                    "provenance": "carer_reported",
                    "diagnostic_source": "unknown"
                }
            }]
        }
    });

    let cond_res = app
        .client
        .post(&sync_url)
        .bearer_auth(&token)
        .header("Idempotency-Key", "med2-sync-cond-manage")
        .json(&cond_batch)
        .send()
        .await
        .unwrap();
    assert_eq!(cond_res.status().as_u16(), 201);
    let cond_pid =
        cond_res.json::<Value>().await.unwrap()["data"]["results"][0]["record_portable_id"]
            .as_str()
            .unwrap()
            .to_owned();

    // Create health_event + entry + condition link + dose link via sync/batches for adult
    let ev_batch = json!({
        "batch": {
            "operations": [{
                "resource_type": "health_event",
                "action": "create",
                "attributes": {
                    "person_id": adult_id.to_string(),
                    "event_kind": "illness",
                    "title": "Sync episode",
                    "started_on": "2026-10-01",
                    "started_time": "08:00"
                }
            }]
        }
    });
    let ev_res = app
        .client
        .post(&sync_url)
        .bearer_auth(&token)
        .json(&ev_batch)
        .send()
        .await
        .unwrap();
    assert_eq!(ev_res.status().as_u16(), 201);
    let ev_pid = ev_res.json::<Value>().await.unwrap()["data"]["results"][0]["record_portable_id"]
        .as_str()
        .unwrap()
        .to_owned();

    let child_batch = json!({
        "batch": {
            "operations": [
                {
                    "resource_type": "health_event_entry",
                    "action": "create",
                    "attributes": {
                        "health_event_id": ev_pid,
                        "entry_kind": "note",
                        "occurred_on": "2026-10-01",
                        "body": "Synced note"
                    }
                },
                {
                    "resource_type": "health_event_dose_link",
                    "action": "create",
                    "attributes": {
                        "health_event_id": ev_pid,
                        "medication_take_id": prn_take.portable_id
                    }
                }
            ]
        }
    });
    let child_res = app
        .client
        .post(&sync_url)
        .bearer_auth(&token)
        .json(&child_batch)
        .send()
        .await
        .unwrap();
    assert_eq!(child_res.status().as_u16(), 201);

    let dose_link_id =
        child_res.json::<Value>().await.unwrap()["data"]["results"][1]["record_portable_id"]
            .clone();
    assert!(dose_link_id.is_string());

    // Verify /sync/snapshot ETag parity with GET /health_events/{id}
    let show = app
        .client
        .get(format!(
            "{}/api/v1/households/{household_id}/health_events/{ev_pid}",
            app.origin
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(show.status().as_u16(), 200);
    let show_etag = show.headers()["etag"].to_str().unwrap().to_owned();

    let snapshot = app
        .client
        .get(format!(
            "{}/api/v1/households/{household_id}/sync/snapshot?include_details=true",
            app.origin
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let snap_ev = snapshot["data"]["records"]["health_events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["portable_id"] == ev_pid)
        .unwrap();
    assert_eq!(snap_ev["etag"], show_etag);
    let snapshot_condition = snapshot["data"]["records"]["conditions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["portable_id"] == cond_pid)
        .unwrap();
    assert_eq!(snapshot_condition["provenance"], "carer_reported");
    assert_eq!(snapshot_condition["diagnostic_source"], "unknown");
    let condition_response = app
        .client
        .get(format!(
            "{}/api/v1/households/{household_id}/conditions/{cond_pid}",
            app.origin
        ))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(
        snapshot_condition["etag"],
        condition_response.headers()["etag"].to_str().unwrap()
    );
    assert_eq!(
        snapshot["data"]["records"]["health_event_entries"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        snapshot["data"]["records"]["health_event_dose_links"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    assert_eq!(
        snapshot["data"]["records"]["health_event_dose_links"][0]["portable_id"],
        dose_link_id
    );

    // Downgrade guardian authority (withdraw declaration) -> replay of Manage sync batch MUST return 403
    app.fixture
        .admin
        .execute_raw(
            app.fixture.admin.get_database_backend().build(
                &Query::update()
                    .table("guardian_declarations")
                    .value("withdrawn_at", now)
                    .value("revision", 2)
                    .and_where(QueryExpr::col("id").eq(decl_id))
                    .to_owned(),
            ),
        )
        .await
        .unwrap();
    let replay_after_downgrade = app
        .client
        .post(&sync_url)
        .bearer_auth(&token)
        .header("Idempotency-Key", "med2-sync-cond-manage")
        .json(&cond_batch)
        .send()
        .await
        .unwrap();
    assert_eq!(replay_after_downgrade.status().as_u16(), 403);
    let url = format!(
        "{}/api/v1/households/{household_id}/conditions/{cond_pid}",
        app.origin
    );
    for operation in [
        app.client
            .patch(&url)
            .json(&json!({"condition": {"service_type": "Forbidden"}})),
        app.client
            .patch(&url)
            .json(&json!({"condition": {"activity_status": "resolved"}})),
        app.client.delete(&url),
    ] {
        let denied = operation
            .bearer_auth(&token)
            .header("if-match", condition_response.headers()["etag"].clone())
            .send()
            .await
            .unwrap();
        assert_eq!(denied.status().as_u16(), 403);
    }
    let unchanged = app
        .client
        .get(&url)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(unchanged.status().as_u16(), 200);
    assert_eq!(
        unchanged.headers()["etag"],
        condition_response.headers()["etag"]
    );
    let body = unchanged.json::<Value>().await.unwrap();
    assert_eq!(body["data"]["diagnostic_source"], "unknown");
    assert_eq!(body["data"]["activity_status"], "active");
    assert!(body["data"].get("service_type").is_none());

    app.close().await;
}

#[tokio::test]
async fn med2_portable_v2_backward_compat_and_v3_round_trip() {
    use med_tracker::models::care::portable_crypto;
    let app = Application::new().await;
    let household_id = app.fixture.household.id;
    let adult_id = app.fixture.adult.id;
    let token = app.token().await;
    let now = chrono::Utc::now().naive_utc();
    let passphrase = "synthetic portable secret";

    let prn_med = app
        .fixture
        .scenario
        .medication("Adult PRN Portable", sea_orm::prelude::Decimal::new(20, 0))
        .await;
    let adult_prn = app
        .fixture
        .scenario
        .personal_assignment(prn_med.id, 1)
        .await;
    let prn_take = medication_takes::ActiveModel {
        household_id: Set(household_id),
        person_medication_id: Set(Some(adult_prn.id)),
        taken_from_medication_id: Set(Some(prn_med.id)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(now)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let routine_assign_med = app
        .fixture
        .scenario
        .medication(
            "Adult Routine Portable",
            sea_orm::prelude::Decimal::new(20, 0),
        )
        .await;
    let routine_assign = med_tracker::models::_entities::person_medications::ActiveModel {
        household_id: Set(household_id),
        person_id: Set(adult_id),
        medication_id: Set(routine_assign_med.id),
        administration_kind: Set(0),
        position: Set(2),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let routine_take = medication_takes::ActiveModel {
        household_id: Set(household_id),
        person_medication_id: Set(Some(routine_assign.id)),
        taken_from_medication_id: Set(Some(routine_assign_med.id)),
        dose_amount: Set(Some(sea_orm::prelude::Decimal::new(1, 0))),
        dose_unit: Set(Some("tablet".into())),
        taken_at: Set(Some(now)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();

    let base = format!("{}/api/v1/households/{household_id}", app.origin);
    let cond_id = app
        .client
        .post(format!("{base}/conditions"))
        .bearer_auth(&token)
        .json(&json!({"condition": {"person_id": adult_id.to_string(), "title": "Migraine", "activity_status": "active", "certainty": "confirmed", "provenance": "clinician_documented", "diagnostic_source": "consultation", "consulted_on": "2024-06-02", "service_type": "Neurology", "clinician_name": "Dr Patel"}}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    let previous = app
        .client
        .post(format!("{base}/health_events"))
        .bearer_auth(&token)
        .json(&json!({"health_event": {
            "person_id": adult_id.to_string(),
            "event_kind": "illness",
            "title": "Previous migraine",
            "started_on": "2026-09-01"
        }}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let previous_id = previous["data"]["id"].as_i64().unwrap();

    let ev_id = app
        .client
        .post(format!("{base}/health_events"))
        .bearer_auth(&token)
        .json(&json!({
            "health_event": {
                "person_id": adult_id.to_string(),
                "event_kind": "illness",
                "title": "Migraine aura",
                "started_on": "2026-10-01",
                "started_time": "08:45",
                "time_zone": "Europe/London",
                "tags": ["aura", "photophobia"],
                "clinician_name": "Dr Patel",
                "practice_name": "Oak Clinic",
                "source": "patient",
                "condition_ids": [cond_id.to_string()],
                "medication_take_ids": [prn_take.id.to_string()]
            }
        }))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap()["data"]["id"]
        .as_i64()
        .unwrap();

    assert!(ev_id > previous_id);
    let relation = app
        .client
        .post(format!("{base}/health_events/{ev_id}/relations"))
        .bearer_auth(&token)
        .json(&json!({"health_event_relation": {
            "related_health_event_id": previous_id.to_string(),
            "relation_kind": "previous_episode"
        }}))
        .send()
        .await
        .unwrap();
    assert_eq!(relation.status().as_u16(), 201);

    let entry_resp = app
        .client
        .post(format!("{base}/health_events/{ev_id}/entries"))
        .bearer_auth(&token)
        .json(&json!({"health_event_entry": {"entry_kind": "care_contact", "occurred_on": "2026-10-01", "occurred_time": "14:20", "contact_kind": "gp_visit", "clinician_name": "Dr Patel", "practice_name": "Oak Clinic", "body": "Advised hydration", "care_action":{"code":"gp_contact","catalogue":"neutral.en.v1"}}}))
        .send()
        .await
        .unwrap();
    assert_eq!(entry_resp.status().as_u16(), 201);

    let observation = app
        .client
        .post(format!("{base}/health_events/{ev_id}/entries"))
        .bearer_auth(&token)
        .json(&json!({"health_event_entry": {
            "entry_kind": "observation",
            "occurred_on": "2026-10-01",
            "measurement_kind": "blood_pressure",
            "measurement_value": "120/80",
            "measurement_unit": "mmHg",
            "source": "device"
        }}))
        .send()
        .await
        .unwrap();
    assert_eq!(observation.status().as_u16(), 201);

    // Verify the default V2 sync snapshot omits extended episode fields
    let v2_export = app
        .client
        .get(format!("{base}/sync/snapshot"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let v2_ev = v2_export["data"]["records"]["health_events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|episode| episode["title"] == "Migraine aura")
        .unwrap();
    assert!(
        v2_ev.get("started_time").is_none(),
        "V2 health_events must remain unchanged: {v2_ev}"
    );

    // Export V3 encrypted bundle scoped to manageable people (role = "member" during export, just like portable_export.rs)
    med_tracker::models::_entities::household_memberships::ActiveModel {
        id: Set(app.fixture.membership.id),
        role: Set("member".into()),
        ..Default::default()
    }
    .update(&app.fixture.admin)
    .await
    .unwrap();
    let submitted = app
        .client
        .post(format!("{base}/portable_export?version=3"))
        .bearer_auth(&token)
        .header("x-medtracker-portable-passphrase", passphrase)
        .send()
        .await
        .unwrap();
    assert_eq!(submitted.status().as_u16(), 202);
    let status_url = format!(
        "{}{}",
        app.origin,
        submitted.headers()["location"].to_str().unwrap()
    );
    let export_id = submitted.json::<Value>().await.unwrap()["data"]["id"]
        .as_str()
        .unwrap()
        .parse::<i64>()
        .unwrap();
    use loco_rs::bgworker::BackgroundWorker;
    med_tracker::models::care::data_exports::jobs::ExportWorker::build(&app.context)
        .perform(serde_json::from_value(json!({"id": export_id, "household_id": household_id, "account_id": app.fixture.account.id})).unwrap())
        .await
        .unwrap();
    let downloaded = app
        .client
        .get(format!("{status_url}/download"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let v3_payload = portable_crypto::decrypt(&downloaded["data"], passphrase).unwrap();
    assert_eq!(v3_payload["format"], "medtracker.portable.v3");
    assert_eq!(
        v3_payload["records"]["health_events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|episode| episode["title"] == "Migraine aura")
            .unwrap()["started_time"],
        "08:45:00"
    );
    assert_eq!(
        v3_payload["records"]["conditions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        v3_payload["records"]["health_event_entries"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        v3_payload["records"]["health_event_conditions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        v3_payload["records"]["health_event_dose_links"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Promote membership to administrator for household-level portable_imports (dry_run + round-trip)
    med_tracker::models::_entities::household_memberships::ActiveModel {
        id: Set(app.fixture.membership.id),
        role: Set("administrator".into()),
        ..Default::default()
    }
    .update(&app.fixture.admin)
    .await
    .unwrap();

    // Tampered V3 payload pointing dose link to routine take -> rejected 422
    let mut bad_v3 = v3_payload.clone();
    bad_v3["records"]["health_event_dose_links"][0]["medication_take_portable_id"] =
        json!(routine_take.portable_id);
    for entry in bad_v3["records"]["health_event_entries"]
        .as_array_mut()
        .unwrap()
    {
        match entry["entry_kind"].as_str().unwrap() {
            "care_contact" => entry["contact_kind"] = json!("email"),
            "observation" => entry["source"] = json!("pharmacy"),
            _ => unreachable!(),
        }
    }
    let bad_bundle = portable_crypto::encrypt(&bad_v3, passphrase).unwrap();
    let bad_resp = app
        .client
        .post(format!("{base}/portable_imports/dry_run"))
        .bearer_auth(&token)
        .header("x-medtracker-portable-passphrase", passphrase)
        .json(&json!({"bundle": bad_bundle}))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_resp.status().as_u16(), 200);
    let bad_body: Value = bad_resp.json().await.unwrap();
    let errors = bad_body["data"]["errors"].to_string();
    assert!(errors.contains(".contact_kind"), "{errors}");
    assert!(errors.contains(".source"), "{errors}");
    assert!(errors.contains("as-needed dose"), "{errors}");

    // Round-trip V3 into fresh household -> preserves times/provenance, zero stock/reminder/AI side effects
    let target = Application::new().await;
    med_tracker::models::_entities::household_memberships::ActiveModel {
        id: Set(target.fixture.membership.id),
        role: Set("administrator".into()),
        ..Default::default()
    }
    .update(&target.fixture.admin)
    .await
    .unwrap();
    let target_token = target.token().await;
    let target_base = format!(
        "{}/api/v1/households/{}",
        target.origin, target.fixture.household.id
    );
    let supply_before = target.fixture.medication.current_supply;
    let remapped = v3_payload.to_string().replace(
        &app.fixture.adult.portable_id,
        &target.fixture.adult.portable_id,
    );
    let mut target_v3: Value = serde_json::from_str(&remapped).unwrap();
    target_v3["records"]["people"][0]["email"] = json!(target.fixture.adult.email);
    if let Some(meds) = target_v3["records"]["medications"].as_array_mut() {
        for med in meds {
            if med["name"] == "Synthetic tablets" {
                med["name"] = json!("Imported Synthetic tablets");
            }
        }
    }
    let good_bundle = portable_crypto::encrypt(&target_v3, passphrase).unwrap();
    let restore_cursor = chrono::Utc::now().to_rfc3339();
    let imported = target
        .client
        .post(format!("{target_base}/portable_imports"))
        .bearer_auth(&target_token)
        .header("x-medtracker-portable-passphrase", passphrase)
        .json(&json!({"bundle": good_bundle}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        imported.status().as_u16(),
        201,
        "{}",
        imported.text().await.unwrap()
    );
    assert_eq!(
        medications::Entity::find_by_id(target.fixture.medication.id)
            .one(&target.fixture.admin)
            .await
            .unwrap()
            .unwrap()
            .current_supply,
        supply_before
    );
    let target_events = target
        .client
        .get(format!(
            "{target_base}/health_events?include_details=true&include_entries=true&include_care_actions=true"
        ))
        .bearer_auth(&target_token)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let episodes = target_events["data"].as_array().unwrap();
    let current = episodes
        .iter()
        .find(|episode| episode["title"] == "Migraine aura")
        .unwrap();
    let prior = episodes
        .iter()
        .find(|episode| episode["title"] == "Previous migraine")
        .unwrap();
    assert!(prior["id"].as_i64().unwrap() < current["id"].as_i64().unwrap());
    assert_eq!(
        current["related_episodes"][0]["relation_kind"],
        "previous_episode"
    );
    assert_eq!(current["related_episodes"][0]["title"], "Previous migraine");
    assert_eq!(prior["related_episodes"][0]["relation_kind"], "follow_up");
    assert_eq!(prior["related_episodes"][0]["title"], "Migraine aura");
    assert_eq!(current["started_time"], "08:45:00");
    assert_eq!(current["entries"].as_array().unwrap().len(), 2);
    let action = json!({"code":"gp_contact","jurisdiction":"neutral","display":"GP contact"});
    for entries in [
        &v3_payload["records"]["health_event_entries"],
        &current["entries"],
    ] {
        let contact = entries
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["entry_kind"] == "care_contact")
            .unwrap();
        assert!(contact.get("care_action").is_none());
        assert_eq!(contact["body"], "Advised hydration");
    }
    assert_eq!(current["conditions"].as_array().unwrap().len(), 1);
    let condition = &current["conditions"][0];
    assert_eq!(condition["provenance"], "clinician_documented");
    let id = condition["condition_id"].as_i64().unwrap();
    let restored = target
        .client
        .get(format!("{target_base}/conditions/{id}"))
        .bearer_auth(&target_token)
        .send()
        .await
        .unwrap();
    let restored = Application::assert_status(restored, 200).await;
    for row in [&v3_payload["records"]["conditions"][0], &restored["data"]] {
        assert_eq!(row["diagnostic_source"], "consultation");
        assert_eq!(row["consulted_on"], "2024-06-02");
        assert_eq!(row["service_type"], "Neurology");
    }
    assert_eq!(current["dose_links"].as_array().unwrap().len(), 1);

    let observation = current["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["entry_kind"] == "observation")
        .unwrap();
    assert_eq!(observation["measurement_value"], "120/80");
    assert_eq!(observation["measurement_unit"], "mmHg");
    assert_eq!(observation["source"], "device");

    let mut changes_url = reqwest::Url::parse(&format!("{target_base}/sync/changes")).unwrap();
    changes_url
        .query_pairs_mut()
        .append_pair("cursor", &restore_cursor)
        .append_pair("include_details", "true");
    let changes = target
        .client
        .get(changes_url)
        .bearer_auth(&target_token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    for (kind, section) in [
        ("HealthEventCondition", "conditions"),
        ("HealthEventRelation", "related_episodes"),
        ("HealthEventDoseLink", "dose_links"),
    ] {
        let id = current[section][0]["id"].as_i64().unwrap();
        let portable_id = id.to_string();
        assert!(
            changes["data"]["changes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|change| {
                    change["record_type"] == kind
                        && change["record_id"] == id
                        && change["record_portable_id"].as_str() == Some(portable_id.as_str())
                }),
            "missing numeric sync identity for {kind}"
        );
    }

    let contact = target_v3["records"]["health_event_entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["entry_kind"] == "care_contact")
        .unwrap();
    let submitted = app
        .client
        .post(format!("{base}/portable_export?version=5"))
        .bearer_auth(&token)
        .header("x-medtracker-portable-passphrase", passphrase)
        .send()
        .await
        .unwrap();
    assert_eq!(submitted.status().as_u16(), 202);
    let download = portable_export::complete_export(&app, &token, submitted).await;
    let body = Application::assert_status(download, 200).await;
    let exported = portable_crypto::decrypt(&body["data"], passphrase).unwrap();
    assert_eq!(exported["format"], "medtracker.portable.v5");
    let snapshot_action = &exported["records"]["health_event_entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["entry_kind"] == "care_contact")
        .unwrap()["care_action"];
    assert_eq!(snapshot_action, &action);
    let restore_contact = |row: Value| {
        let bundle = portable_crypto::encrypt(
            &json!({
                "format":if row.get("care_action").is_some() {"medtracker.portable.v5"} else {"medtracker.portable.v3"},"scope":"household",
                "records":{"health_event_entries":[row]}
            }),
            passphrase,
        )
        .unwrap();
        target
            .client
            .post(format!("{target_base}/portable_imports"))
            .bearer_auth(&target_token)
            .header("x-medtracker-portable-passphrase", passphrase)
            .json(&json!({"bundle":bundle}))
            .send()
    };
    let read_contact = || {
        target
            .client
            .get(format!(
                "{target_base}/sync/snapshot?include_details=true&include_care_actions=true"
            ))
            .bearer_auth(&target_token)
            .send()
    };
    let mut row = contact.clone();
    row["care_action"] = snapshot_action.clone();
    row["care_action"]["display"] = json!("Earlier practice wording");
    Application::assert_status(restore_contact(row.clone()).await.unwrap(), 201).await;
    let mut positional = row.clone();
    positional["care_action"] = json!(["neutral", "gp_contact", "Earlier practice wording"]);
    Application::assert_status(restore_contact(positional).await.unwrap(), 422).await;
    let mut malformed = row.clone();
    malformed["care_action"]["code"] = json!("unrecognised");
    Application::assert_status(restore_contact(malformed).await.unwrap(), 422).await;
    row["care_action"]["display"] = Value::Null;
    Application::assert_status(restore_contact(row.clone()).await.unwrap(), 422).await;
    row.as_object_mut().unwrap().remove("care_action");
    let mut incompatible = row.clone();
    incompatible["entry_kind"] = json!("note");
    for field in ["contact_kind", "practice_name", "clinician_name"] {
        incompatible[field] = Value::Null;
    }
    Application::assert_status(restore_contact(incompatible).await.unwrap(), 422).await;
    let mut saved = action;
    saved["display"] = json!("Earlier practice wording");
    for expected in [saved, Value::Null] {
        row["body"] = json!(if expected == Value::Null {
            "Clear"
        } else {
            "Preserve"
        });
        Application::assert_status(restore_contact(row.clone()).await.unwrap(), 201).await;
        let snapshot = Application::assert_status(read_contact().await.unwrap(), 200).await;
        let entry = snapshot["data"]["records"]["health_event_entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["portable_id"] == contact["portable_id"])
            .unwrap();
        assert_eq!(entry["body"], row["body"]);
        assert_eq!(entry["care_action"], expected);
        row["care_action"] = Value::Null;
    }
    let original = &target_v3["records"]["conditions"][0];
    let fields = ["diagnostic_source", "consulted_on", "service_type"];
    let restore = |row: Value| {
        let bundle = portable_crypto::encrypt(
            &json!({
                "format": "medtracker.portable.v3",
                "scope": "household",
                "records": {"conditions": [row]}
            }),
            passphrase,
        )
        .unwrap();
        target
            .client
            .post(format!("{target_base}/portable_imports"))
            .bearer_auth(&target_token)
            .header("x-medtracker-portable-passphrase", passphrase)
            .json(&json!({"bundle": bundle}))
            .send()
    };
    let read = || {
        target
            .client
            .get(format!("{target_base}/conditions/{id}"))
            .bearer_auth(&target_token)
            .send()
    };
    let mut legacy = original.clone();
    for field in fields {
        legacy.as_object_mut().unwrap().remove(field);
    }
    legacy["notes"] = json!("Restored older note");
    Application::assert_status(restore(legacy).await.unwrap(), 201).await;
    let retained = Application::assert_status(read().await.unwrap(), 200).await;
    assert_eq!(retained["data"]["notes"], "Restored older note");
    for field in fields {
        assert_eq!(retained["data"][field], original[field]);
    }
    let source = format!("{base}/conditions/{cond_id}");
    let current = app
        .client
        .get(&source)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    let cleared = app.client.patch(&source).bearer_auth(&token)
        .header("if-match", current.headers()["etag"].clone())
        .json(&json!({"condition":{"diagnostic_source":null,"consulted_on":null,"service_type":null}}))
        .send().await.unwrap();
    let cleared = Application::assert_status(cleared, 200).await;
    for field in fields {
        assert!(cleared["data"].get(field).is_none());
    }
    let submitted = app
        .client
        .post(format!("{base}/portable_export?version=3"))
        .bearer_auth(&token)
        .header("x-medtracker-portable-passphrase", passphrase)
        .send()
        .await
        .unwrap();
    let download = portable_export::complete_export(&app, &token, submitted).await;
    let body = Application::assert_status(download, 200).await;
    let payload = portable_crypto::decrypt(&body["data"], passphrase).unwrap();
    let mut row = payload["records"]["conditions"][0].clone();
    assert_eq!(row["portable_id"], original["portable_id"]);
    row["person_portable_id"] = original["person_portable_id"].clone();
    Application::assert_status(restore(row.clone()).await.unwrap(), 201).await;
    let restored = Application::assert_status(read().await.unwrap(), 200).await;
    assert_eq!(restored["data"]["portable_id"], original["portable_id"]);
    assert_eq!(restored["data"]["clinician_name"], "Dr Patel");
    assert_eq!(restored["data"]["provenance"], "clinician_documented");
    for field in fields {
        assert_eq!(row.get(field), Some(&Value::Null));
        assert!(restored["data"].get(field).is_none());
    }
    target.close().await;
    app.close().await;
}

#[tokio::test]
async fn med2_rls_restricted_role_and_upgrade_grants_enforced() {
    use sea_orm::TransactionTrait;
    let app = Application::new().await;
    let household_id = app.fixture.household.id;
    let foreign = app.fixture.foreign_household().await;
    let backend = app.fixture.admin.get_database_backend();

    for table in [
        "health_event_entries",
        "conditions",
        "health_event_conditions",
        "health_event_relations",
        "health_event_dose_links",
        "health_event_summaries",
    ] {
        let role = QueryExpr::val("med_tracker_app");
        let name = QueryExpr::val(format!("public.{table}"));
        let privilege = |action: &'static str| {
            QueryFunc::cust("has_table_privilege").args([
                role.clone(),
                QueryExpr::col("oid"),
                QueryExpr::val(action),
            ])
        };
        let writable = |field: &'static str| {
            QueryFunc::cust("has_column_privilege").args([
                role.clone(),
                QueryExpr::col("oid"),
                QueryExpr::val(field),
                QueryExpr::val("UPDATE"),
            ])
        };
        let mut query = Query::select();
        query
            .expr_as(QueryExpr::col("relrowsecurity"), "rls")
            .expr_as(QueryExpr::col("relforcerowsecurity"), "force_rls")
            .expr_as(privilege("SELECT"), "sel")
            .expr_as(privilege("INSERT"), "ins")
            .expr_as(privilege("UPDATE"), "upd")
            .expr_as(privilege("DELETE"), "del")
            .expr_as(
                QueryFunc::cust("has_sequence_privilege").args([
                    role.clone(),
                    QueryFunc::cust("pg_get_serial_sequence")
                        .args([name.clone(), QueryExpr::val("id")])
                        .into(),
                    QueryExpr::val("USAGE"),
                ]),
                "seq_usage",
            )
            .from(("pg_catalog", "pg_class"))
            .and_where(QueryExpr::col("oid").eq(QueryFunc::cust("to_regclass").arg(name)));
        if table == "health_event_entries" {
            query
                .expr_as(writable("body"), "body_write")
                .expr_as(writable("person_id"), "person_write")
                .expr_as(writable("household_id"), "tenant_write");
        }
        let row = app
            .fixture
            .admin
            .query_one_raw(backend.build(&query))
            .await
            .unwrap()
            .unwrap();
        assert!(
            row.try_get::<bool>("", "rls").unwrap(),
            "{table} missing RLS"
        );
        assert!(
            row.try_get::<bool>("", "force_rls").unwrap(),
            "{table} missing FORCE RLS"
        );
        assert!(
            row.try_get::<bool>("", "sel").unwrap(),
            "{table} missing SELECT"
        );
        assert!(
            row.try_get::<bool>("", "ins").unwrap(),
            "{table} missing INSERT"
        );
        if table == "health_event_entries" {
            assert!(!row.try_get::<bool>("", "upd").unwrap());
            assert!(row.try_get::<bool>("", "body_write").unwrap());
            assert!(!row.try_get::<bool>("", "person_write").unwrap());
            assert!(!row.try_get::<bool>("", "tenant_write").unwrap());
        } else {
            assert!(
                row.try_get::<bool>("", "upd").unwrap(),
                "{table} missing UPDATE"
            );
        }
        assert!(
            row.try_get::<bool>("", "del").unwrap(),
            "{table} missing DELETE"
        );
        assert!(
            row.try_get::<bool>("", "seq_usage").unwrap(),
            "{table} missing sequence USAGE"
        );
    }

    // Seed condition in foreign household via admin, then verify restricted med_tracker_app role in household A sees 0 rows and cannot insert for foreign
    let now = chrono::Utc::now().naive_utc();
    app.fixture
        .admin
        .execute_raw(
            backend.build(
                &Query::insert()
                    .into_table("conditions")
                    .columns([
                        "household_id",
                        "person_id",
                        "title",
                        "activity_status",
                        "certainty",
                        "provenance",
                        "created_at",
                        "updated_at",
                    ])
                    .values_panic([
                        QueryExpr::val(foreign.household.id),
                        QueryExpr::val(foreign.account.person_id),
                        QueryExpr::val("Foreign secret condition"),
                        QueryExpr::val(0),
                        QueryExpr::val(2),
                        QueryExpr::val(2),
                        QueryExpr::val(now),
                        QueryExpr::val(now),
                    ])
                    .to_owned(),
            ),
        )
        .await
        .unwrap();

    let tx = app.fixture.runtime.begin().await.unwrap();
    tx.execute_unprepared("SET LOCAL ROLE med_tracker_app")
        .await
        .unwrap();
    tx.execute_raw(
        backend.build(
            &Query::select()
                .expr(QueryFunc::cust("pg_catalog.set_config").args([
                    QueryExpr::val("med_tracker.current_household_id"),
                    QueryExpr::val(household_id.to_string()),
                    QueryExpr::val(true),
                ]))
                .to_owned(),
        ),
    )
    .await
    .unwrap();
    let visible_foreign: i64 = tx
        .query_one_raw(
            backend.build(
                &Query::select()
                    .expr_as(QueryExpr::col("id").count(), "count")
                    .from("conditions")
                    .to_owned(),
            ),
        )
        .await
        .unwrap()
        .unwrap()
        .try_get("", "count")
        .unwrap();
    assert_eq!(visible_foreign, 0);

    let cross_insert = tx
        .execute_raw(
            backend.build(
                &Query::insert()
                    .into_table("conditions")
                    .columns([
                        "household_id",
                        "person_id",
                        "title",
                        "activity_status",
                        "certainty",
                        "provenance",
                        "created_at",
                        "updated_at",
                    ])
                    .values_panic([
                        QueryExpr::val(foreign.household.id),
                        QueryExpr::val(foreign.account.person_id),
                        QueryExpr::val("Blocked cross insert"),
                        QueryExpr::val(0),
                        QueryExpr::val(2),
                        QueryExpr::val(2),
                        QueryExpr::val(now),
                        QueryExpr::val(now),
                    ])
                    .to_owned(),
            ),
        )
        .await;
    assert!(
        cross_insert.is_err(),
        "RLS must block cross-household insert"
    );
    tx.rollback().await.unwrap();

    foreign.close().await;
    app.close().await;
}

#[tokio::test(flavor = "current_thread")]
async fn med2_no_clinical_pii_in_error_logs_or_audit_metadata() {
    use tracing::instrument::WithSubscriber;
    let app = Application::new().await;
    let household_id = app.fixture.household.id;
    let adult_id = app.fixture.adult.id;
    let token = app.token().await;

    let captured = crate::request_trace_capture::Captured::default();
    let subscriber = captured.clone();
    let router = app.context.clone();
    let _ = router;

    let sentinels = [
        "MED2_SENTINEL_TITLE_9911",
        "MED2_SENTINEL_NOTES_9922",
        "MED2_SENTINEL_BODY_9933",
        "MED2_SENTINEL_CLINICIAN_9944",
        "MED2_SENTINEL_PRACTICE_9955",
        "MED2_SENTINEL_MEASUREMENT_9966",
    ];
    let base = format!("{}/api/v1/households/{household_id}", app.origin);

    // 1. Validation error (422) with sentinels
    let bad_ev = app
        .client
        .post(format!("{base}/health_events"))
        .bearer_auth(&token)
        .json(&json!({
            "health_event": {
                "person_id": adult_id.to_string(),
                "event_kind": "illness",
                "title": sentinels[0],
                "notes": sentinels[1],
                "clinician_name": sentinels[3],
                "practice_name": sentinels[4],
                "started_on": "2026-10-05",
                "ended_on": "2026-10-01"
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_ev.status().as_u16(), 422);
    let bad_ev_text = bad_ev.text().await.unwrap();
    for s in sentinels {
        assert!(!bad_ev_text.contains(s), "HTTP error leaked sentinel {s}");
    }

    let bad_cond = app
        .client
        .post(format!("{base}/conditions"))
        .bearer_auth(&token)
        .json(&json!({
            "condition": {
                "person_id": adult_id.to_string(),
                "title": sentinels[0],
                "notes": sentinels[1],
                "clinician_name": sentinels[3],
                "practice_name": sentinels[4],
                "activity_status": "active",
                "certainty": "confirmed",
                "provenance": "clinician_documented",
                "started_on": "2026-10-05",
                "ended_on": "2026-10-01"
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_cond.status().as_u16(), 422);
    let bad_cond_text = bad_cond.text().await.unwrap();
    for s in sentinels {
        assert!(!bad_cond_text.contains(s), "HTTP error leaked sentinel {s}");
    }

    // 2. DB error captured via tracing subscriber using OperationError::from
    let err = async {
        med_tracker::models::errors::OperationError::from(sea_orm::DbErr::Exec(
            sea_orm::RuntimeErr::Internal(format!(
                "{} {} {}",
                sentinels[2], sentinels[5], sentinels[0]
            )),
        ))
    }
    .with_subscriber(subscriber)
    .await;
    assert_eq!(
        err,
        med_tracker::models::errors::OperationError::Unavailable
    );
    let log_dump = format!("{:?}", captured.events());
    for s in sentinels {
        assert!(!log_dump.contains(s), "Tracing log leaked sentinel {s}");
    }

    // 3. Audit metadata contains zero clinical sentinels
    let audits = security_audit_events::Entity::find()
        .filter(security_audit_events::Column::HouseholdId.eq(household_id))
        .all(&app.fixture.admin)
        .await
        .unwrap();
    let audit_dump = serde_json::to_string(&audits).unwrap();
    for s in sentinels {
        assert!(
            !audit_dump.contains(s),
            "Audit metadata leaked sentinel {s}"
        );
    }

    app.close().await;
}
