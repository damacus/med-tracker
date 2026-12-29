use super::*;
use crate::signed_in_page::{
    PageQueryBudget, boot_page_server, change_after_query, close_page_server, page_html,
};
use axum::http::{StatusCode, header};
use med_tracker::models::_entities::{
    carer_relationships, household_memberships, people as person,
};
use std::sync::atomic::Ordering;

fn person_path(fixture: &Fixture, person: i64) -> String {
    format!("/households/{}/people/{person}", fixture.household.slug)
}

fn assert_flat(calls: &[u64]) {
    let (one, ten) = calls.split_at(calls.len() / 2);
    assert_eq!(one, ten);
    assert!(calls.iter().all(|&count| count <= 25), "{calls:?}");
}

#[tokio::test]
async fn health_tiles_respect_weight_choices_person_and_query_budget() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let token = app.token().await;
    let path = format!(
        "{}/health?latest=true",
        person_path(fixture, fixture.minor.id)
    );
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    weight(&app, &token, 0).await;
    let default_view = page_html(&server, &path, &cookie).await;
    assert!(default_view.contains("53.72"));
    assert!(!default_view.contains("Private reading"));
    let observed_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    for (kind, value, unit) in [("temperature", "37.2", "Cel"), ("height", "165", "cm")] {
        let created = app
            .client
            .post(format!(
                "{}/api/v1/households/{}/measurements",
                app.origin, fixture.household.id
            ))
            .bearer_auth(&token)
            .json(&json!({"measurement": {
                "portable_id": uuid::Uuid::new_v4(), "person_id": fixture.minor.portable_id,
                "kind": kind, "observed_at": observed_at, "time_zone":"UTC",
                "components": [{"code":kind,"value":value,"unit":unit}]
            }}))
            .send()
            .await
            .unwrap();
        Application::assert_status(created, 201).await;
    }
    let mixed = page_html(&server, &path, &cookie).await;
    assert!(
        mixed
            .split("data-summary-kind=")
            .skip(1)
            .take(2)
            .any(|row| row.starts_with("\"weight\""))
    );
    let selected = format!(
        "{cookie}; medtracker.tiles.{}.{}.{}=weight",
        fixture.account.id, fixture.household.id, fixture.minor.id
    );
    let dashboard = format!("{}/health", person_path(fixture, fixture.minor.id));
    let html = page_html(&server, &dashboard, &selected).await;
    assert!(html.contains("53.72"));
    assert!(html.contains("direction_only"));
    assert!(!html.contains("Private reading"));
    let catalogue = format!(
        "{}/measurements?overview=true&latest=true",
        person_path(fixture, fixture.minor.id)
    );
    assert!(
        !page_html(&server, &catalogue, &selected)
            .await
            .contains("53.72")
    );
    assert!(
        page_html(&server, &dashboard, &cookie)
            .await
            .contains("53.72")
    );
    for display in ["average_only", "direction_only"] {
        let mut account = fixture.account.clone().into_active_model();
        let mut preferences = fixture.account.preferences.clone();
        preferences["weight_trends"][format!("body_weight:{}", fixture.minor.portable_id)] =
            json!({"display":display,"period":"rolling_7d"});
        account.preferences = Set(preferences);
        account.update(&fixture.admin).await.unwrap();
        for session in [&cookie, &selected] {
            let hidden = page_html(&server, &dashboard, session).await;
            assert!(!hidden.contains("53.72"));
            assert!(!hidden.contains("Private reading"));
        }
    }
    let mut account = fixture.account.clone().into_active_model();
    let mut preferences = fixture.account.preferences.clone();
    preferences["weight_trends"][format!("body_weight:{}", fixture.minor.portable_id)] =
        json!({"display":"readings_and_average","period":"rolling_7d"});
    preferences["weight_trends"][format!("body_weight:{}", fixture.adult.portable_id)] =
        json!({"display":"readings_and_average","period":"rolling_7d"});
    account.preferences = Set(preferences);
    account.update(&fixture.admin).await.unwrap();
    assert!(page_html(&server, &path, &cookie).await.contains("53.72"));
    assert!(
        page_html(&server, &format!("{dashboard}?latest=false"), &selected)
            .await
            .contains("53.72")
    );
    let budget = PageQueryBudget::new();
    for size in [1, 10] {
        for position in 1..size {
            weight(&app, &token, position).await;
        }
        let html = budget.read(&server, &path, &selected).await;
        assert!(html.contains("53.72"));
        assert!(!html.contains("Private reading"));
        assert!(!html.contains("data-personal-weight"));
        let stamp = attribute(&html, "data-stamp");
        let history = format!(
            "{}/measurements/trend?part=chart&personal=1&stamp={stamp}",
            person_path(fixture, fixture.minor.id)
        );
        let fragment = budget.read(&server, &history, &selected).await;
        assert_eq!(fragment.matches("data-mass=").count(), size as usize);
        assert!(!fragment.contains("Private reading"));
    }
    let calls = budget.calls(4);
    println!("Health tiles for one and ten readings {calls:?}");
    assert_flat(&calls);
    let other = format!(
        "{}/health?latest=true",
        person_path(fixture, fixture.account.person_id)
    );
    assert!(
        !page_html(&server, &other, &selected)
            .await
            .contains("53.72")
    );
    close_page_server(boot, server, app).await;
}

