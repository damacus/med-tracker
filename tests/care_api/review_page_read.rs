use super::*;
use crate::signed_in_page::{PageQueryBudget, boot_page_server, close_page_server, wait_for_share};
use axum::http::{StatusCode, header};
use sea_orm::{QuerySelect, TransactionTrait};

const REFRESH: &str = "medication_review_prompt.evidence_refreshed";
const DOWNLOAD: &str = "medication_review_report.downloaded";
const UPDATED: &str = "Monitor anticoagulants with aspirin.";

#[derive(Clone, Copy, Debug)]
enum Page {
    Index,
    History,
    Report,
}

impl Page {
    fn path(self, fixture: &Fixture, id: i64) -> String {
        let base = format!("/households/{}/medicine-reviews", fixture.household.slug);
        match self {
            Self::Index => format!("{base}?review_status=all"),
            Self::History => format!("{base}/{id}/history"),
            Self::Report => format!("{base}/report?person_id={}", fixture.adult.id),
        }
    }
}

async fn change_evidence(app: &Application, seeded: &SeededPrompt) {
    let mut changed = seeded.evidence.clone().into_active_model();
    changed.source_version = Set(Some("2".into()));
    changed.evidence_text = Set(UPDATED.into());
    changed.update(&app.fixture.admin).await.unwrap();
}

async fn audits(app: &Application, event: &str) -> Vec<security_audit_events::Model> {
    security_audit_events::Entity::find()
        .filter(security_audit_events::Column::HouseholdId.eq(app.fixture.household.id))
        .filter(security_audit_events::Column::EventType.eq(event))
        .all(&app.fixture.admin)
        .await
        .unwrap()
}

