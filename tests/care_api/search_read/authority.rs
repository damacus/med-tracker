use super::*;
use crate::signed_in_page::{
    ActorChange, SessionWait, assert_actor_change_denied, assert_session_change_denied,
    change_after_query, fixture_browser_session,
};
use std::sync::atomic::Ordering;

fn requests(fixture: &Fixture) -> [String; 3] {
    let [html, json, labels] = routes(fixture);
    [
        format!("{html}?q=tablets"),
        format!("{json}?q=tablets"),
        labels,
    ]
}

#[tokio::test]
async fn permission_version_change_after_actor_lookup_denies_every_route() {
    for (index, expected) in ["Synthetic tablets", "Synthetic tablets", "Global search"]
        .into_iter()
        .enumerate()
    {
        let app = Application::new_single_connection(None).await;
        let url = &requests(&app.fixture)[index];
        assert_actor_change_denied(app, url, expected, ActorChange::ChangePermissions).await;
    }
}

#[tokio::test]
async fn lockout_expiry_and_revocation_deny_disclosure() {
    let app = Application::new().await;
    let [html, ..] = requests(&app.fixture);
    assert_session_change_denied(app, &html, "Synthetic tablets", SessionWait::Lockout).await;
    let app = Application::new().await;
    let [_, json, _] = requests(&app.fixture);
    assert_session_change_denied(app, &json, "Synthetic tablets", SessionWait::Expiry).await;
    let app = Application::new_single_connection(None).await;
    let [_, _, labels] = requests(&app.fixture);
    assert_actor_change_denied(app, &labels, "Global search", ActorChange::RevokeSession).await;
}

