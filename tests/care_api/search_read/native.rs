use super::*;
use med_tracker::models::_entities::locations;

#[tokio::test]
async fn literal_and_unicode_names_find_locations_people_and_their_treatments() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let schedule = schedule_lifecycle::create_schedule(&app, &app.token().await).await;
    let name = r"İpek Élodie ΟΣ Rx% Rx_ Rx\";
    let mut adult = fixture.adult.clone().into_active_model();
    adult.name = Set(name.into());
    adult.update(&fixture.admin).await.unwrap();
    let mut location = fixture.location.clone().into_active_model();
    location.name = Set(format!("Cabinet {name}"));
    location.update(&fixture.admin).await.unwrap();
    become_member(fixture).await;
    let [search, results, _] = routes(fixture);
    let base = format!("/households/{}", fixture.household.slug);
    let person = format!("{base}/people/{}", fixture.adult.id);
    let assignment = format!("{person}#person_medication_{}", fixture.assignment.id);
    let scheduled = format!("{person}#schedule_{schedule}");
    let expected = [
        person,
        format!("{base}/locations/{}", fixture.location.id),
        assignment.clone(),
        scheduled.clone(),
    ];
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for query in ["i\u{307}pek", "élodie", "ος", "rx%", "rx_", r"rx\"] {
        let encoded = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("q", query)
            .finish();
        let html = page_html(&server, &format!("{search}?{encoded}"), &cookie).await;
        let json = page_html(&server, &format!("{results}?{encoded}"), &cookie).await;
        let json: Value = serde_json::from_str(&json).unwrap();
        assert_links(&html, &json, query, &expected);
        let rows = &json["results"];
        assert_eq!(rows[0]["title"], name);
        assert_eq!(rows[1]["score"], 60);
        assert_eq!(rows[2]["score"], 40);
        assert_eq!(rows[3]["score"], 40);
    }
    let html = page_html(&server, &format!("{search}?q=tablets"), &cookie).await;
    let json = page_html(&server, &format!("{results}?q=tablets"), &cookie).await;
    let json: Value = serde_json::from_str(&json).unwrap();
    assert_links(
        &html,
        &json,
        "tablets",
        &[
            format!("{base}/medications/{}", fixture.medication.id),
            assignment,
            scheduled,
        ],
    );
    assert_eq!(json["results"][0]["subtitle"], format!("Cabinet {name}"));
    assert_eq!(
        json["results"][1]["subtitle"],
        format!("{name} · non-scheduled medication")
    );
    close_page_server(boot, server, app).await;
}