async fn assert_effects(app: &Application, seeded: &SeededPrompt, changed: bool) {
    let fixture = &app.fixture;
    let prompt = rows::medication_review_prompts::Entity::find_by_id(seeded.prompt.id)
        .filter(rows::medication_review_prompts::Column::HouseholdId.eq(fixture.household.id))
        .one(&fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let history = Query::select()
        .column("snapshot")
        .from("medication_review_histories")
        .and_where(Expr::col("household_id").eq(fixture.household.id))
        .and_where(Expr::col("prompt_id").eq(prompt.id))
        .to_owned();
    let snapshots = fixture
        .admin
        .query_all_raw(fixture.admin.get_database_backend().build(&history))
        .await
        .unwrap();
    let refresh = audits(app, REFRESH).await;
    assert_eq!(snapshots.len(), usize::from(changed));
    assert_eq!(refresh.len(), snapshots.len());
    if changed {
        assert_eq!(prompt.status, "needs_review");
        assert_eq!(prompt.evidence_text, UPDATED);
        let snapshot: Value = snapshots[0].try_get("", "snapshot").unwrap();
        assert_eq!(snapshot["status"], seeded.prompt.status);
        assert_eq!(snapshot["evidence_text"], seeded.prompt.evidence_text);
        assert_eq!(refresh[0].metadata, json!({"prompt_id":prompt.id}));
    } else {
        assert_eq!(prompt, seeded.prompt);
    }
}

#[tokio::test]
async fn index_refreshes_once_and_repeats_without_writes() {
    measure(Page::Index).await;
}

#[tokio::test]
async fn history_refreshes_once_and_preserves_snapshot() {
    measure(Page::History).await;
}

#[tokio::test]
async fn report_refreshes_once_and_audits_every_download() {
    measure(Page::Report).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn report_revision_change_after_audit_insert_withholds_pdf_and_rolls_back_download() {
    use std::sync::atomic::Ordering;

    crate::reference_fixture::clean_review_catalogue().await;
    let app = Application::new().await;
    let mut seeded = seed_matched_prompt(&app, "reviewed_with_practitioner").await;
    let path = Page::Report.path(&app.fixture, seeded.prompt.id);
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let admin = app.fixture.admin.clone();
    let prompt = seeded.prompt.clone();
    let revised_at = prompt.updated_at + chrono::Duration::seconds(1);
    let (server, armed) = crate::signed_in_page::change_after_query(
        &app,
        "INSERT INTO \"security_audit_events\"",
        async move || {
            let mut changed = prompt.clone().into_active_model();
            changed.updated_at = Set(revised_at);
            changed.update(&admin).await.unwrap();
        },
    )
    .await;
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(&path).add_header("cookie", cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert_eq!(denied.header(header::CACHE_CONTROL), "no-store");
    assert!(!denied.as_bytes().starts_with(b"%PDF"));
    assert!(!denied.text().contains("Warfarin"));
    assert!(audits(&app, DOWNLOAD).await.is_empty());
    seeded.prompt.updated_at = revised_at;
    assert_effects(&app, &seeded, false).await;
    drop(server);
    app.close().await;
}

async fn measure(page: Page) {
    crate::reference_fixture::clean_review_catalogue().await;
    let app = Application::new().await;
    let fixture = &app.fixture;
    let seeded = seed_matched_prompt(&app, "reviewed_with_practitioner").await;
    let id = seeded.prompt.id;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let path = page.path(fixture, id);
    let (boot, server) = boot_page_server(&app).await;
    let anonymous = server.get(&path).await;
    assert_eq!(anonymous.status_code(), StatusCode::SEE_OTHER);
    assert_eq!(anonymous.header(header::LOCATION), "/login");
    assert!(!anonymous.as_bytes().starts_with(b"%PDF"));
    let budget = PageQueryBudget::new();
    for sample in 0..4 {
        if sample == 2 {
            change_evidence(&app, &seeded).await;
        }
        let response = budget
            .measure(async {
                server
                    .get(&path)
                    .add_header("cookie", cookie.as_str())
                    .await
            })
            .await;
        assert_eq!(response.status_code(), StatusCode::OK, "{page:?}");
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
        match page {
            Page::Index => {
                let html = response.text();
                assert!(html.contains(&fixture.adult.name));
                assert!(html.contains(&format!("/medicine-reviews/{id}/edit")));
                assert!(html.contains(&format!("/medicine-reviews/{id}/history")));
                assert!(html.contains(if sample < 2 {
                    &seeded.prompt.evidence_text
                } else {
                    UPDATED
                }));
            }
            Page::History => {
                let html = response.text();
                assert!(html.contains("Aspirin tablets + Warfarin tablets"));
                assert_eq!(html.contains(&seeded.prompt.evidence_text), sample >= 2);
            }
            Page::Report => {
                assert_eq!(response.header(header::CONTENT_TYPE), "application/pdf");
                assert!(
                    response
                        .header(header::CONTENT_DISPOSITION)
                        .to_str()
                        .unwrap()
                        .starts_with("attachment; filename=\"medtracker-medication-review-")
                );
                assert!(response.as_bytes().starts_with(b"%PDF-"));
                let request_id = response.header("x-request-id");
                let records = audits(&app, DOWNLOAD).await;
                assert_eq!(records.len(), sample + 1);
                let record = records
                    .iter()
                    .find(|row| row.request_id.as_deref() == Some(request_id.to_str().unwrap()))
                    .unwrap();
                assert_eq!(record.actor_account_id, Some(fixture.account.id));
                assert_eq!(record.actor_membership_id, Some(fixture.membership.id));
                assert_eq!(
                    record.metadata,
                    json!({"format":"pdf","outcome":"success","status":null})
                );
            }
        }
        assert_effects(&app, &seeded, sample >= 2).await;
    }
    let calls = budget.calls(4);
    println!("Medicine review {page:?} stable/repeat/changed/repeat callbacks {calls:?}");
    close_page_server(boot, server, app).await;
    let (stable, changed) = match page {
        Page::Index | Page::History => (35, 36),
        Page::Report => (41, 42),
    };
    assert_eq!(calls[0], calls[1]);
    assert_eq!(calls[1], calls[3]);
    assert!(
        calls[0] <= stable && calls[2] <= changed,
        "{page:?} stable/repeat/changed/repeat callbacks {calls:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adult_status_loss_after_refresh_withholds_content_and_rolls_back_html_changes() {
    use std::sync::atomic::Ordering;

    for page in [Page::Index, Page::History, Page::Report] {
        crate::reference_fixture::clean_review_catalogue().await;
        let app = Application::new().await;
        let fixture = &app.fixture;
        let seeded = seed_matched_prompt(&app, "reviewed_with_practitioner").await;
        let cookie = platform::fixture_session(&app, fixture.account.id).await;
        change_evidence(&app, &seeded).await;
        let admin = fixture.admin.clone();
        let adult = fixture.adult.clone();
        let (server, armed) =
            crate::signed_in_page::change_after_query(&app, REFRESH, async move || {
                let mut actor = adult.clone().into_active_model();
                actor.person_type = Set(1);
                actor.has_capacity = Set(false);
                actor.date_of_birth = Set(Some("2020-01-01".parse().unwrap()));
                actor.update(&admin).await.unwrap();
            })
            .await;
        armed.store(true, Ordering::SeqCst);
        let denied = server
            .get(&page.path(fixture, seeded.prompt.id))
            .add_header("cookie", cookie)
            .await;
        assert!(!armed.load(Ordering::SeqCst));
        assert_eq!(denied.status_code(), StatusCode::FORBIDDEN, "{page:?}");
        assert!(!denied.as_bytes().starts_with(b"%PDF"));
        assert!(!denied.text().contains("Warfarin"));
        assert!(audits(&app, DOWNLOAD).await.is_empty());
        assert_effects(&app, &seeded, matches!(page, Page::Report)).await;
        drop(server);
        app.close().await;
    }
}

#[tokio::test]
async fn adult_status_is_rechecked_after_the_household_lock() {
    crate::reference_fixture::clean_review_catalogue().await;
    let app = Application::new().await;
    let fixture = &app.fixture;
    let seeded = seed_matched_prompt(&app, "reviewed_with_practitioner").await;
    let (boot, server) = boot_page_server(&app).await;
    change_evidence(&app, &seeded).await;
    for page in [Page::Index, Page::History] {
        let cookie = platform::fixture_session(&app, fixture.account.id).await;
        let held = fixture.admin.begin().await.unwrap();
        rows::households::Entity::find_by_id(fixture.household.id)
            .lock_exclusive()
            .one(&held)
            .await
            .unwrap()
            .unwrap();
        let path = page.path(fixture, seeded.prompt.id);
        let request = server.get(&path).add_header("cookie", cookie.as_str());
        let revoke = async {
            wait_for_share(&fixture.admin, &held, "%households%FOR UPDATE%").await;
            let mut actor = fixture.adult.clone().into_active_model();
            actor.person_type = Set(1);
            actor.has_capacity = Set(false);
            actor.date_of_birth = Set(Some("2020-01-01".parse().unwrap()));
            actor.update(&held).await.unwrap();
            held.commit().await.unwrap();
        };
        let (denied, ()) = tokio::join!(request, revoke);
        assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
        assert!(!denied.text().contains("Warfarin"));
        let report = server
            .get(&Page::Report.path(fixture, seeded.prompt.id))
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(report.status_code(), StatusCode::SEE_OTHER);
        assert_eq!(report.header(header::LOCATION), "/login");
        assert!(!report.as_bytes().starts_with(b"%PDF"));
        assert!(audits(&app, DOWNLOAD).await.is_empty());
        assert_effects(&app, &seeded, false).await;
        let mut actor = fixture.adult.clone().into_active_model();
        actor.person_type = Set(fixture.adult.person_type);
        actor.has_capacity = Set(fixture.adult.has_capacity);
        actor.date_of_birth = Set(fixture.adult.date_of_birth);
        actor.update(&fixture.admin).await.unwrap();
    }
    close_page_server(boot, server, app).await;
}
