use super::*;
use med_tracker::models::_entities::{carer_relationships, person_access_grants};
use sea_orm::sea_query::ExprTrait;

const PRIVATE: &str = "Synthetic private margin note";
const DRAFT: &str = "Synthetic unconfirmed draft";
const TASK: &str = "Synthetic reviewed action";
const PREVIEW: &str = "reports.follow_up_plan.previewed";
const DOWNLOAD: &str = "reports.follow_up_plan.downloaded";

fn path(app: &Application) -> String {
    format!("{}/follow-up/{}", reports(app), app.fixture.adult.id)
}

async fn seed(app: &Application, count: usize) -> Vec<Uuid> {
    let fixture = &app.fixture;
    let ids = (0..count).map(|_| Uuid::new_v4()).collect::<Vec<_>>();
    let reviewed=ids.iter().enumerate().map(|(index,id)|json!({
        "id":id,"kind":"personal","private_note":PRIVATE,"reviewed_by_account_id":fixture.account.id,
        "reviewed_by":fixture.adult.name,"reviewed_at":chrono::Utc::now(),
        "evidence":{"wording":format!("{TASK} {index}"),"responsibility":"me","source":"recollection"}
    })).collect::<Vec<_>>();
    let query = Query::insert()
        .into_table("follow_up_drafts")
        .columns([
            "id",
            "owner_account_id",
            "person_id",
            "revision",
            "content",
            "reviewed",
            "last_request_id",
            "saved_at",
        ])
        .values([
            Expr::val(Uuid::new_v4()),
            Expr::val(fixture.account.id),
            Expr::val(fixture.adult.id),
            Expr::val(1_i64),
            Expr::val(json!({"wording":DRAFT})),
            Expr::val(json!(reviewed)),
            Expr::val(Uuid::new_v4()),
            Expr::val(chrono::Utc::now()),
        ])
        .unwrap()
        .to_owned();
    fixture
        .admin
        .execute_raw(fixture.admin.get_database_backend().build(&query))
        .await
        .unwrap();
    ids
}