async fn weight(app: &Application, token: &str, position: i64) {
    let date = chrono::Utc::now().date_naive() - chrono::Duration::days(position + 1);
    let created = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/measurements",
            app.origin, app.fixture.household.id
        ))
        .bearer_auth(token)
        .json(&json!({"measurement": {
            "portable_id": uuid::Uuid::new_v4(), "person_id": app.fixture.minor.portable_id,
            "kind": "body_weight", "observed_at": format!("{date}T12:00:00Z"),
            "time_zone": "UTC", "note": format!("Private reading {position}"),
            "components": [{"code":"mass","value":"53.72","unit":"kg"}]
        }}))
        .send()
        .await
        .unwrap();
    Application::assert_status(created, 201).await;
}

fn assert_fields(html: &str, fixture: &Fixture) {
    assert!(!platform::hidden_field(html, "authenticity_token").is_empty());
    assert_eq!(
        platform::hidden_field(html, "person_id"),
        fixture.minor.portable_id
    );
    assert_eq!(
        platform::hidden_field(html, "viewer_id"),
        fixture.account.id.to_string()
    );
}

#[tokio::test]
async fn measurement_reads_keep_history_entry_and_trend_private_and_flat() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let token = app.token().await;
    let path = format!("{}/measurements", person_path(fixture, fixture.minor.id));
    let trend = format!("{path}/trend");
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let mut calls = Vec::new();
    let mut position = 0;
    for size in [1, 10] {
        while position < size {
            weight(&app, &token, position).await;
            position += 1;
        }
        page_html(&server, &path, &cookie).await;
        let budget = PageQueryBudget::new();
        let history = budget.read(&server, &path, &cookie).await;
        assert!(history.contains(&fixture.minor.name));
        assert!(history.contains("53.72"));
        assert_eq!(
            history.matches("data-reading=").count(),
            usize::try_from(size).unwrap()
        );
        for item in 0..size {
            assert!(history.contains(&format!("Private reading {item}")));
        }
        let entry = budget.read(&server, &format!("{path}/new"), &cookie).await;
        assert!(entry.contains("data-weight-entry"));
        assert_fields(&entry, fixture);
        let overview = budget
            .read(&server, &format!("{path}?overview=true"), &cookie)
            .await;
        assert!(overview.contains("data-measurement-catalogue"));
        assert!(overview.contains("?record=true"));
        let manual = budget
            .read(&server, &format!("{path}?record=true"), &cookie)
            .await;
        assert!(manual.contains(&fixture.minor.name));
        assert!(!platform::hidden_field(&manual, "authenticity_token").is_empty());
        let hidden = budget.read(&server, &trend, &cookie).await;
        assert!(hidden.contains("data-display=\"direction_only\""));
        assert!(hidden.contains("id=\"weight-trend-summary\""));
        assert_fields(&hidden, fixture);
        let state = budget
            .read(&server, &format!("{trend}?part=state"), &cookie)
            .await;
        let state: Value = serde_json::from_str(&state).unwrap();
        let stamp = state["stamp"].as_str().unwrap();
        assert_eq!(state, json!({"stamp": stamp}));
        assert!(!stamp.is_empty());
        assert!(hidden.contains(&format!("data-stamp=\"{stamp}\"")));
        let chart = budget
            .read(
                &server,
                &format!("{trend}?part=chart&stamp={stamp}"),
                &cookie,
            )
            .await;
        assert!(chart.contains("id=\"weight-trend-summary\""));
        assert!(!chart.contains("<html"));
        for output in [&chart, &hidden] {
            assert!(!output.contains("No reading"));
            assert!(!output.contains("Days recorded"));
            assert!(output.contains("Recorded"));
        }
        let confirm = budget
            .read(&server, &format!("{trend}?confirm_history=1"), &cookie)
            .await;
        assert!(confirm.contains("id=\"weight-history-confirmation\""));
        assert_fields(&confirm, fixture);
        for html in [hidden, chart, confirm, entry] {
            assert!(!html.contains("53.72"));
            assert!(!html.contains("Private reading"));
        }
        calls.extend(budget.calls(8));
    }
    println!(
        "History, entry, overview, manual, trend, state, chart, confirmation calls for one then ten {calls:?}"
    );
    close_page_server(boot, server, app).await;
    assert_flat(&calls);
}

