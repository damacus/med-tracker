use super::*;
use loco_rs::TestServer;
use med_tracker::models::_entities::medications;
use sea_orm::TransactionTrait;

fn path(fixture: &Fixture, item: &medications::Model) -> String {
    format!(
        "/households/{}/medications/{}",
        fixture.household.slug, item.id
    )
}

async fn results(server: &TestServer, fixture: &Fixture, cookie: &str, query: &str) -> Vec<Value> {
    let [html, json, _] = routes(fixture);
    let encoded = query.replace(' ', "%20");
    let html = page_html(server, &format!("{html}?q={encoded}"), cookie).await;
    let json = page_html(server, &format!("{json}?q={encoded}"), cookie).await;
    let response: Value = serde_json::from_str(&json).unwrap();
    let rows = response["results"].as_array().unwrap();
    let links = rows
        .iter()
        .map(|row| row["path"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_links(&html, &response, query, &links);
    assert!(rows.len() <= 12);
    rows.clone()
}

async fn coded(fixture: &Fixture, name: &str, barcode: &str, dmd: &str) -> medications::Model {
    let mut item = fixture
        .medication(name, Decimal::TEN)
        .await
        .into_active_model();
    item.barcode = Set(Some(barcode.into()));
    item.dmd_code = Set(Some(dmd.into()));
    item.update(&fixture.admin).await.unwrap()
}

async fn aliased(fixture: &Fixture, name: &str, alias: &str) -> medications::Model {
    let mut item = fixture
        .medication(name, Decimal::TEN)
        .await
        .into_active_model();
    item.friendly_name = Set(Some(alias.into()));
    item.update(&fixture.admin).await.unwrap()
}

#[tokio::test]
async fn health_shortcuts_open_the_signed_in_persons_readings() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let base = format!(
        "/households/{}/people/{}",
        fixture.household.slug, fixture.adult.id
    );
    let record = format!("{base}/measurements?record=true&kind=blood_pressure&locale=en");
    for query in [
        "blood pressure",
        "BP",
        "blood pressure recording",
        "record bp",
    ] {
        let rows = results(&server, fixture, &cookie, query).await;
        assert_eq!(rows[0]["title"], "Record blood pressure");
        assert_eq!(rows[0]["path"], record);
        assert!(
            rows[0]["subtitle"]
                .as_str()
                .unwrap()
                .contains("Synthetic adult")
        );
    }
    let form = page_html(&server, &record, &cookie).await;
    assert!(form.contains("data-reading-photo"));
    let history = format!("/profile/care-history/{}", fixture.adult.id);
    for (query, target) in [
        ("care history", history.clone()),
        (
            "referrals",
            format!(
                "{history}/referrals?household={}&locale=en",
                fixture.household.slug
            ),
        ),
    ] {
        let rows = results(&server, fixture, &cookie, query).await;
        assert_eq!(rows[0]["path"], target);
        page_html(&server, &target, &cookie).await;
    }
    for (query, target) in [
        ("health", "health?locale=en"),
        ("measurements", "measurements?overview=true&locale=en"),
        ("conditions", "conditions?locale=en"),
        ("health events", "health_events?locale=en"),
        (
            "record pulse",
            "measurements?record=true&kind=pulse&locale=en",
        ),
        ("weight history", "measurements/trend?locale=en"),
        (
            "blood pressure history",
            "measurements?catalogue=true&kind=blood_pressure&locale=en",
        ),
    ] {
        let rows = results(&server, fixture, &cookie, query).await;
        assert_eq!(rows[0]["path"], format!("{base}/{target}"), "{query}");
        page_html(&server, rows[0]["path"].as_str().unwrap(), &cookie).await;
    }
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn exact_visible_strength_beats_a_raw_match_with_a_conflicting_display_name() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let query = "Velira 10 mg";
    let conflict = aliased(fixture, query, "Velira 1 mg").await;
    let target = aliased(fixture, "Velira ten milligrams", query).await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let rows = results(&server, fixture, &cookie, query).await;
    assert_eq!(rows[0]["path"], path(fixture, &target));
    assert_eq!(rows[0]["title"], query);
    assert!(
        rows.iter()
            .any(|row| row["path"] == path(fixture, &conflict))
    );
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn a_hidden_numeric_name_cannot_displace_a_visible_strength() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let visible = fixture
        .medication("Velira 10 mg tablet", Decimal::TEN)
        .await;
    aliased(fixture, "Velira 10 mg", "Velira 1 mg").await;
    aliased(fixture, "Velira 10mg tablet", "Velira 1 mg tablet").await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for query in ["Velira 10 mg", "Velira 10mg tablet"] {
        let rows = results(&server, fixture, &cookie, query).await;
        assert_eq!(rows[0]["path"], path(fixture, &visible));
    }
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn exact_identifier_precedes_an_identical_numeric_medicine_name() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let query = "0083196";
    let literal = fixture.medication(query, Decimal::TEN).await;
    let target = coded(fixture, "Velira", query, "7014238").await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let rows = results(&server, fixture, &cookie, query).await;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["path"], path(fixture, &target));
    assert_eq!(rows[1]["path"], path(fixture, &literal));
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn exact_command_precedes_an_identical_medicine_alias() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let query = "Inventory";
    let item = aliased(fixture, "Velira", query).await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let rows = results(&server, fixture, &cookie, query).await;
    assert_eq!(rows[0]["type"], "command");
    assert_eq!(
        rows[0]["path"],
        format!("/households/{}/medications", fixture.household.slug)
    );
    assert!(rows.iter().any(|row| row["path"] == path(fixture, &item)));
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn exact_name_survives_twelve_earlier_partial_names() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    for i in 0..12 {
        fixture
            .medication(&format!("Alba Velira {i:02}"), Decimal::TEN)
            .await;
    }
    let target = fixture.medication("Velira", Decimal::TEN).await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let rows = results(&server, fixture, &cookie, "veLIra").await;
    assert_eq!(rows.len(), 12);
    assert_eq!(rows[0]["path"], path(fixture, &target));
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn exact_recorded_name_beats_prefix_and_assignment_while_displaying_alias() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let prefix = fixture.medication("Zyvala drops", Decimal::TEN).await;
    let mut item = fixture
        .medication("Zyvala", Decimal::TEN)
        .await
        .into_active_model();
    item.friendly_name = Set(Some("Evening".into()));
    let target = item.update(&fixture.admin).await.unwrap();
    fixture.personal_assignment(prefix.id, 2).await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let rows = results(&server, fixture, &cookie, "zyvala").await;
    assert!(rows.iter().any(|r| r["type"] == "person_medication"));
    assert_eq!(rows[0]["path"], path(fixture, &target));
    assert_eq!(rows[0]["title"], "Evening");
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn complete_codes_are_literal_and_take_priority_over_partial_matches() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let shorter = coded(fixture, "Alba", "83112", "72844").await;
    let partial = coded(fixture, "Beryl", "90083112", "10072844").await;
    let target = coded(fixture, "Zanivel", "0083112", "0072844").await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for (query, expected) in [
        ("83112", &shorter),
        ("72844", &shorter),
        ("0083112", &target),
        ("0072844", &target),
    ] {
        let rows = results(&server, fixture, &cookie, query).await;
        assert_eq!(rows[0]["path"], path(fixture, expected));
        assert!(rows.iter().any(|r| r["path"] == path(fixture, &partial)));
    }
    assert!(
        results(&server, fixture, &cookie, "0083113")
            .await
            .is_empty()
    );
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn duplicate_identifiers_keep_distinct_destinations_in_title_order() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let later = coded(fixture, "Zalora lot B", "0012345", "7689123").await;
    let earlier = coded(fixture, "Zalora lot A", "0012346", "7689123").await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let rows = results(&server, fixture, &cookie, "7689123").await;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["path"], path(fixture, &earlier));
    assert_eq!(rows[1]["path"], path(fixture, &later));
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn missing_mg_space_only_matches_a_complete_recorded_name_after_literal_matches() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let recorded = "Velira 0.5 mg liquid";
    let compact = "Velira 0.5mg liquid";
    let target = fixture.medication(recorded, Decimal::TEN).await;
    for name in [
        "Velira 5 mg liquid",
        "Velira 0.5 mcg liquid",
        "Velira 0.5 mg capsule",
        "Velira 0.5 mg liquid XR",
        "Other Velira 0.5 mg liquid",
        "Velira 0.5 mg liquid concentrate",
        "Zyvala 0.8mg liquid",
    ] {
        fixture.medication(name, Decimal::TEN).await;
    }
    coded(fixture, "Alba", "008312", "774123").await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for query in [
        "Velira 0.5mg",
        "0.5mg liquid",
        "Velira 0.5mcg liquid",
        "Velira 0.50mg liquid",
        "Velira 0.5mg tablet",
        "Zyvala 0.8 mg liquid",
        "008312mg",
        "774123mg",
    ] {
        assert!(results(&server, fixture, &cookie, query).await.is_empty());
    }
    let rows = results(&server, fixture, &cookie, compact).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["path"], path(fixture, &target));
    assert_eq!(rows[0]["title"], recorded);

    let literal = fixture.medication(compact, Decimal::TEN).await;
    let rows = results(&server, fixture, &cookie, compact).await;
    assert_eq!(rows[0]["path"], path(fixture, &literal));
    for alternative in &rows[1..] {
        assert_eq!(alternative["path"], path(fixture, &target));
        assert_eq!(alternative["title"], recorded);
        assert!(alternative["score"].as_i64().unwrap() < rows[0]["score"].as_i64().unwrap());
    }
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn hidden_matches_and_rolled_back_renames_do_not_change_creator_results() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let target = coded(fixture, "Zyphora", "0053219", "7319045").await;
    become_member(fixture).await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let original = results(&server, fixture, &cookie, "0053219").await;
    assert_eq!(original.len(), 1);
    assert_eq!(original[0]["path"], path(fixture, &target));
    for i in 0..13 {
        let hidden = fixture
            .medication(&format!("Alba {i:02}"), Decimal::TEN)
            .await;
        let mut hidden = hidden.into_active_model();
        hidden.created_by_membership_id = Set(None);
        hidden.barcode = Set(Some(format!("9{i:02}0053219")));
        hidden.dmd_code = Set(Some("7319045".into()));
        hidden.update(&fixture.admin).await.unwrap();
    }
    assert_eq!(
        results(&server, fixture, &cookie, "0053219").await,
        original
    );
    assert_eq!(
        results(&server, fixture, &cookie, "7319045").await,
        original
    );
    let transaction = fixture.admin.begin().await.unwrap();
    let mut item = target.into_active_model();
    item.name = Set(Some("RollbackOnly".into()));
    item.update(&transaction).await.unwrap();
    transaction.rollback().await.unwrap();
    assert!(
        results(&server, fixture, &cookie, "RollbackOnly")
            .await
            .is_empty()
    );
    assert_eq!(
        results(&server, fixture, &cookie, "0053219").await,
        original
    );
    close_page_server(boot, server, app).await;
}