async fn add_location(fixture: &Fixture, name: String) -> String {
    let now = chrono::Utc::now().naive_utc();
    let location = locations::ActiveModel {
        household_id: Set(fixture.household.id),
        name: Set(name),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await
    .unwrap();
    format!(
        "/households/{}/locations/{}",
        fixture.household.slug, location.id
    )
}

#[tokio::test]
async fn location_selection_filters_literals_before_id_limit_and_scores_after_it() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let mut expected = Vec::new();
    for index in (1..=12).rev() {
        expected.push(add_location(fixture, format!("Box {index:02} Cobalt RxA")).await);
    }
    expected.reverse();
    add_location(fixture, "Cobalt".into()).await;
    let path = add_location(fixture, r"Rx% Rx_ Rx\".into()).await;
    let [search, results, _] = routes(fixture);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for (query, encoded) in [
        ("cobalt", "cobalt"),
        ("rx%", "rx%25"),
        ("rx_", "rx_"),
        (r"rx\", "rx%5C"),
    ] {
        let html = page_html(&server, &format!("{search}?q={encoded}"), &cookie).await;
        let json = page_html(&server, &format!("{results}?q={encoded}"), &cookie).await;
        let json: Value = serde_json::from_str(&json).unwrap();
        let paths = if query == "cobalt" {
            expected.as_slice()
        } else {
            std::slice::from_ref(&path)
        };
        assert_links(&html, &json, query, paths);
    }
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn hidden_and_foreign_matches_cannot_displace_a_members_unlinked_medicine() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let foreign = fixture.foreign_household().await;
    become_member(fixture).await;
    for index in 0..13 {
        let hidden = fixture
            .medication(&format!("Juniper hidden {index:02}"), Decimal::TEN)
            .await;
        let mut stock = hidden.into_active_model();
        stock.created_by_membership_id = Set(None);
        stock.update(&fixture.admin).await.unwrap();
        foreign
            .medication(&format!("Juniper foreign {index:02}"), Decimal::TEN)
            .await;
    }
    let visible = fixture.medication("Juniper visible", Decimal::TEN).await;
    let [search, results, _] = routes(fixture);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let html = page_html(&server, &format!("{search}?q=juniper"), &cookie).await;
    let json = page_html(&server, &format!("{results}?q=juniper"), &cookie).await;
    let json: Value = serde_json::from_str(&json).unwrap();
    let path = format!(
        "/households/{}/medications/{}",
        fixture.household.slug, visible.id
    );
    assert_links(&html, &json, "juniper", &[path]);
    assert_eq!(json["results"][0]["title"], "Juniper visible");
    assert_eq!(json["results"][0]["score"], 80);
    foreign.close().await;
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn participant_matches_take_twelve_by_folded_raw_name_before_display_order() {
    for peers in [["Éclair", "éCLAIR"], ["Zinc", "zINC"]] {
        check_cutoff(peers).await;
    }
}

async fn check_cutoff(peers: [&str; 2]) {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let mut adult = fixture.adult.clone().into_active_model();
    adult.name = Set("Linden".into());
    adult.update(&fixture.admin).await.unwrap();
    let person = format!(
        "/households/{}/people/{}",
        fixture.household.slug, fixture.adult.id
    );
    let mut ties = Vec::new();
    for (position, raw, friendly) in [
        (1, "Ωmega", "A excluded"),
        (2, peers[0], "A selected"),
        (3, peers[1], "A selected"),
    ] {
        let medicine = fixture.medication(raw, Decimal::TEN).await;
        let mut stock = medicine.into_active_model();
        stock.friendly_name = Set(Some(friendly.into()));
        let stock = stock.update(&fixture.admin).await.unwrap();
        let assignment = fixture.personal_assignment(stock.id, position).await;
        if friendly == "A selected" {
            ties.push(format!("{person}#person_medication_{}", assignment.id));
        }
    }
    let mut expected = Vec::new();
    for index in (0..10).rev() {
        let medicine = fixture
            .medication(&format!("blend {index:02}"), Decimal::TEN)
            .await;
        let assignment = fixture.personal_assignment(medicine.id, index + 4).await;
        expected.push(format!("{person}#person_medication_{}", assignment.id));
    }
    expected.reverse();
    become_member(fixture).await;
    let [search, results, _] = routes(fixture);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let html = page_html(&server, &format!("{search}?q=linden"), &cookie).await;
    let json = page_html(&server, &format!("{results}?q=linden"), &cookie).await;
    let json: Value = serde_json::from_str(&json).unwrap();
    let rows = json["results"].as_array().unwrap();
    assert_eq!(rows[0]["score"], 100);
    assert_eq!(rows[1]["title"], "A selected");
    assert!(rows[1..].iter().all(|row| row["score"] == 40));
    let document = Html::parse_document(&html);
    let links = Selector::parse("#main section a").unwrap();
    let html_paths = document
        .select(&links)
        .map(|link| link.attr("href").unwrap())
        .collect::<Vec<_>>();
    let json_paths = rows
        .iter()
        .map(|row| row["path"].as_str().unwrap())
        .collect::<Vec<_>>();
    for paths in [html_paths, json_paths] {
        assert_eq!(paths[0], person);
        assert!(ties.iter().any(|path| path == paths[1]));
        assert_eq!(paths[2..], expected);
    }
    close_page_server(boot, server, app).await;
}