fn attribute<'a>(html: &'a str, name: &str) -> &'a str {
    html.split_once(&format!("{name}=\""))
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0
}

#[tokio::test]
async fn measurement_reads_validate_the_rendered_direction_before_reuse() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let token = app.token().await;
    let path = format!(
        "{}/measurements/trend?locale=en",
        person_path(fixture, fixture.minor.id)
    );
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let mut calls = Vec::new();
    let mut previous: Option<(String, String)> = None;
    let mut position = 0;
    for size in [1, 10] {
        while position < size {
            weight(&app, &token, position).await;
            position += 1;
        }
        let budget = PageQueryBudget::new();
        let html = budget.read(&server, &path, &cookie).await;
        let stamp = attribute(&html, "data-stamp");
        let direction = attribute(&html, "data-direction-token");
        assert!(!direction.is_empty());
        let state = format!("{path}&part=state&stamp={stamp}");
        let check = async |proof: &str| {
            let response = server
                .get(&state)
                .add_header("cookie", cookie.as_str())
                .add_header("x-weight-direction", proof)
                .await;
            assert_eq!(response.status_code(), StatusCode::OK);
            assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
            serde_json::from_str::<Value>(&response.text()).unwrap()
        };
        assert_eq!(
            budget.measure(check(direction)).await,
            json!({"stamp": stamp, "matches": true})
        );
        calls.extend(budget.calls(2));
        if let Some((old_stamp, old_direction)) = previous.take() {
            assert_eq!(stamp, old_stamp);
            assert_eq!(
                check(&old_direction).await,
                json!({"stamp": stamp, "matches": false})
            );
        }
        previous = Some((stamp.to_owned(), direction.to_owned()));
    }
    println!("Trend document and direction check calls for one then ten {calls:?}");
    close_page_server(boot, server, app).await;
    assert_flat(&calls);
}

