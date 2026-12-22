use super::*;
use sea_orm::sea_query::ExprTrait;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[tokio::test]
async fn episode_get_uses_route_scope_without_switching_the_session() {
    let app = Application::new().await;
    let selected = app.fixture.foreign_household().await;
    let now = chrono::Utc::now().naive_utc();
    household_memberships::ActiveModel {
        person_id: Set(app.fixture.adult.id),
        household_id: Set(selected.household.id),
        role: Set("member".into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&app.fixture.admin)
    .await
    .unwrap();
    let token = app.token().await;
    let episode = journal_episode(&app, app.fixture.adult.id, &token).await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let mut session = fixture_browser_session(&app).await.into_active_model();
    session.active_household_id = Set(Some(selected.household.id));
    session.update(&app.fixture.admin).await.unwrap();
    let (boot, server) = boot_episode_server(&app).await;
    let html = episode_html(&server, &episode, &cookie).await;
    assert!(html.contains("Synthetic episode journal"));
    let document = scraper::Html::parse_document(&html);
    let navigation = scraper::Selector::parse("body[data-navigation-ready=true]").unwrap();
    assert_eq!(
        document
            .select(&navigation)
            .next()
            .unwrap()
            .attr("data-navigation-household"),
        Some(app.fixture.household.slug.as_str())
    );
    let options = scraper::Selector::parse("[data-household-options] form").unwrap();
    let current = scraper::Selector::parse("button[aria-current=true]").unwrap();
    let input = scraper::Selector::parse("input[name=household_id]").unwrap();
    let mut seen = std::collections::HashSet::new();
    for form in document.select(&options) {
        let value = form.select(&input).next().unwrap().attr("value").unwrap();
        let id = value.parse::<i64>().unwrap();
        assert_eq!(
            form.select(&current).next().is_some(),
            id == app.fixture.household.id
        );
        seen.insert(id);
    }
    assert_eq!(
        seen,
        [app.fixture.household.id, selected.household.id].into()
    );
    assert_eq!(
        fixture_browser_session(&app).await.active_household_id,
        Some(selected.household.id)
    );
    selected.close().await;
    close_episode_server(boot, server, app).await;
}

async fn guardian_episode(app: &Application) -> (i64, String) {
    let token = app.token().await;
    let created = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/people",
            app.origin, app.fixture.household.id
        ))
        .bearer_auth(&token)
        .json(&json!({"person": {
            "name": "Synthetic guarded child", "person_type": "minor",
            "date_of_birth": "2020-01-01", "has_capacity": false,
            "initial_guardian_declaration": true
        }}))
        .send()
        .await
        .unwrap();
    let child = Application::assert_status(created, 201).await["data"]["id"]
        .as_i64()
        .unwrap();
    (child, journal_episode(app, child, &token).await)
}

enum Change {
    GravatarOptOut,
    MembershipRevocation,
}

async fn lock_declaration(app: &Application, child: i64) -> DatabaseTransaction {
    let admin = &app.fixture.admin;
    let held = admin.begin().await.unwrap();
    let declaration = Query::select()
        .column("id")
        .from("guardian_declarations")
        .and_where(Expr::col("subject_person_id").eq(child))
        .and_where(Expr::col("guardian_person_id").eq(app.fixture.adult.id))
        .lock_exclusive()
        .to_owned();
    held.query_one_raw(held.get_database_backend().build(&declaration))
        .await
        .unwrap()
        .expect("the child's guardian declaration exists");
    held
}

async fn change_while_waiting(app: &Application, held: DatabaseTransaction, change: Change) {
    wait_for_share(
        &app.fixture.admin,
        &held,
        "%guardian_declarations%FOR SHARE%",
    )
    .await;
    match change {
        Change::GravatarOptOut => {
            let mut account = app.fixture.account.clone().into_active_model();
            account.preferences = Set(json!({"gravatar_enabled": false}));
            account.update(&held).await.unwrap();
        }
        Change::MembershipRevocation => {
            let mut member = app.fixture.membership.clone().into_active_model();
            member.status = Set("revoked".into());
            member.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
            member.update(&held).await.unwrap();
        }
    }
    held.commit().await.unwrap();
}

