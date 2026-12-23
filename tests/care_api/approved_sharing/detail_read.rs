use super::*;
use crate::signed_in_page::{PageQueryBudget, boot_page_server, close_page_server, page_html};
use loco_rs::TestServer;
use med_tracker::models::_entities::medication_pause_periods;
use scraper::{Html, Selector};

#[path = "treatment_page_read.rs"]
mod treatment_page_read;

async fn receiving_detail(app: &Application) -> (SharedCare, String, String) {
    let today = chrono::Utc::now().date_naive();
    let start = (today - chrono::Duration::days(7)).to_string();
    let end = (today + chrono::Duration::days(7)).to_string();
    let care = shared_for_dates(app, None, None, "prn", json!({}), (&start, &end)).await;
    let path = format!(
        "/households/{}/people/{}",
        care.invitation.target_slug, app.fixture.adult.id
    );
    let cookie = platform::fixture_session(app, care.invitation.inviter_account.id).await;
    (care, path, cookie)
}

#[derive(Debug, PartialEq)]
struct Stored {
    sources: Vec<schedules::Model>,
    pauses: Vec<medication_pause_periods::Model>,
    versions: u64,
    changes: u64,
}

async fn stored(app: &Application, care: &SharedCare) -> Stored {
    let household = care.invitation.target_household.id;
    let db = &app.fixture.admin;
    Stored {
        sources: schedules::Entity::find()
            .filter(schedules::Column::HouseholdId.eq(household))
            .filter(schedules::Column::PersonId.eq(app.fixture.adult.id))
            .order_by_asc(schedules::Column::Id)
            .all(db)
            .await
            .unwrap(),
        pauses: medication_pause_periods::Entity::find()
            .filter(medication_pause_periods::Column::HouseholdId.eq(household))
            .order_by_asc(medication_pause_periods::Column::Id)
            .all(db)
            .await
            .unwrap(),
        versions: versions::Entity::find()
            .filter(versions::Column::HouseholdId.eq(household))
            .count(db)
            .await
            .unwrap(),
        changes: api_change_events::Entity::find()
            .filter(api_change_events::Column::HouseholdId.eq(household))
            .count(db)
            .await
            .unwrap(),
    }
}

async fn assert_read_only(
    app: &Application,
    care: &SharedCare,
    server: &TestServer,
    path: &str,
    cookie: &str,
    check: impl Fn(&Html),
) {
    let before = stored(app, care).await;
    assert!(
        before
            .sources
            .iter()
            .any(|source| source.id == care.source_b)
    );
    let encoded = path.replacen("/households/h", "/households/%68", 1);
    assert_ne!(encoded, path);
    for target in [path, encoded.as_str()] {
        let html = page_html(server, target, cookie).await;
        assert_eq!(stored(app, care).await, before);
        assert!(!html.contains("Synthetic private origin clinical note"));
        assert!(!html.contains("Synthetic private pause narrative"));
        assert!(!html.contains(&format!("/treatments/schedules/{}/edit", care.source_b)));
        check(&Html::parse_document(&html));
    }
}

fn schedule_card(document: &Html, id: i64) -> scraper::ElementRef<'_> {
    let selector = Selector::parse(&format!("#main article#schedule_{id}")).unwrap();
    document
        .select(&selector)
        .next()
        .expect("receiving schedule")
}

fn record_link(id: i64) -> Selector {
    Selector::parse(&format!(
        "a[href*='record_source_type=schedule&record_source_id={id}&']"
    ))
    .unwrap()
}

async fn assert_record_destination(
    app: &Application,
    care: &SharedCare,
    server: &TestServer,
    path: &str,
    cookie: &str,
    expected: &str,
) {
    let before = stored(app, care).await;
    let detail = page_html(server, path, cookie).await;
    let href = Html::parse_document(&detail)
        .select(&record_link(care.source_b))
        .next()
        .unwrap()
        .attr("href")
        .unwrap()
        .to_owned();
    let destination = page_html(server, &href, cookie).await;
    let doc = Html::parse_document(&destination);
    let form = doc
        .select(&Selector::parse("form[data-dose-form]").unwrap())
        .find(|form| {
            form.select(&Selector::parse("input[name=source_id]").unwrap())
                .any(|input| input.attr("value") == Some(care.source_b.to_string().as_str()))
        })
        .expect("record form for the linked source");
    assert_eq!(
        form.select(&Selector::parse("input[name=expected_dose_amount]").unwrap())
            .next()
            .unwrap()
            .attr("value"),
        Some(expected)
    );
    let time = form
        .select(&Selector::parse("input[name=taken_at]").unwrap())
        .next()
        .unwrap()
        .attr("value")
        .unwrap();
    let endpoint = form.attr("data-dose-preview-url").unwrap();
    let portable = before
        .sources
        .iter()
        .find(|s| s.id == care.source_b)
        .unwrap()
        .portable_id
        .clone();
    for source in [care.source_b.to_string(), portable] {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("source_type", "schedule")
            .append_pair("source_id", &source)
            .append_pair("taken_at", time)
            .finish();
        let response = page_html(server, &format!("{endpoint}?{query}"), cookie).await;
        let preview: Value = serde_json::from_str(&response).unwrap();
        assert_eq!(preview["amount"], expected);
        assert_eq!(preview["available"], true);
    }
    assert_eq!(stored(app, care).await, before);
}