#[tokio::test]
async fn measurement_reads_withhold_chart_and_direction_check_on_audit_failure() {
    use med_tracker::models::_entities::security_audit_events::{Column, Entity};
    use sea_orm::{
        QueryOrder,
        sea_query::{ConditionalStatement, Index},
    };

    let app = Application::new().await;
    let fixture = &app.fixture;
    let path = format!(
        "{}/measurements/trend",
        person_path(fixture, fixture.minor.id)
    );
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let html = page_html(&server, &path, &cookie).await;
    let stamp = attribute(&html, "data-stamp");
    let direction = attribute(&html, "data-direction-token");
    let db = &fixture.admin;
    let audits = Entity::find()
        .filter(Column::HouseholdId.eq(fixture.household.id))
        .order_by_desc(Column::Id);
    let last = audits.clone().one(db).await.unwrap().unwrap();
    assert_eq!(last.metadata["controller"], "people/measurement_trends");
    let name = format!("reject_trend_audit_{}", uuid::Uuid::new_v4().simple());
    let index = Index::create()
        .unique()
        .name(&name)
        .table(Entity)
        .col(Column::HouseholdId)
        .and_where(Column::HouseholdId.eq(fixture.household.id))
        .and_where(Column::Id.gte(last.id))
        .to_owned();
    let backend = db.get_database_backend();
    db.execute_raw(backend.build(&index)).await.unwrap();
    let mut replies = Vec::new();
    for url in [
        path.clone(),
        format!("{path}?part=chart&stamp={stamp}"),
        format!("{path}?part=state&stamp={stamp}"),
    ] {
        replies.push(
            server
                .get(&url)
                .add_header("cookie", cookie.as_str())
                .add_header("x-weight-direction", direction)
                .await,
        );
    }
    db.execute_raw(backend.build(&Index::drop().name(&name).to_owned()))
        .await
        .unwrap();
    assert_eq!(audits.one(db).await.unwrap().unwrap().id, last.id);
    for reply in replies {
        assert!(reply.status_code().is_server_error());
        assert!(!reply.text().contains("weight-trend-summary"));
        assert!(!reply.text().contains(stamp));
        assert!(!reply.text().contains(direction));
    }
    let retry = server
        .get(&format!("{path}?part=state&stamp={stamp}"))
        .add_header("cookie", cookie.as_str())
        .add_header("x-weight-direction", direction)
        .await;
    assert_eq!(retry.status_code(), StatusCode::OK);
    let event = Entity::find()
        .filter(Column::HouseholdId.eq(fixture.household.id))
        .filter(Column::RequestId.eq(retry.header("x-request-id").to_str().unwrap()))
        .one(db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.actor_account_id, Some(fixture.account.id));
    assert_eq!(event.metadata["controller"], "people/measurement_trends");
    for field in [event.metadata, event.audit_context] {
        assert!(!field.to_string().contains(direction));
        assert!(!field.to_string().contains(stamp));
    }
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn trend_rejects_a_stale_stamp_and_does_not_cache_responses() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let path = format!("{}/measurements", person_path(fixture, fixture.minor.id));
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for suffix in [
        "",
        "/new",
        "/trend",
        "/trend?part=state",
        "/trend?part=chart&stamp=stale",
    ] {
        let url = format!("{path}{suffix}");
        let response = server.get(&url).add_header("cookie", cookie.as_str()).await;
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
        if suffix.ends_with("stale") {
            assert_eq!(response.status_code(), StatusCode::CONFLICT);
            assert_eq!(
                serde_json::from_str::<Value>(&response.text()).unwrap(),
                json!({})
            );
        } else {
            assert_eq!(response.status_code(), StatusCode::OK);
        }
        if suffix.contains("part=") {
            assert_eq!(response.header(header::CONTENT_TYPE), "application/json");
        }
        let anonymous = server.get(&url).await;
        assert_eq!(anonymous.status_code(), StatusCode::SEE_OTHER);
        assert_eq!(anonymous.header(header::LOCATION), "/login");
    }
    close_page_server(boot, server, app).await;
}

