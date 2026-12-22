use super::*;
use crate::signed_in_page::{
    ActorChange, SessionWait, assert_actor_change_denied, assert_session_change_denied,
    change_after_query,
};
use sha2::{Digest, Sha256};
use std::sync::atomic::Ordering;

#[tokio::test]
async fn permission_version_drift_after_actor_lookup_denies_every_route() {
    for index in 0..3 {
        let app = Application::new_single_connection(None).await;
        let url = &routes(&app.fixture)[index];
        let slug = app.fixture.household.slug.clone();
        assert_actor_change_denied(app, url, &slug, ActorChange::ChangePermissions).await;
    }
}

#[tokio::test]
async fn session_expiry_during_lock_wait_denies_inventory() {
    let app = Application::new().await;
    let [medications, ..] = routes(&app.fixture);
    assert_session_change_denied(app, &medications, "Synthetic tablets", SessionWait::Expiry).await;
}

#[tokio::test]
async fn explicit_household_and_consent_stay_current_without_switching_the_session() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let selected = fixture.foreign_household().await;
    let foreign = selected.medication("Foreign stock", Decimal::TEN).await;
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
    let [medications, locations, navigation] = routes(fixture);
    let digest = hex::encode(Sha256::digest(fixture.account.email.as_bytes()));
    for enabled in [true, false] {
        let mut account = fixture.account.clone().into_active_model();
        account.preferences = Set(json!({"gravatar_enabled": enabled}));
        account.update(&fixture.admin).await.unwrap();
        let inventory = page_html(&server, &medications, &cookie).await;
        let places = page_html(&server, &locations, &cookie).await;
        let json = page_html(&server, &navigation, &cookie).await;
        for body in [&inventory, &places, &json] {
            assert_eq!(body.contains(&digest), enabled);
        }
        assert_list(
            &inventory,
            &medications,
            "inventory",
            &[fixture.medication.id],
        );
        assert!(!inventory.contains("Foreign stock"));
        let foreign_option = Selector::parse(&format!(
            "#inventory-location option[value='{}']",
            foreign.location_id
        ))
        .unwrap();
        assert!(
            Html::parse_document(&inventory)
                .select(&foreign_option)
                .next()
                .is_none()
        );
        assert_list(&places, &locations, "locations", &[fixture.location.id]);
        assert_navigation(&json, fixture, true, Some(selected.household.id));
        assert_eq!(
            fixture_browser_session(&app).await.active_household_id,
            Some(selected.household.id)
        );
    }
    let mut revoked = fixture.membership.clone().into_active_model();
    revoked.status = Set("revoked".into());
    revoked.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
    revoked.update(&fixture.admin).await.unwrap();
    for url in routes(fixture) {
        let denied = server.get(&url).add_header("cookie", cookie.as_str()).await;
        assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
        assert!(!denied.text().as_str().contains(&fixture.household.slug));
        assert!(!denied.text().as_str().contains("Foreign stock"));
    }
    selected.close().await;
    close_page_server(boot, server, app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stock_adjustment_during_member_read_preserves_access_and_refreshes_on_next_get() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let admin = fixture.admin.clone();
    let mut member = fixture.membership.clone().into_active_model();
    member.role = Set("member".into());
    member.update(&admin).await.unwrap();
    let [url, ..] = routes(fixture);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let medicine = fixture.medication.clone();
    let (server, armed) = change_after_query(&app, "FROM \"medications\"", async move || {
        let mut adjusted = medicine.clone().into_active_model();
        adjusted.current_supply = Set(Some(Decimal::new(9, 0)));
        adjusted.updated_at = Set(medicine.updated_at + chrono::Duration::seconds(1));
        adjusted.update(&admin).await.unwrap();
    })
    .await;
    let initial = page_html(&server, &url, &cookie).await;
    assert!(initial.contains("10 tablets"));
    armed.store(true, Ordering::SeqCst);
    let during = page_html(&server, &url, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_list(&during, &url, "inventory", &[fixture.medication.id]);
    let changed = page_html(&server, &url, &cookie).await;
    assert!(changed.contains("9 tablets"));
    assert!(!changed.contains("10 tablets"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn suspension_during_member_read_does_not_disclose_cards_or_filter_categories() {
    for filtered in [false, true] {
        let app = Application::new().await;
        let fixture = &app.fixture;
        let admin = fixture.admin.clone();
        let mut member = fixture.membership.clone().into_active_model();
        member.role = Set("member".into());
        member.update(&admin).await.unwrap();
        let mut assignment = fixture.assignment.clone().into_active_model();
        assignment.person_id = Set(fixture.minor.id);
        assignment.update(&admin).await.unwrap();
        let mut medicine = fixture.medication.clone().into_active_model();
        medicine.created_by_membership_id = Set(None);
        medicine.category = Set(Some("restricted".into()));
        medicine.update(&admin).await.unwrap();
        let visible = fixture.medication("Other stock", Decimal::TEN).await;
        let [mut url, ..] = routes(fixture);
        if filtered {
            url.push_str(&format!("?location_id={}", visible.location_id));
        }
        let cookie = platform::fixture_session(&app, fixture.account.id).await;
        let participant = fixture.minor_membership.clone();
        let (server, armed) = change_after_query(&app, "FROM \"medications\"", async move || {
            let mut suspended = participant.clone().into_active_model();
            suspended.status = Set("suspended".into());
            suspended.update(&admin).await.unwrap();
        })
        .await;
        let initial = page_html(&server, &url, &cookie).await;
        assert_eq!(initial.contains("Synthetic tablets"), !filtered);
        assert!(initial.contains("restricted"));
        armed.store(true, Ordering::SeqCst);
        let denied = server.get(&url).add_header("cookie", cookie.as_str()).await;
        assert!(!armed.load(Ordering::SeqCst));
        assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
        assert!(!denied.text().as_str().contains("Synthetic tablets"));
        assert!(!denied.text().as_str().contains("restricted"));
        let changed = page_html(&server, &url, &cookie).await;
        assert!(changed.contains("Other stock"));
        assert!(!changed.contains("Synthetic tablets"));
        assert!(!changed.contains("restricted"));
        drop(server);
        app.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn suspension_after_move_history_read_blocks_a_notice_outside_the_location_filter() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let admin = fixture.admin.clone();
    let source = fixture.location.id;
    let moved_id = fixture.medication.id;
    let other = fixture.medication("Other stock", Decimal::TEN).await;
    let destination = other.location_id;
    let mut remaining = other.into_active_model();
    remaining.location_id = Set(source);
    remaining.category = Set(Some("Analgesic".into()));
    let remaining = remaining.update(&admin).await.unwrap();
    let mut assignment = fixture.assignment.clone().into_active_model();
    assignment.person_id = Set(fixture.minor.id);
    assignment.update(&admin).await.unwrap();
    let mut medicine = fixture.medication.clone().into_active_model();
    medicine.created_by_membership_id = Set(None);
    medicine.update(&admin).await.unwrap();
    let moved = app
        .client
        .patch(format!(
            "{}/api/v1/households/{}/medications/{moved_id}",
            app.origin, fixture.household.id
        ))
        .bearer_auth(app.token().await)
        .json(&json!({"medication": {"location_id": destination, "category": "Analgesic"}}))
        .send()
        .await
        .unwrap();
    Application::assert_status(moved, 200).await;

    let mut member = fixture.membership.clone().into_active_model();
    member.role = Set("member".into());
    member.update(&admin).await.unwrap();
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let [inventory, ..] = routes(fixture);
    let url = format!(
        "{inventory}?location_id={source}&moved_id={moved_id}&moved_from={source}&moved_to={destination}"
    );
    let participant = fixture.minor_membership.clone();
    let (server, armed) = change_after_query(&app, "FROM \"versions\"", async move || {
        let mut suspended = participant.clone().into_active_model();
        suspended.status = Set("suspended".into());
        suspended.update(&admin).await.unwrap();
    })
    .await;
    let assert_remaining = |html: &str| {
        let document = Html::parse_document(html);
        let cards = Selector::parse("#medications article a").unwrap();
        assert_eq!(
            document
                .select(&cards)
                .map(|link| link.attr("href").unwrap())
                .collect::<Vec<_>>(),
            [format!(
                "{inventory}/{}?filter_location_id={source}",
                remaining.id
            )]
        );
        let categories = Selector::parse("#inventory-category option").unwrap();
        assert_eq!(
            document
                .select(&categories)
                .map(|option| option.attr("value").unwrap())
                .collect::<Vec<_>>(),
            ["", "Analgesic"]
        );
    };
    let initial = page_html(&server, &url, &cookie).await;
    assert_remaining(&initial);
    assert!(initial.contains("Moved Synthetic tablets from "));
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(&url).add_header("cookie", cookie.as_str()).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().as_str().contains("Synthetic tablets"));
    let changed = page_html(&server, &url, &cookie).await;
    assert_remaining(&changed);
    assert!(!changed.contains("Synthetic tablets"));
    drop(server);
    app.close().await;
}