async fn remote_change(app: &Application, care: &SharedCare, body: Value) {
    let plan = json!({"id": care.plan, "etag": format!("\"person-schedule:{}:1\"", care.plan)});
    Application::assert_status(
        crate::person_owned_schedules::personal_change(app, &care.token_a, &plan, body).await,
        200,
    )
    .await;
}

async fn change_prescribed_product(app: &Application, care: &SharedCare) -> medications::Model {
    let mut stock = app
        .fixture
        .medication
        .clone()
        .into_active_model()
        .reset_all();
    stock.id = sea_orm::NotSet;
    stock.name = Set(Some("Synthetic replacement product".into()));
    stock.portable_id = Set(uuid::Uuid::new_v4().to_string());
    stock.dmd_system = Set(Some("https://dmd.nhs.uk".into()));
    stock.dmd_concept_class = Set(Some("VMP".into()));
    stock.dmd_code = Set(Some("654321".into()));
    stock.dose_unit = Set(Some("mg".into()));
    let stock = stock.insert(&app.fixture.admin).await.unwrap();
    let origin = format!(
        "{}/api/v1/households/{}",
        app.origin, app.fixture.household.id
    );
    let medicine = app
        .client
        .get(format!("{origin}/medications/{}", stock.id))
        .bearer_auth(&care.token_a)
        .send()
        .await
        .unwrap();
    assert_eq!(medicine.status().as_u16(), 200);
    let etag = medicine.headers()["etag"].to_str().unwrap();
    let response = app.client.patch(format!("{origin}/shared_schedules/{}/medicine", care.plan))
        .bearer_auth(&care.token_a)
        .header("if-match", format!("\"person-schedule:{}:1\"", care.plan))
        .json(&json!({"medication_id":stock.id,"medication_etag":etag,"dose_amount":"3","dose_unit":"mg"}))
        .send().await.unwrap();
    let changed = Application::assert_status(response, 200).await;
    assert_eq!(changed["data"]["dmd_code"], "654321");
    assert_eq!(changed["data"]["dose_amount"], "3");
    assert_eq!(changed["data"]["dose_unit"], "mg");
    assert_eq!(changed["data"]["clinical_revision"], 2);
    stock
}