async fn share(app: &Application, carer: i64, ids: &[Uuid]) -> person_access_grants::Model {
    let fixture = &app.fixture;
    let db = &fixture.admin;
    let now = chrono::Utc::now().naive_utc();
    let household = fixture.household.id;
    let patient = fixture.adult.id;
    let member = household_memberships::ActiveModel {
        household_id: Set(household),
        person_id: Set(carer),
        role: Set("member".into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();
    let care = carer_relationships::ActiveModel {
        household_id: Set(household),
        patient_id: Set(patient),
        carer_id: Set(carer),
        active: Set(true),
        relationship_type: Set(Some("carer".into())),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();
    let grant = person_access_grants::ActiveModel {
        household_id: Set(household),
        person_id: Set(patient),
        household_membership_id: Set(member.id),
        access_level: Set("view".into()),
        relationship_type: Set("carer".into()),
        carer_relationship_id: Set(Some(care.id)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();
    let mut query = Query::insert();
    query.into_table("follow_up_task_shares").columns([
        "id",
        "task_id",
        "owner_account_id",
        "person_id",
        "household_id",
        "recipient_id",
        "grant_id",
        "recipient_joined_at",
        "grant_updated_at",
        "relationship_updated_at",
        "wording",
    ]);
    for (index, id) in ids.iter().enumerate() {
        query
            .values([
                Expr::val(Uuid::new_v4()),
                Expr::val(*id),
                Expr::val(fixture.account.id),
                Expr::val(patient),
                Expr::val(household),
                Expr::val(member.id),
                Expr::val(grant.id),
                Expr::val(member.joined_at),
                Expr::val(grant.updated_at),
                Expr::val(care.updated_at),
                Expr::val(format!("{TASK} {index}")),
            ])
            .unwrap();
    }
    db.execute_raw(db.get_database_backend().build(&query))
        .await
        .unwrap();
    grant
}

#[tokio::test]
async fn private_plan_and_recipient_projection_preserve_distinct_surfaces() {
    let routes = [
        "draft", "plan", "print", "share", "received", "inline", "download",
    ];
    let mut samples = Vec::new();
    for count in [1, 10] {
        let app = Application::new().await;
        let carer = app.fixture.foreign_household().await;
        let ids = seed(&app, count).await;
        let grant = share(&app, carer.account.person_id, &ids).await;
        let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
        let recipient = platform::fixture_session(&app, carer.account.id).await;
        let (boot, server) = boot_page_server(&app).await;
        let base = path(&app);
        let picker = format!("{base}/shares/{}", ids[0]);
        let received = format!("{}/shared-follow-up", reports(&app));
        let budget = PageQueryBudget::new();
        let draft = html(&budget, &server, &base, &cookie).await;
        assert!(draft.contains(DRAFT));
        assert!(draft.contains("data-revision=\"1\""));
        let plan = html(&budget, &server, &format!("{base}/plan"), &cookie).await;
        assert!(plan.contains(PRIVATE));
        assert!(plan.contains(&picker));
        let print = html(&budget, &server, &format!("{base}/print"), &cookie).await;
        assert!(print.contains("plan.pdf?revision=1"));
        let choices = html(&budget, &server, &picker, &cookie).await;
        assert!(choices.contains("Stop sharing"));
        assert!(choices.contains(&grant.household_membership_id.to_string()));
        assert!(choices.contains(&format!("{TASK} 0")));
        let shared = html(&budget, &server, &received, &recipient).await;
        assert!(shared.contains("Tasks shared with me"));
        for body in [&print, &choices, &shared] {
            assert!(!body.contains(PRIVATE));
            assert!(!body.contains(DRAFT));
        }
        for index in 0..count {
            for body in [&plan, &print, &shared] {
                assert!(body.contains(&format!("{TASK} {index}")));
            }
        }
        for inline in [true, false] {
            let url = format!("{base}/plan.pdf?revision=1&inline={inline}");
            let response = budget
                .measure(async { server.get(&url).add_header("cookie", cookie.as_str()).await })
                .await;
            assert_eq!(response.status_code(), StatusCode::OK);
            assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
            assert_eq!(response.header(header::REFERRER_POLICY), "no-referrer");
            assert_eq!(response.header(header::CONTENT_TYPE), "application/pdf");
            assert_eq!(
                response.header(header::CONTENT_DISPOSITION),
                if inline {
                    "inline"
                } else {
                    "attachment; filename=\"medtracker-follow-up-plan.pdf\""
                }
            );
            assert!(response.as_bytes().starts_with(b"%PDF-"));
        }
        let calls = budget.calls(routes.len());
        println!("{count} reviewed and shared tasks {routes:?}: {calls:?}");
        samples.push(calls);
        for (suffix, actor) in [
            ("not-a-plan", &cookie),
            ("plan.pdf?revision=2", &cookie),
            ("plan.pdf?revision=1", &recipient),
            ("plan", &recipient),
            ("print", &recipient),
        ] {
            let denial = server
                .get(&format!("{base}/{suffix}"))
                .add_header("cookie", actor.as_str())
                .await;
            assert_eq!(denial.status_code(), StatusCode::NOT_FOUND, "{suffix}");
            assert!(!denial.as_bytes().starts_with(b"%PDF"));
            assert!(!denial.text().contains(PRIVATE));
        }
        for event in [PREVIEW, DOWNLOAD] {
            audit(&app,event,&json!({"person_id":app.fixture.adult.id,"revision":1,"format":"pdf","outcome":"success"})).await;
        }
        carer.close().await;
        close_page_server(boot, server, app).await;
    }
    check_budget(&routes, &samples, [22, 23, 21, 26, 20, 35, 35]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn changing_the_revision_during_pdf_preparation_withholds_bytes_and_audit() {
    revision_change(r#"FROM "follow_up_drafts""#, StatusCode::NOT_FOUND).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn changing_the_revision_after_audit_insert_rolls_back_download() {
    revision_change(
        r#"INSERT INTO "security_audit_events""#,
        StatusCode::FORBIDDEN,
    )
    .await;
}

async fn revision_change(query: &'static str, expected: StatusCode) {
    let app = Application::new().await;
    seed(&app, 1).await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let account = app.fixture.account.id;
    let person = app.fixture.adult.id;
    let admin = app.fixture.admin.clone();
    let (server, armed) = change_after_query(&app, query, async move || {
        let update = Query::update()
            .table("follow_up_drafts")
            .value("revision", 2_i64)
            .and_where(Expr::col("owner_account_id").eq(account))
            .and_where(Expr::col("person_id").eq(person))
            .to_owned();
        let changed = admin
            .execute_raw(admin.get_database_backend().build(&update))
            .await
            .unwrap();
        assert_eq!(changed.rows_affected(), 1);
    })
    .await;
    armed.store(true, Ordering::SeqCst);
    let denied = server
        .get(&format!("{}/plan.pdf?revision=1", path(&app)))
        .add_header("cookie", cookie)
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), expected);
    assert_eq!(denied.header(header::CACHE_CONTROL), "no-store");
    assert!(!denied.as_bytes().starts_with(b"%PDF"));
    no_download(&app).await;
    drop(server);
    app.close().await;
}

async fn no_download(app: &Application) {
    assert_eq!(
        security_audit_events::Entity::find()
            .filter(security_audit_events::Column::HouseholdId.eq(app.fixture.household.id))
            .filter(security_audit_events::Column::EventType.eq(DOWNLOAD))
            .count(&app.fixture.admin)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pdf_cannot_cross_a_permissions_change_between_admissions() {
    use std::sync::atomic::AtomicBool;

    let app = Application::new().await;
    seed(&app, 1).await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let member = app.fixture.membership.clone();
    let admin = app.fixture.admin.clone();
    let loaded = AtomicBool::new(false);
    let (server, armed) = crate::signed_in_page::change_after_matching_query(
        &app,
        move |sql| {
            if sql.contains(r#"FROM "follow_up_drafts""#) {
                loaded.store(true, Ordering::SeqCst);
            }
            loaded.load(Ordering::SeqCst) && sql.contains("disclosure_allowed")
        },
        async move || {
            let mut updated = member.clone().into_active_model();
            updated.permissions_version = Set(member.permissions_version + 1);
            updated.update(&admin).await.unwrap();
        },
    )
    .await;
    armed.store(true, Ordering::SeqCst);
    let denied = server
        .get(&format!("{}/plan.pdf?revision=1", path(&app)))
        .add_header("cookie", cookie)
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(
        matches!(
            denied.status_code(),
            StatusCode::NOT_FOUND | StatusCode::FORBIDDEN
        ),
        "{}",
        denied.status_code()
    );
    assert_eq!(denied.header(header::CACHE_CONTROL), "no-store");
    assert!(!denied.as_bytes().starts_with(b"%PDF"));
    no_download(&app).await;
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn picker_withholds_carer_name_and_controls_when_a_loaded_grant_is_revoked() {
    use med_tracker::models::_entities::people;

    let app = Application::new().await;
    let carer = app.fixture.foreign_household().await;
    let name = "Synthetic authorised plan helper";
    people::ActiveModel {
        id: sea_orm::ActiveValue::Unchanged(carer.account.person_id),
        name: Set(name.into()),
        ..Default::default()
    }
    .update(&app.fixture.admin)
    .await
    .unwrap();
    let ids = seed(&app, 1).await;
    let grant = share(&app, carer.account.person_id, &ids).await;
    let control = format!(
        r#"name="recipient" value="{}""#,
        grant.household_membership_id
    );
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let admin = app.fixture.admin.clone();
    let (server, armed) = change_after_query(&app, "account_avatars", async move || {
        let mut revoked = grant.clone().into_active_model();
        revoked.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
        revoked.update(&admin).await.unwrap();
    })
    .await;
    let url = format!("{}/shares/{}", path(&app), ids[0]);
    let request = || server.get(&url).add_header("cookie", cookie.as_str());
    let initial = request().await;
    assert_eq!(initial.status_code(), StatusCode::OK);
    assert!(initial.text().contains(name));
    assert!(initial.text().contains(&control));
    armed.store(true, Ordering::SeqCst);
    let response = request().await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        response.status_code(),
        StatusCode::OK | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
    ));
    assert!(!response.text().contains(name));
    assert!(!response.text().contains(&control));
    assert!(!response.text().contains("Stop sharing"));
    let fresh = request().await;
    assert_eq!(fresh.status_code(), StatusCode::OK);
    assert!(fresh.text().contains("No currently authorised carers"));
    drop(server);
    carer.close().await;
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn recipient_loses_the_shared_wording_if_a_grant_is_revoked_during_the_read() {
    let app = Application::new().await;
    let carer = app.fixture.foreign_household().await;
    let ids = seed(&app, 1).await;
    let grant = share(&app, carer.account.person_id, &ids).await;
    let cookie = platform::fixture_session(&app, carer.account.id).await;
    let admin = app.fixture.admin.clone();
    let (server, armed) = change_after_query(
        &app,
        r#""follow_up_task_shares"."wording""#,
        async move || {
            let mut revoked = grant.clone().into_active_model();
            revoked.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
            revoked.update(&admin).await.unwrap();
        },
    )
    .await;
    let url = format!("{}/shared-follow-up", reports(&app));
    let request = || server.get(&url).add_header("cookie", cookie.as_str());
    assert!(request().await.text().contains(TASK));
    armed.store(true, Ordering::SeqCst);
    let response = request().await;
    assert!(!armed.load(Ordering::SeqCst));
    assert!(matches!(
        response.status_code(),
        StatusCode::OK | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
    ));
    assert!(!response.text().contains(TASK));
    assert!(request().await.text().contains("No tasks are available"));
    drop(server);
    carer.close().await;
    app.close().await;
}