async fn carer(fixture: &Fixture, position: usize) -> i64 {
    let now = chrono::Utc::now().naive_utc();
    let adult = person::ActiveModel {
        name: Set(format!("Carer number {position}")),
        person_type: Set(0),
        has_capacity: Set(true),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await
    .unwrap();
    household_memberships::ActiveModel {
        household_id: Set(fixture.household.id),
        person_id: Set(adult.id),
        role: Set("member".into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await
    .unwrap();
    carer_relationships::ActiveModel {
        household_id: Set(fixture.household.id),
        carer_id: Set(adult.id),
        patient_id: Set(fixture.minor.id),
        active: Set(true),
        relationship_type: Set(Some("family_member".into())),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await
    .unwrap()
    .id
}

#[tokio::test]
async fn carer_pages_preserve_manager_controls_without_conferring_delegation() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let base = format!(
        "{}/carer_relationships",
        person_path(fixture, fixture.minor.id)
    );
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let empty = page_html(&server, &base, &cookie).await;
    assert!(empty.contains("No active carer is assigned."));
    let budget = PageQueryBudget::new();
    let mut ids = Vec::new();
    for size in [1, 10] {
        while ids.len() < size {
            ids.push(carer(fixture, ids.len()).await);
        }
        for path in [&base, &format!("{base}/new")] {
            let html = budget.read(&server, path, &cookie).await;
            assert!(html.contains(&fixture.minor.name));
            assert!(!html.contains("No active carer is assigned."));
            assert!(!html.contains("person-carer-id"));
            assert!(!platform::hidden_field(&html, "authenticity_token").is_empty());
            assert!(!platform::hidden_field(&html, "version").is_empty());
            for (position, id) in ids.iter().enumerate() {
                assert!(html.contains(&format!("Carer number {position}")));
                assert!(html.contains(&format!("{base}/{id}/remove")));
            }
        }
    }
    let calls = budget.calls(4);
    println!("Carers list and new calls for one then ten {calls:?}");
    let adult = format!(
        "{}/carer_relationships",
        person_path(fixture, fixture.adult.id)
    );
    let denied = server.get(&adult).add_header("cookie", cookie).await;
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    close_page_server(boot, server, app).await;
    assert_flat(&calls);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn guardian_link_withdrawn_while_loading_carers_cannot_leave_a_remove_action() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let created = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/people",
            app.origin, fixture.household.id
        ))
        .bearer_auth(app.token().await)
        .json(&json!({"person":{
            "name":"Guarded child", "person_type":"minor",
            "date_of_birth":"2020-01-01", "has_capacity":false, "initial_guardian_declaration":true
        }}))
        .send()
        .await
        .unwrap();
    let child = Application::assert_status(created, 201).await["data"]["id"]
        .as_i64()
        .unwrap();
    let path = format!("{}/carer_relationships", person_path(fixture, child));
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let link = carer_relationships::Entity::find()
        .filter(carer_relationships::Column::HouseholdId.eq(fixture.household.id))
        .filter(carer_relationships::Column::PatientId.eq(child))
        .filter(carer_relationships::Column::CarerId.eq(fixture.adult.id))
        .filter(carer_relationships::Column::Active.eq(true))
        .one(&admin)
        .await
        .unwrap()
        .unwrap();
    let action = format!("{path}/{}/remove", link.id);
    let (server, armed) = change_after_query(&app, "carer_relationships", async move || {
        let mut changed = link.clone().into_active_model();
        changed.active = Set(false);
        changed.update(&admin).await.unwrap();
    })
    .await;
    assert!(page_html(&server, &path, &cookie).await.contains(&action));
    armed.store(true, Ordering::SeqCst);
    let response = server
        .get(&path)
        .add_header("cookie", cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        response.status_code(),
        StatusCode::OK | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
    ));
    assert!(!response.text().contains(&action));
    let current = page_html(&server, &path, &cookie).await;
    assert!(current.contains("No active carer is assigned."));
    assert!(!current.contains(&action));
    assert!(!current.contains("person-carer-id"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn measurement_history_withholds_readings_on_mid_request_suspension() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    weight(&app, &app.token().await, 0).await;
    let path = format!("{}/measurements", person_path(fixture, fixture.minor.id));
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let participant = fixture.minor_membership.clone();
    let (server, armed) = change_after_query(&app, "\"measurements\"", async move || {
        let mut suspended = participant.clone().into_active_model();
        suspended.status = Set("suspended".into());
        suspended.update(&admin).await.unwrap();
    })
    .await;
    assert!(
        page_html(&server, &path, &cookie)
            .await
            .contains("Private reading 0")
    );
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(&path).add_header("cookie", cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        denied.status_code(),
        StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
    ));
    assert!(!denied.text().contains("Private reading 0"));
    assert!(!denied.text().contains(&fixture.minor.name));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn overview_withholds_weight_when_display_is_hidden_during_load() {
    check_weight_visibility_change(false, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn health_tiles_withhold_weight_when_display_is_hidden_during_load() {
    check_weight_visibility_change(true, false).await;
    check_weight_visibility_change(true, true).await;
}

async fn check_weight_visibility_change(health: bool, fragment: bool) {
    let app = Application::new().await;
    let fixture = &app.fixture;
    weight(&app, &app.token().await, 0).await;
    let subject = person_path(fixture, fixture.minor.id);
    let path = if health {
        format!("{subject}/health?latest=true")
    } else {
        format!("{subject}/measurements?overview=true&latest=true")
    };
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let mut account = fixture.account.clone().into_active_model();
    let key = format!("body_weight:{}", fixture.minor.portable_id);
    let mut preferences = fixture.account.preferences.clone();
    preferences["weight_trends"][key.as_str()] =
        json!({"display":"readings_and_average","period":"rolling_7d"});
    account.preferences = Set(preferences);
    let visible = account.update(&fixture.admin).await.unwrap();
    let admin = fixture.admin.clone();
    let (server, armed) = change_after_query(&app, "\"measurements\"", async move || {
        let mut hidden = visible.clone().into_active_model();
        let mut preferences = visible.preferences.clone();
        preferences["weight_trends"][key.as_str()]["display"] = json!("direction_only");
        hidden.preferences = Set(preferences);
        hidden.update(&admin).await.unwrap();
    })
    .await;
    let first = page_html(&server, &path, &cookie).await;
    assert!(first.contains("53.72"));
    armed.store(true, Ordering::SeqCst);
    let request = server.get(&path).add_header("cookie", cookie.as_str());
    let changed = if fragment {
        request
            .add_header("x-medtracker-health-overview", "section")
            .await
    } else {
        request.await
    };
    if fragment {
        assert!(changed.text().contains("data-health-overview"));
        assert!(!changed.text().contains("<html"));
    }
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(
        changed.status_code(),
        if health {
            StatusCode::OK
        } else {
            StatusCode::CONFLICT
        }
    );
    assert!(!changed.text().contains("53.72"));
    let current = page_html(&server, &path, &cookie).await;
    assert!(current.contains(if health {
        "data-health-overview"
    } else {
        "data-measurement-catalogue"
    }));
    assert!(!current.contains("53.72"));
    drop(server);
    app.close().await;
}

async fn check_fallback_carer_access(redisplay: bool) {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let id = carer(fixture, 0).await;
    let path = format!(
        "{}/carer_relationships",
        person_path(fixture, fixture.minor.id)
    );
    let slug = &fixture.household.slug;
    let encoded = path.replacen(
        slug,
        &format!("%{:02X}{}", slug.as_bytes()[0], &slug[1..]),
        1,
    );
    let action = format!("{path}/{id}/remove");
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let link = carer_relationships::Entity::find_by_id(id)
        .one(&fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let admin = fixture.admin.clone();
    let (server, armed) = change_after_query(
        &app,
        "ORDER BY \"carer_relationships\".\"id\"",
        async move || {
            let mut inactive = link.clone().into_active_model();
            inactive.active = Set(false);
            inactive.update(&admin).await.unwrap();
        },
    )
    .await;
    let public = app.context.config.server.full_url();
    let url = url::Url::parse(&public).unwrap();
    let authority = &url[url::Position::BeforeHost..url::Position::AfterPort];
    let initial = server
        .get(&path)
        .add_header("host", authority)
        .add_header("cookie", cookie.as_str())
        .await;
    let mut cookie = cookie;
    for value in initial.headers().get_all(header::SET_COOKIE) {
        if let Some(pair) = value.to_str().unwrap().split(';').next()
            && !pair.ends_with('=')
        {
            cookie.push_str("; ");
            cookie.push_str(pair);
        }
    }
    let html = initial.text();
    assert!(html.contains(&action));
    let form = scraper::Html::parse_document(&html);
    let field = scraper::Selector::parse(&format!(
        r#"form[action="{action}"] input[name=authenticity_token]"#
    ))
    .unwrap();
    let token = form
        .select(&field)
        .next()
        .unwrap()
        .attr("value")
        .unwrap()
        .to_owned();
    assert!(!token.is_empty());
    let request = || {
        if redisplay {
            server
                .post(&action)
                .add_header("sec-fetch-site", "same-origin")
                .add_header("host", authority)
                .add_header("origin", public.trim_end_matches('/'))
                .form(&[("authenticity_token", token.as_str()), ("version", "stale")])
                .add_header("cookie", cookie.as_str())
        } else {
            server.get(&encoded).add_header("cookie", cookie.as_str())
        }
    };
    let first = request().await;
    assert!(
        first.text().contains(&action),
        "status {:?}, body length {}, form error {}",
        first.status_code(),
        first.as_bytes().len(),
        first.text().contains("person-carer-error")
    );
    if redisplay {
        assert_eq!(first.status_code(), StatusCode::CONFLICT);
        assert!(first.text().contains("person-carer-error"));
        assert!(
            carer_relationships::Entity::find_by_id(id)
                .one(&fixture.admin)
                .await
                .unwrap()
                .unwrap()
                .active
        );
    }
    armed.store(true, Ordering::SeqCst);
    let response = request().await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        response.status_code(),
        StatusCode::FORBIDDEN | StatusCode::NOT_FOUND | StatusCode::OK | StatusCode::CONFLICT
    ));
    assert!(!response.text().contains(&action));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encoded_carer_page_rechecks_active_relationships() {
    check_fallback_carer_access(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn carer_error_redisplay_rechecks_active_relationships() {
    check_fallback_carer_access(true).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn catalogue_rechecks_chart_only_readings_beyond_the_history_page() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let token = app.token().await;
    for i in 0..21 {
        weight(&app, &token, i).await;
    }
    let api = format!(
        "{}/api/v1/households/{}/measurements",
        app.origin, fixture.household.id
    );
    let id = uuid::Uuid::new_v4();
    let date = chrono::Utc::now().date_naive() - chrono::Duration::days(22);
    let at = format!("{date}T12:00:00Z");
    let created = app
        .client
        .post(&api)
        .bearer_auth(&token)
        .json(&json!({"measurement":{
            "portable_id":id,"person_id":fixture.minor.portable_id,
            "kind":"body_weight","time_zone":"Europe/London","observed_at":at,
            "components":[{"code":"mass","value":"62.34","unit":"kg"}],
            "note":"Outside visible history"
        }}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status().as_u16(), 201);
    let etag = created.headers()["etag"].clone();
    let path = format!(
        "{}/measurements?catalogue=true&kind=body_weight",
        person_path(fixture, fixture.minor.id)
    );
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let client = app.client.clone();
    let (server, armed) = change_after_query(&app, "account_avatars", async move || {
        let changed = client
            .patch(format!("{api}/{id}"))
            .bearer_auth(&token)
            .header("if-match", etag.clone())
            .json(&json!({"measurement":{
                "kind":"body_weight","time_zone":"Europe/London","observed_at":at,
                "components":[{"code":"mass","value":"60.12","unit":"kg"}]
            }}))
            .send()
            .await
            .unwrap();
        assert_eq!(changed.status().as_u16(), 200);
    })
    .await;
    let html = page_html(&server, &path, &cookie).await;
    assert!(html.contains("62.34 kg"));
    assert!(!html.contains("Outside visible history"));
    armed.store(true, Ordering::SeqCst);
    let response = server
        .get(&path)
        .add_header("cookie", cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        response.status_code(),
        StatusCode::FORBIDDEN | StatusCode::NOT_FOUND | StatusCode::CONFLICT
    ));
    assert!(!response.text().contains("62.34 kg"));
    let retry = page_html(&server, &path, &cookie).await;
    assert!(retry.contains("60.12 kg"));
    assert!(!retry.contains("62.34 kg"));
    drop(server);
    app.close().await;
}