#[tokio::test]
async fn receiving_detail_never_pairs_changed_prescription_with_old_stock_before_rebinding() {
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_detail(&app).await;
    let (boot, server) = boot_page_server(&app).await;
    let own_cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let edit = format!("/treatments/schedules/{}/edit", care.source_b);
    assert!(page_html(&server, &path, &own_cookie).await.contains(&edit));
    let replacement = change_prescribed_product(&app, &care).await;
    let before = stored(&app, &care).await;
    let execution = before
        .sources
        .iter()
        .find(|row| row.id == care.source_b)
        .unwrap();
    assert_eq!(execution.medication_id, care.stock_b.id);
    let mut local = replacement.into_active_model().reset_all();
    local.id = sea_orm::NotSet;
    local.household_id = Set(care.invitation.target_household.id);
    local.location_id = Set(care.stock_b.location_id);
    local.created_by_membership_id = Set(Some(care.invitation.inviter_membership.id));
    local.portable_id = Set(uuid::Uuid::new_v4().to_string());
    let local = local.insert(&app.fixture.admin).await.unwrap();
    assert_read_only(&app, &care, &server, &path, &cookie, |doc| {
        let card = schedule_card(doc, care.source_b);
        let text = card.text().collect::<String>();
        assert!(!text.contains("Synthetic tablets"));
        assert!(!text.contains("tablets in stock"));
        assert!(text.contains("Synthetic replacement product"));
        assert!(text.contains("3 mg"));
        assert!(
            card.select(&Selector::parse("a[href*='/medications/']").unwrap())
                .next()
                .is_none()
        );
        assert!(!text.contains("in stock"));
        assert!(doc.select(&record_link(care.source_b)).next().is_none());
    })
    .await;
    let own_html = page_html(&server, &path, &own_cookie).await;
    assert!(
        !own_html.contains(&edit),
        "unbound prescription cannot open the old stock editor"
    );
    let response = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/shared_schedules/{}/stock_binding",
            app.origin, care.invitation.target_household.id, care.plan
        ))
        .bearer_auth(&care.token_b)
        .json(&json!({"medication_id":local.id,"clinical_revision":2}))
        .send()
        .await
        .unwrap();
    let binding = Application::assert_status(response, 200).await;
    assert_eq!(binding["data"]["id"], care.source_b);
    assert!(page_html(&server, &path, &own_cookie).await.contains(&edit));
    assert_read_only(&app, &care, &server, &path, &cookie, |doc| {
        let card = schedule_card(doc, care.source_b);
        let text = card.text().collect::<String>();
        assert!(text.contains("Synthetic replacement product"));
        assert!(text.contains("3 mg"));
        assert!(!text.contains("Synthetic tablets"));
        let record = card.select(&record_link(care.source_b)).next().unwrap();
        assert!(record.attr("href").unwrap().starts_with(&format!(
            "/households/{}/medications/{}?",
            care.invitation.target_slug, local.id
        )));
    })
    .await;
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn receiving_detail_shows_current_dose_without_writing_the_projection() {
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_detail(&app).await;
    let (boot, server) = boot_page_server(&app).await;
    remote_change(&app, &care, json!({"schedule":{"dose_amount":"3"}})).await;
    assert_read_only(&app, &care, &server, &path, &cookie, |doc| {
        let card = schedule_card(doc, care.source_b);
        let text = card.text().collect::<String>();
        assert!(text.contains("3 tablets"));
        assert!(!text.contains("2 tablets"));
        assert!(card.select(&record_link(care.source_b)).next().is_some());
    })
    .await;
    assert_record_destination(&app, &care, &server, &path, &cookie, "3").await;
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn receiving_detail_hides_record_and_private_reason_during_remote_pause() {
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_detail(&app).await;
    let (boot, server) = boot_page_server(&app).await;
    let origin = schedules::Entity::find_by_id(care.source_a)
        .filter(schedules::Column::HouseholdId.eq(app.fixture.household.id))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let paused = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/medication_pause_periods",
            app.origin, app.fixture.household.id
        ))
        .bearer_auth(&care.token_a)
        .json(&json!({"medication_pause_period":{
            "source_type":"schedule", "source_id":origin.portable_id,
            "reason":"clinician_advice", "note":"Synthetic private pause narrative"
        }}))
        .send()
        .await
        .unwrap();
    Application::assert_status(paused, 201).await;
    assert_read_only(&app, &care, &server, &path, &cookie, |doc| {
        let card = schedule_card(doc, care.source_b);
        let text = card.text().collect::<String>();
        assert!(text.contains("Paused"));
        assert!(!text.contains("clinician advice"));
        assert!(doc.select(&record_link(care.source_b)).next().is_none());
    })
    .await;
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn receiving_detail_closes_local_pause_in_history_only_after_remote_resume() {
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_detail(&app).await;
    let (boot, server) = boot_page_server(&app).await;
    let (_, period) = resume_receiving_pause(&app, &care).await;
    assert!(period.ended_at.is_none());
    let canonical = person_schedules::Entity::find_by_id(&care.plan)
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let end = canonical.updated_at.and_utc().to_rfc3339();
    assert_read_only(&app, &care, &server, &path, &cookie, |doc| {
        let card = schedule_card(doc, care.source_b);
        assert!(card.select(&record_link(care.source_b)).next().is_some());
        let text = card.text().collect::<String>();
        assert!(!text.contains("Pause: clinician advice"));
        let history = Selector::parse("details li").unwrap();
        let entry = card.select(&history).next().expect("completed pause");
        assert!(
            entry
                .text()
                .collect::<String>()
                .contains("Synthetic receiving-only pause narrative")
        );
        let dates = Selector::parse("time[datetime]").unwrap();
        assert_eq!(
            entry.select(&dates).last().unwrap().attr("datetime"),
            Some(end.as_str())
        );
    })
    .await;
    assert_record_destination(&app, &care, &server, &path, &cookie, "2").await;
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn receiving_detail_excludes_remotely_retired_schedule_and_record_link() {
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_detail(&app).await;
    let (boot, server) = boot_page_server(&app).await;
    let initial = page_html(&server, &path, &cookie).await;
    assert!(
        Html::parse_document(&initial)
            .select(&record_link(care.source_b))
            .next()
            .is_some()
    );
    remote_change(&app, &care, json!({"action":"retire"})).await;
    assert_read_only(&app, &care, &server, &path, &cookie, |doc| {
        let card = Selector::parse(&format!("article#schedule_{}", care.source_b)).unwrap();
        assert!(doc.select(&card).next().is_none());
        assert!(doc.select(&record_link(care.source_b)).next().is_none());
    })
    .await;
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn receiving_detail_batches_multiple_linked_schedules() {
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_detail(&app).await;
    let (boot, server) = boot_page_server(&app).await;
    page_html(&server, &path, &cookie).await;
    let budget = PageQueryBudget::new();
    let first = budget.read(&server, &path, &cookie).await;
    let cards = Selector::parse("#main article[id^=schedule_]").unwrap();
    assert_eq!(Html::parse_document(&first).select(&cards).count(), 1);
    let extra = crate::schedule_lifecycle::create_schedule(&app, &care.token_a).await;
    let plan = schedules::Entity::find_by_id(extra)
        .filter(schedules::Column::HouseholdId.eq(app.fixture.household.id))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap()
        .person_schedule_id
        .unwrap();
    let bound = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/shared_schedules/{plan}/stock_binding",
            app.origin, care.invitation.target_household.id
        ))
        .bearer_auth(&care.token_b)
        .json(&json!({"medication_id":care.stock_b.id, "clinical_revision":1}))
        .send()
        .await
        .unwrap();
    Application::assert_status(bound, 200).await;
    let before = stored(&app, &care).await;
    let both = budget.read(&server, &path, &cookie).await;
    assert_eq!(Html::parse_document(&both).select(&cards).count(), 2);
    assert_eq!(stored(&app, &care).await, before);
    let calls = budget.calls(2);
    println!("Signed-in person detail linked schedules database calls {calls:?}");
    close_page_server(boot, server, app).await;
    assert_eq!(
        calls[0], calls[1],
        "one and two linked schedules: {calls:?}"
    );
    assert!(
        calls[0] <= 25,
        "linked person detail exceeded 25 calls: {calls:?}"
    );
}

