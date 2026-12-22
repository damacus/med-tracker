use super::*;

fn assignment_card(document: &Html, id: i64) -> scraper::ElementRef<'_> {
    let selector = Selector::parse(&format!("#main article#person_medication_{id}")).unwrap();
    document.select(&selector).next().expect("assignment card")
}

async fn pause_then_resume_and_pause_again(app: &Application) {
    let token = app.token().await;
    let collection = format!(
        "{}/api/v1/households/{}/medication_pause_periods",
        app.origin, app.fixture.household.id
    );
    let pause = |reason: &str, note: &str| {
        app.client
            .post(&collection)
            .bearer_auth(&token)
            .json(&json!({
                "medication_pause_period": {
                    "source_type": "person_medication",
                    "source_id": app.fixture.assignment.portable_id,
                    "reason": reason,
                    "note": note
                }
            }))
    };
    let first = pause("out_of_supply", "Synthetic past interruption")
        .send()
        .await
        .unwrap();
    let period = Application::assert_status(first, 201).await;
    let id = period["data"]["portable_id"].as_str().unwrap();
    let resumed = app
        .client
        .post(format!("{collection}/{id}/resume"))
        .bearer_auth(&token)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    Application::assert_status(resumed, 200).await;
    let current = pause("clinician_advice", "Synthetic current pause")
        .send()
        .await
        .unwrap();
    Application::assert_status(current, 201).await;
}

#[tokio::test]
async fn assignment_card_keeps_current_pause_and_completed_history_separate() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    pause_then_resume_and_pause_again(&app).await;
    let medicine = fixture
        .medication("Synthetic active medicine", Decimal::new(8, 0))
        .await;
    let other = fixture.personal_assignment(medicine.id, 1).await;
    let url = path(fixture, fixture.adult.id);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let html = page_html(&server, &url, &cookie).await;
    let document = Html::parse_document(&html);
    let card = assignment_card(&document, fixture.assignment.id);
    let current = Selector::parse("p").unwrap();
    assert!(card.select(&current).any(|p| {
        p.text()
            .collect::<String>()
            .contains("Pause: clinician advice · Synthetic current pause")
    }));
    let history = Selector::parse("details li").unwrap();
    let entries = card.select(&history).collect::<Vec<_>>();
    assert_eq!(entries.len(), 1);
    assert!(
        entries[0]
            .text()
            .collect::<String>()
            .contains("out of supply · Synthetic past interruption")
    );
    let dates = Selector::parse("time[datetime]").unwrap();
    assert_eq!(entries[0].select(&dates).count(), 2);
    let record = Selector::parse("a[href*='record_source_id=']").unwrap();
    assert!(card.select(&record).next().is_none());
    let active = assignment_card(&document, other.id);
    assert!(active.select(&record).next().is_some());
    assert!(active.select(&history).next().is_none());
    assert!(
        !active
            .text()
            .collect::<String>()
            .contains("Synthetic current pause")
    );
    close_page_server(boot, server, app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn assignment_retired_after_loading_pause_periods_blocks_disclosure() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let url = path(fixture, fixture.adult.id);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let source = fixture.assignment.clone();
    let (server, armed) = change_after_query(&app, "medication_pause_periods", async move || {
        let now = chrono::Utc::now().naive_utc();
        let mut retired = source.clone().into_active_model();
        retired.active = Set(false);
        retired.retired_at = Set(Some(now));
        retired.updated_at = Set(now);
        retired.update(&admin).await.unwrap();
    })
    .await;
    let initial = page_html(&server, &url, &cookie).await;
    let card = format!("person_medication_{}", fixture.assignment.id);
    assert!(initial.contains(&card));
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(&url).add_header("cookie", cookie.as_str()).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().as_str().contains(&card));
    assert!(!denied.text().as_str().contains("Synthetic tablets"));
    let refreshed = page_html(&server, &url, &cookie).await;
    assert!(!refreshed.contains(&card));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stock_update_after_loading_pause_periods_keeps_assignment_visible() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let url = path(fixture, fixture.adult.id);
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let medicine = fixture.medication.clone();
    let (server, armed) = change_after_query(&app, "medication_pause_periods", async move || {
        let mut stock = medicine.clone().into_active_model();
        stock.current_supply = Set(Some(Decimal::new(8, 0)));
        stock.updated_at = Set(chrono::Utc::now().naive_utc());
        stock.update(&admin).await.unwrap();
    })
    .await;
    let card_text = |html: &str| {
        let document = Html::parse_document(html);
        assignment_card(&document, fixture.assignment.id)
            .text()
            .collect::<String>()
    };
    let initial = page_html(&server, &url, &cookie).await;
    assert!(card_text(&initial).contains("10 tablets in stock"));
    armed.store(true, Ordering::SeqCst);
    let changed = page_html(&server, &url, &cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(card_text(&changed).contains("Synthetic tablets"));
    let refreshed = page_html(&server, &url, &cookie).await;
    assert!(card_text(&refreshed).contains("8 tablets in stock"));
    drop(server);
    app.close().await;
}
