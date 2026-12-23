use super::*;
use std::sync::atomic::Ordering;

enum StockChange {
    DifferentProduct,
    DifferentPerson,
}

async fn reject_changed_choice(change: StockChange) {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let mut member = fixture.membership.clone().into_active_model();
    member.role = Set("member".into());
    member.permissions_version = Set(fixture.membership.permissions_version + 1);
    member.update(&fixture.admin).await.unwrap();
    let mut assignment = fixture.assignment.clone().into_active_model();
    assignment.administration_kind = Set(0);
    assignment.created_at = Set((chrono::Utc::now() - chrono::Duration::days(7)).naive_utc());
    assignment.update(&fixture.admin).await.unwrap();
    let mut original = fixture.medication.clone().into_active_model();
    original.dmd_system = Set(Some("https://dmd.nhs.uk".into()));
    original.dmd_concept_class = Set(Some("VMP".into()));
    original.dmd_code = Set(Some("123456".into()));
    let original = original.update(&fixture.admin).await.unwrap();
    let mut other = fixture
        .medication("Alternate tablets", Decimal::TEN)
        .await
        .into_active_model();
    other.dmd_system = Set(original.dmd_system);
    other.dmd_concept_class = Set(original.dmd_concept_class);
    other.dmd_code = Set(original.dmd_code);
    let other = other.update(&fixture.admin).await.unwrap();
    let link = fixture.personal_assignment(other.id, 1).await;
    let minor = fixture.minor.id;
    let path = format!(
        "{}/treatments/assignments/{}/doses",
        person_path(fixture),
        fixture.assignment.id
    );
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let (server, armed) = crate::signed_in_page::change_after_query(
        &app,
        "medication_pause_periods",
        async move || match change {
            StockChange::DifferentProduct => {
                let mut stock = other.clone().into_active_model();
                stock.dmd_code = Set(Some("654321".into()));
                stock.update(&admin).await.unwrap();
            }
            StockChange::DifferentPerson => {
                let mut moved = link.clone().into_active_model();
                moved.person_id = Set(minor);
                moved.update(&admin).await.unwrap();
            }
        },
    )
    .await;
    let initial = page_html(&server, &path, &cookie).await;
    assert!(initial.contains("Alternate tablets"));
    armed.store(true, Ordering::SeqCst);
    let denied = server
        .get(&path)
        .add_header("cookie", cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().as_str().contains("Alternate tablets"));
    let refreshed = page_html(&server, &path, &cookie).await;
    assert!(refreshed.contains("Synthetic tablets"));
    assert!(!refreshed.contains("Alternate tablets"));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dose_choice_rechecks_exact_product_after_stock_selection() {
    reject_changed_choice(StockChange::DifferentProduct).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dose_choice_rechecks_subject_link_even_when_another_person_can_use_stock() {
    reject_changed_choice(StockChange::DifferentPerson).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selected_assignment_product_must_still_match_the_loaded_option() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let path = format!(
        "{}/treatments/assignments/{}/edit",
        person_path(fixture),
        fixture.assignment.id
    );
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let medicine = fixture.medication.clone();
    let (server, armed) =
        crate::signed_in_page::change_after_query(&app, r#"FROM "dosages""#, async move || {
            let mut changed = medicine.clone().into_active_model();
            changed.dmd_system = Set(Some("https://dmd.nhs.uk".into()));
            changed.dmd_concept_class = Set(Some("VMP".into()));
            changed.dmd_code = Set(Some("654321".into()));
            changed.name = Set(Some("Changed option".into()));
            changed.update(&admin).await.unwrap();
        })
        .await;
    assert!(
        page_html(&server, &path, &cookie)
            .await
            .contains("Synthetic tablets")
    );
    armed.store(true, Ordering::SeqCst);
    let denied = server
        .get(&path)
        .add_header("cookie", cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().as_str().contains("Synthetic tablets"));
    assert!(
        page_html(&server, &path, &cookie)
            .await
            .contains("Changed option")
    );
    drop(server);
    app.close().await;
}