#[tokio::test]
async fn treatment_page_read_refreshes_shared_dose_once_and_keeps_origin_notes_private() {
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_detail(&app).await;
    let (boot, server) = boot_page_server(&app).await;
    let list = format!("{path}/treatments");
    let source = format!("{list}/schedules/{}", care.source_b);
    let doses = format!("{source}/doses");
    page_html(&server, &doses, &cookie).await;
    remote_change(&app, &care, json!({"schedule":{"dose_amount":"3"}})).await;
    let before = stored(&app, &care).await;
    let amount = |state: &Stored| {
        state
            .sources
            .iter()
            .find(|row| row.id == care.source_b)
            .unwrap()
            .dose_amount
    };
    let budget = PageQueryBudget::new();
    let stale = budget.read(&server, &doses, &cookie).await;
    let refreshed = stored(&app, &care).await;
    let fresh = budget.read(&server, &doses, &cookie).await;
    let index = budget.read(&server, &list, &cookie).await;
    let calls = budget.calls(3);
    println!("Receiving household doses stale/fresh and treatments list {calls:?}");
    assert_eq!(amount(&before), Some(Decimal::new(2, 0)));
    assert_eq!(amount(&refreshed), Some(Decimal::new(3, 0)));
    assert_eq!(stored(&app, &care).await, refreshed);
    for html in [&stale, &fresh, &index] {
        assert!(html.contains("Synthetic tablets"));
        assert!(!html.contains("Synthetic private origin clinical note"));
        assert!(!html.contains(&format!("{source}/edit")));
    }
    let dose = Selector::parse(&format!("a[href='{doses}'] + p")).unwrap();
    let document = Html::parse_document(&index);
    let summary = document
        .select(&dose)
        .next()
        .unwrap()
        .text()
        .collect::<String>();
    assert!(summary.starts_with("3.0 tablet · "), "{summary}");
    close_page_server(boot, server, app).await;
    assert!(calls[0] <= 55, "stale shared doses: {calls:?}");
    assert!(calls[1] <= 52, "fresh shared doses: {calls:?}");
    assert!(calls[2] <= 25, "shared treatment list: {calls:?}");
}