#[tokio::test]
async fn episode_get_rechecks_consent_and_membership_after_guardian_wait() {
    let app = Application::new().await;
    let (child, episode) = guardian_episode(&app).await;
    let mut account = app.fixture.account.clone().into_active_model();
    account.preferences = Set(json!({"gravatar_enabled": true}));
    account.update(&app.fixture.admin).await.unwrap();
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_episode_server(&app).await;
    let initial = episode_html(&server, &episode, &cookie).await;
    use sha2::Digest as _;
    let digest = hex::encode(sha2::Sha256::digest(app.fixture.account.email.as_bytes()));
    assert!(initial.as_str().contains(&digest));
    assert!(initial.contains("End episode"));

    let request = || server.get(&episode).add_header("cookie", cookie.as_str());
    let held = lock_declaration(&app, child).await;
    let (opted_out, ()) = tokio::join!(
        request(),
        change_while_waiting(&app, held, Change::GravatarOptOut)
    );
    assert_eq!(opted_out.status_code(), StatusCode::OK);
    let held = lock_declaration(&app, child).await;
    let (denied, ()) = tokio::join!(
        request(),
        change_while_waiting(&app, held, Change::MembershipRevocation)
    );
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().as_str().contains("Synthetic episode journal"));
    assert!(opted_out.text().as_str().contains("End episode"));
    assert!(!opted_out.text().as_str().contains(&digest));

    close_episode_server(boot, server, app).await;
}