#[tokio::test]
async fn explicit_household_keeps_the_selected_session_and_rechecks_membership() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let selected = fixture.foreign_household().await;
    selected.medication("Foreign tablets", Decimal::TEN).await;
    let now = chrono::Utc::now().naive_utc();
    household_memberships::ActiveModel {
        household_id: Set(selected.household.id),
        person_id: Set(fixture.adult.id),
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
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let mut session = fixture_browser_session(&app).await.into_active_model();
    session.active_household_id = Set(Some(selected.household.id));
    session.update(&fixture.admin).await.unwrap();
    let (boot, server) = boot_page_server(&app).await;
    let urls = requests(fixture);
    for url in &urls[..2] {
        let body = page_html(&server, url, &cookie).await;
        assert!(body.contains("Synthetic tablets"));
        assert!(!body.contains("Foreign tablets"));
    }
    let locations = format!("{}?q=cabinet", routes(fixture)[1]);
    let body = page_html(&server, &locations, &cookie).await;
    let json: Value = serde_json::from_str(&body).unwrap();
    let rows = json["results"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["type"], "location");
    assert_eq!(rows[0]["title"], fixture.location.name);
    assert_eq!(
        rows[0]["path"],
        format!(
            "/households/{}/locations/{}",
            fixture.household.slug, fixture.location.id
        )
    );
    let mut revoked = fixture.membership.clone().into_active_model();
    revoked.status = Set("revoked".into());
    revoked.revoked_at = Set(Some(now));
    revoked.update(&fixture.admin).await.unwrap();
    for url in urls {
        let denied = server.get(&url).add_header("cookie", cookie.as_str()).await;
        assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
        assert!(!denied.text().as_str().contains("Synthetic tablets"));
        assert!(!denied.text().as_str().contains("Foreign tablets"));
    }
    assert_eq!(
        fixture_browser_session(&app).await.active_household_id,
        Some(selected.household.id)
    );
    selected.close().await;
    close_page_server(boot, server, app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn suspension_during_search_blocks_the_participant_and_their_medication() {
    for index in 0..2 {
        let app = Application::new().await;
        let fixture = &app.fixture;
        let admin = fixture.admin.clone();
        become_member(fixture).await;
        let mut assignment = fixture.assignment.clone().into_active_model();
        assignment.person_id = Set(fixture.minor.id);
        assignment.update(&admin).await.unwrap();
        let mut medicine = fixture.medication.clone().into_active_model();
        medicine.created_by_membership_id = Set(None);
        medicine.update(&admin).await.unwrap();
        let url = &requests(fixture)[index];
        let cookie = platform::fixture_session(&app, fixture.account.id).await;
        let participant = fixture.minor_membership.clone();
        let (server, armed) = change_after_query(&app, "FROM \"medications\"", async move || {
            let mut suspended = participant.clone().into_active_model();
            suspended.status = Set("suspended".into());
            suspended.update(&admin).await.unwrap();
        })
        .await;
        let initial = page_html(&server, url, &cookie).await;
        assert!(initial.contains("Synthetic tablets"));
        assert!(initial.contains("Synthetic minor"));
        armed.store(true, Ordering::SeqCst);
        let denied = server.get(url).add_header("cookie", cookie.as_str()).await;
        assert!(!armed.load(Ordering::SeqCst));
        assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
        let changed = page_html(&server, url, &cookie).await;
        for body in [denied.text(), changed] {
            assert!(!body.contains("Synthetic tablets"));
            assert!(!body.contains("Synthetic minor"));
        }
        drop(server);
        app.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gravatar_consent_withdrawn_during_search_removes_the_portrait_only() {
    use sha2::{Digest, Sha256};

    let app = Application::new().await;
    let fixture = &app.fixture;
    let [html, json, labels] = requests(fixture);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let digest = hex::encode(Sha256::digest(fixture.account.email.as_bytes()));
    let admin = fixture.admin.clone();
    let mut account = fixture.account.clone().into_active_model();
    account.preferences = Set(json!({"gravatar_enabled": true}));
    let enabled = account.update(&admin).await.unwrap();
    let (server, armed) =
        change_after_query(&app, r#"FROM "person_medications""#, async move || {
            let mut account = enabled.clone().into_active_model();
            account.preferences = Set(json!({"gravatar_enabled": false}));
            account.update(&admin).await.unwrap();
        })
        .await;
    assert!(page_html(&server, &html, &cookie).await.contains(&digest));
    for route in [&json, &labels] {
        assert!(!page_html(&server, route, &cookie).await.contains(&digest));
    }
    armed.store(true, Ordering::SeqCst);
    let changed = page_html(&server, &html, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(!changed.contains(&digest));
    assert!(changed.contains("Synthetic tablets"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relinking_a_visible_assignment_invalidates_the_pending_destination() {
    for index in 0..2 {
        let app = Application::new().await;
        let fixture = &app.fixture;
        let replacement = fixture.medication("Replacement liquid", Decimal::TEN).await;
        let url = &requests(fixture)[index];
        let cookie = platform::fixture_session(&app, fixture.account.id).await;
        let admin = fixture.admin.clone();
        let assignment = fixture.assignment.clone();
        let fragment = format!("#person_medication_{}", assignment.id);
        let (server, armed) =
            change_after_query(&app, r#"FROM "person_medications""#, async move || {
                let mut relinked = assignment.clone().into_active_model();
                relinked.medication_id = Set(replacement.id);
                relinked.update(&admin).await.unwrap();
            })
            .await;
        assert!(page_html(&server, url, &cookie).await.contains(&fragment));
        armed.store(true, Ordering::SeqCst);
        let denied = server.get(url).add_header("cookie", cookie.as_str()).await;
        assert!(!armed.load(Ordering::SeqCst));
        assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
        assert!(!denied.text().contains(&fragment));
        let changed = page_html(&server, url, &cookie).await;
        assert!(changed.contains("Synthetic tablets"));
        assert!(!changed.contains(&fragment));
        let replacement_url = format!("{}?q=replacement", routes(fixture)[index]);
        let current = page_html(&server, &replacement_url, &cookie).await;
        assert!(current.contains("Replacement liquid"));
        assert!(current.contains(&fragment));
        drop(server);
        app.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn retired_assignment_cannot_escape_through_a_still_visible_medicine() {
    for index in 0..2 {
        let app = Application::new().await;
        let fixture = &app.fixture;
        let url = &requests(fixture)[index];
        let cookie = platform::fixture_session(&app, fixture.account.id).await;
        let admin = fixture.admin.clone();
        let assignment = fixture.assignment.clone();
        let fragment = format!("#person_medication_{}", assignment.id);
        let (server, armed) =
            change_after_query(&app, r#"FROM "person_medications""#, async move || {
                let mut retired = assignment.clone().into_active_model();
                let now = chrono::Utc::now().naive_utc();
                retired.active = Set(false);
                retired.retired_at = Set(Some(now));
                retired.updated_at = Set(now);
                retired.update(&admin).await.unwrap();
            })
            .await;
        assert!(page_html(&server, url, &cookie).await.contains(&fragment));
        armed.store(true, Ordering::SeqCst);
        let denied = server.get(url).add_header("cookie", cookie.as_str()).await;
        assert!(!armed.load(Ordering::SeqCst));
        assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
        assert!(!denied.text().contains(&fragment));
        let changed = page_html(&server, url, &cookie).await;
        assert!(!changed.contains(&fragment));
        assert!(changed.contains("Synthetic tablets"));
        drop(server);
        app.close().await;
    }
}