#[tokio::test]
async fn treatment_page_read_never_links_a_replacement_prescription_to_the_previous_stock() {
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_detail(&app).await;
    let (boot, server) = boot_page_server(&app).await;
    let list = format!("{path}/treatments");
    let stock = format!(
        "/households/{}/medications/{}",
        care.invitation.target_slug, care.stock_b.id
    );
    let linked = page_html(&server, &list, &cookie).await;
    assert!(linked.contains(&format!("href=\"{stock}\"")));
    change_prescribed_product(&app, &care).await;
    let before = stored(&app, &care).await;
    let updated = page_html(&server, &list, &cookie).await;
    assert_eq!(stored(&app, &care).await, before);
    assert!(updated.contains("Synthetic replacement product"));
    assert!(updated.contains("3.0 mg"));
    assert!(updated.contains(&format!("{list}/schedules/{}/doses", care.source_b)));
    assert!(!updated.contains(&format!("href=\"{stock}\"")));
    assert!(!updated.contains("Synthetic tablets"));
    assert!(!updated.contains("Synthetic private origin clinical note"));
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn receiving_dose_history_does_not_pair_the_old_product_with_the_new_unit() {
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_detail(&app).await;
    let (boot, server) = boot_page_server(&app).await;
    change_prescribed_product(&app, &care).await;
    let href = format!("{path}/treatments/schedules/{}/doses", care.source_b);
    let html = page_html(&server, &href, &cookie).await;
    let doc = Html::parse_document(&html);
    let label = doc
        .select(&Selector::parse("#main h1 + p").unwrap())
        .next()
        .unwrap()
        .text()
        .collect::<String>();
    assert!(
        !label.contains("Synthetic tablets"),
        "ineligible original appears in dose history heading"
    );
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn receiving_dose_history_keeps_the_bound_product_name_when_stock_is_empty() {
    let app = sharing_app().await;
    let (care, path, cookie) = receiving_detail(&app).await;
    let (boot, server) = boot_page_server(&app).await;
    let mut depleted = care.stock_b.clone().into_active_model();
    depleted.current_supply = Set(Some(Decimal::ZERO));
    depleted.update(&app.fixture.admin).await.unwrap();
    let href = format!("{path}/treatments/schedules/{}/doses", care.source_b);
    let html = page_html(&server, &href, &cookie).await;
    let doc = Html::parse_document(&html);
    let label = doc
        .select(&Selector::parse("#main h1 + p").unwrap())
        .next()
        .unwrap()
        .text()
        .collect::<String>();
    assert!(
        label.contains("Synthetic tablets"),
        "depletion does not change product identity"
    );
    close_page_server(boot, server, app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_denies_sharing_withdrawal_after_schedule_projection() {
    use crate::signed_in_page::change_after_query;
    use axum::http::StatusCode;
    use std::sync::atomic::Ordering;

    let app = sharing_app().await;
    let (care, _, cookie) = receiving_detail(&app).await;
    let source = schedules::Entity::find_by_id(care.source_b)
        .filter(schedules::Column::HouseholdId.eq(care.invitation.target_household.id))
        .one(&app.fixture.admin)
        .await
        .unwrap()
        .unwrap();
    let approval = source.sharing_approval_id.unwrap();
    let path = format!(
        "/households/{}/medications/{}/doses/preview?source_type=schedule&source_id={}&taken_at={}T12%3A00",
        care.invitation.target_slug,
        care.stock_b.id,
        source.portable_id,
        chrono::Utc::now().date_naive() - chrono::Duration::days(1)
    );
    let client = app.client.clone();
    let url = format!("{}/api/v1/auth/care-sharing/{approval}", app.origin);
    let token = care.token_a;
    let (server, armed) = change_after_query(
        &app,
        r#"LEFT JOIN "shared_schedule_states""#,
        async move || {
            let response = client
                .delete(&url)
                .bearer_auth(&token)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status().as_u16(), 204);
        },
    )
    .await;
    let initial: Value = serde_json::from_str(&page_html(&server, &path, &cookie).await).unwrap();
    assert_eq!(initial["available"], true);
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(&path).add_header("cookie", cookie).await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains("amount"));
    drop(server);
    app.close().await;
}