async fn change_after_portraits(
    app: &Application,
    change: impl AsyncFn() + Send + Sync + 'static,
) -> (TestServer, Arc<AtomicBool>) {
    let armed = Arc::new(AtomicBool::new(false));
    let pending = Arc::clone(&armed);
    let mut context = app.context.clone();
    context.db.set_metric_callback(move |info| {
        if !info.statement.sql.contains("account_avatars") || !pending.swap(false, Ordering::SeqCst)
        {
            return;
        }
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                tokio::time::timeout(Duration::from_secs(3), change())
                    .await
                    .expect(
                        "the concurrent change must complete before the final disclosure check",
                    );
            })
        });
    });
    let boot = loco_rs::boot::run_app::<med_tracker::app::App>(&StartMode::ServerOnly, context)
        .await
        .unwrap();
    let router = boot
        .router
        .unwrap()
        .layer(axum::Extension(axum::extract::ConnectInfo(
            std::net::SocketAddr::from(([127, 0, 0, 1], 1234)),
        )));
    let server = TestServer::builder()
        .mock_transport()
        .build(router)
        .unwrap();
    (server, armed)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn episode_get_rechecks_the_guardian_link_after_loading_portraits() {
    use med_tracker::models::entities::carer_relationship;

    let app = Application::new().await;
    let (child, episode) = guardian_episode(&app).await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let admin = app.fixture.admin.clone();
    let link = carer_relationship::Entity::find()
        .filter(carer_relationship::Column::HouseholdId.eq(app.fixture.household.id))
        .filter(carer_relationship::Column::CarerId.eq(app.fixture.adult.id))
        .filter(carer_relationship::Column::PatientId.eq(child))
        .filter(carer_relationship::Column::Active.eq(true))
        .one(&admin)
        .await
        .unwrap()
        .unwrap();
    let (server, armed) = change_after_portraits(&app, async move || {
        let mut changed = link.clone().into_active_model();
        changed.active = Set(false);
        changed.update(&admin).await.unwrap();
    })
    .await;
    let initial = episode_html(&server, &episode, &cookie).await;
    assert!(initial.contains("End episode"));
    armed.store(true, Ordering::SeqCst);
    let changed = episode_html(&server, &episode, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(changed.contains("Synthetic episode journal"));
    assert!(!changed.contains("End episode"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn episode_get_rechecks_the_depicted_adults_gravatar_consent_after_portraits() {
    use sha2::{Digest, Sha256};

    let app = Application::new().await;
    let subject = app.fixture.foreign_household().await;
    assert_ne!(subject.account.id, app.fixture.account.id);
    let admin = app.fixture.admin.clone();
    let now = chrono::Utc::now().naive_utc();
    household_memberships::ActiveModel {
        household_id: Set(app.fixture.household.id),
        person_id: Set(subject.account.person_id),
        role: Set("member".into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&admin)
    .await
    .unwrap();
    let mut actor = app.fixture.account.clone().into_active_model();
    actor.preferences = Set(json!({"gravatar_enabled": true}));
    actor.update(&admin).await.unwrap();
    let mut depicted = subject.account.clone().into_active_model();
    depicted.preferences = Set(json!({"gravatar_enabled": "1"}));
    let opted_in = depicted.update(&admin).await.unwrap();
    let actor_digest = hex::encode(Sha256::digest(app.fixture.account.email.as_bytes()));
    let subject_digest = hex::encode(Sha256::digest(subject.account.email.as_bytes()));
    let token = app.token().await;
    let episode = journal_episode(&app, subject.account.person_id, &token).await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (server, armed) = change_after_portraits(&app, async move || {
        let mut account = opted_in.clone().into_active_model();
        account.preferences = Set(json!({"gravatar_enabled": false}));
        account.update(&admin).await.unwrap();
    })
    .await;
    let initial = episode_html(&server, &episode, &cookie).await;
    let image = scraper::Selector::parse("#main img[data-avatar-image]").unwrap();
    assert!(
        scraper::Html::parse_document(&initial)
            .select(&image)
            .any(|img| img
                .attr("src")
                .is_some_and(|src| src.contains(&subject_digest)))
    );
    assert!(initial.as_str().contains(&actor_digest));
    armed.store(true, Ordering::SeqCst);
    let changed = episode_html(&server, &episode, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(changed.contains("Synthetic episode journal"));
    assert!(changed.as_str().contains(&actor_digest));
    assert!(!changed.as_str().contains(&subject_digest));
    drop(server);
    subject.close().await;
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn episode_get_rechecks_ai_consent_after_loading_portraits() {
    let mut app = Application::new().await;
    let token = app.token().await;
    let episode = journal_episode(&app, app.fixture.adult.id, &token).await;
    let update = add_episode_update(&app, &episode_entries(&app, &episode), &token, 0).await;
    let entry_id = update
        .anchor
        .strip_prefix("entry-")
        .unwrap()
        .parse()
        .unwrap();
    let (port, calls) = med2_ai_gated_server(None, entry_id, 0);
    let settings = app.context.config.settings.as_mut().unwrap();
    settings["ai_health_summaries"] = json!({"enabled": true});
    settings["ai_medication_help"] = json!({
        "enabled": false, "provider": "openai", "api_key": "synthetic-ai-key",
        "model": "gpt-4o", "api_base_url": format!("http://127.0.0.1:{port}/v1/")
    });
    let admin = app.fixture.admin.clone();
    let mut household = app.fixture.household.clone().into_active_model();
    household.subscription_plan = Set("family_plus".into());
    household.ai_suggestions_enabled = Set(true);
    let enabled = household.update(&admin).await.unwrap();
    let (server, armed) = change_after_portraits(&app, async move || {
        let mut household = enabled.clone().into_active_model();
        household.ai_suggestions_enabled = Set(false);
        household.update(&admin).await.unwrap();
    })
    .await;
    let id = episode.rsplit('/').next().unwrap();
    let generated = server
        .post(&format!(
            "/api/v1/households/{}/health_events/{id}/ai_summary",
            app.fixture.household.id
        ))
        .add_header("authorization", format!("Bearer {token}"))
        .await;
    assert_eq!(generated.status_code(), StatusCode::OK);
    let body = generated.json::<Value>();
    let summary = body["data"]["summary_text"].as_str().unwrap();
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let initial = episode_html(&server, &episode, &cookie).await;
    assert!(initial.contains("data-ai-summary-banner"));
    assert!(initial.contains(summary));
    armed.store(true, Ordering::SeqCst);
    let changed = episode_html(&server, &episode, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(changed.contains("Synthetic episode journal"));
    assert!(!changed.contains(summary));
    assert!(!changed.contains("data-ai-summary-banner"));
    assert!(!changed.contains("/ai_summary"));
    drop(server);
    app.close().await;
}
