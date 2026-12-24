use super::*;
use crate::people_read::authority::guarded_child;
use crate::signed_in_page::{
    PageQueryBudget, boot_page_server, change_after_query, close_page_server, wait_for_share,
};
use axum::http::{StatusCode, header};
use med_tracker::models::_entities::{households, people};
use sea_orm::{
    QuerySelect, TransactionTrait,
    sea_query::{Expr, ExprTrait, Func, LockBehavior, LockType, Query},
};
use std::sync::atomic::Ordering;

const START: &str = "2025-01-06";
const END: &str = "2025-01-12";

fn base(fixture: &Fixture) -> String {
    format!("/households/{}/reports", fixture.household.slug)
}

fn pdf(fixture: &Fixture, person: i64) -> String {
    format!(
        "{}/health-history?person_id={person}&start_date={START}&end_date={END}&include_medication_takes=1",
        base(fixture)
    )
}

async fn downloads(fixture: &Fixture) -> Vec<security_audit_events::Model> {
    security_audit_events::Entity::find()
        .filter(security_audit_events::Column::HouseholdId.eq(fixture.household.id))
        .filter(security_audit_events::Column::EventType.eq("health_history_report.downloaded"))
        .all(&fixture.admin)
        .await
        .unwrap()
}

#[tokio::test]
async fn measurement_report_returns_to_the_originating_history_only_from_health() {
    let app = Application::new().await;
    let f = &app.fixture;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let reports = base(f);
    let url = format!(
        "{reports}/measurements?person_id={}&kind=pulse&locale=en",
        f.adult.id
    );
    let subject = format!("/households/{}/people/{}", f.household.slug, f.adult.id);
    let selector = scraper::Selector::parse("main nav[aria-label=Breadcrumb] a").unwrap();
    for (suffix, expected) in [
        (String::new(), vec![reports]),
        (
            format!("&history=true&from={START}&through={END}"),
            vec![
                format!("{subject}/health?locale=en"),
                format!("{subject}/measurements?overview=true&locale=en"),
                format!(
                    "{subject}/measurements?catalogue=true&kind=pulse&locale=en&range=custom&from={START}&through={END}"
                ),
            ],
        ),
    ] {
        let html =
            crate::signed_in_page::page_html(&server, &format!("{url}{suffix}"), &cookie).await;
        let document = scraper::Html::parse_document(&html);
        let links = document
            .select(&selector)
            .map(|item| item.attr("href").unwrap())
            .collect::<Vec<_>>();
        assert_eq!(links, expected);
    }
    close_page_server(boot, server, app).await;
}

#[tokio::test]
async fn signed_in_reports_compare_three_and_thirty_three_people() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    fixture.member().await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let root = base(fixture);
    let id = fixture.adult.id;
    let dates = format!("start_date={START}&end_date={END}");
    let paths = [
        format!("{root}?{dates}&report_zone=household"),
        format!("{root}?{dates}&person_id={id}"),
        format!("{root}/measurements?person_id={id}&kind=body_weight"),
        format!("{root}/weekly/{START}"),
        format!("/weekly-recaps/{}/{START}", fixture.household.id),
        pdf(fixture, id),
    ];
    for path in &paths {
        let unsigned = server.get(path).await;
        assert_eq!(unsigned.status_code(), StatusCode::SEE_OTHER, "{path}");
        assert_eq!(unsigned.header(header::LOCATION), "/login");
        assert!(!unsigned.as_bytes().starts_with(b"%PDF"));
    }
    let budget = PageQueryBudget::new();
    for sample in 0..2 {
        if sample == 1 {
            people_read::add_participants(fixture).await;
        }
        for (index, path) in paths.iter().enumerate() {
            let response = budget
                .measure(async { server.get(path).add_header("cookie", cookie.as_str()).await })
                .await;
            let expected = if index == 4 {
                StatusCode::SEE_OTHER
            } else {
                StatusCode::OK
            };
            assert_eq!(response.status_code(), expected, "{path}");
            assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
            match index {
                0 | 1 => {
                    let html = response.text();
                    assert!(html.contains(&format!("data-reports-start=\"{START}\"")));
                    assert!(html.contains(&format!("data-reports-end=\"{END}\"")));
                    assert_eq!(
                        html.contains("name=\"report_zone\" value=\"household\""),
                        index == 0
                    );
                    if index == 1 {
                        assert!(html.contains(&format!("name=\"person_id\" value=\"{id}\"")));
                    }
                }
                2 => {
                    let html = response.text();
                    assert!(html.contains(&format!("<option value=\"{id}\" selected>")));
                    assert!(html.contains(&fixture.adult.name));
                    assert!(html.contains("name=\"body_weight\" value=\"1\" checked"));
                    assert_eq!(html.contains("Synthetic participant 30"), sample == 1);
                }
                3 => {
                    let html = response.text();
                    assert!(html.contains("Weekly activity"));
                    assert!(html.contains(&format!(
                        "?start_date={START}&amp;end_date={END}&amp;report_zone=household"
                    )));
                }
                4 => assert_eq!(response.header(header::LOCATION), paths[3].as_str()),
                5 => {
                    assert!(response.as_bytes().starts_with(b"%PDF"));
                    assert_eq!(response.header(header::CONTENT_TYPE), "application/pdf");
                    assert_eq!(response.header(header::CONTENT_DISPOSITION), format!("attachment; filename=\"medtracker-health-history-{START}-to-{END}.pdf\"").as_str());
                    let request_id = response.header("x-request-id");
                    let rows = downloads(fixture).await;
                    assert_eq!(rows.len(), sample + 1);
                    let audit = rows
                        .iter()
                        .find(|row| row.request_id.as_deref() == Some(request_id.to_str().unwrap()))
                        .unwrap();
                    assert_eq!(audit.actor_account_id, Some(fixture.account.id));
                    assert_eq!(audit.actor_membership_id, Some(fixture.membership.id));
                    assert_eq!(
                        audit.metadata,
                        json!({"person_id":id,"start_date":START,"end_date":END,"include_medication_takes":true,"format":"pdf","outcome":"success"})
                    );
                }
                _ => unreachable!(),
            }
        }
    }
    let calls = budget.calls(paths.len() * 2);
    let (small, large) = calls.split_at(paths.len());
    println!(
        "Reports all/selected/measurements/weekly/link/PDF callbacks 3 people {small:?}, 33 people {large:?}"
    );
    close_page_server(boot, server, app).await;
    assert_eq!(small, large);
    let ceilings = [34, 36, 21, 40, 16, 37];
    assert_eq!(paths.len(), ceilings.len());
    for ((path, count), limit) in paths.iter().zip(small).zip(ceilings) {
        assert!(
            *count <= limit,
            "{path} used {count} callbacks, limit {limit}"
        );
    }
}

#[tokio::test]
async fn invalid_ranges_hidden_people_and_recap_destinations_do_not_disclose_content() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    fixture.member().await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let root = base(fixture);
    let foreign = fixture.foreign_household().await;
    let other = foreign.account.person_id;
    for (path, status) in [
        (
            format!("{root}?start_date={END}&end_date={START}"),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (format!("{root}?person_id={other}"), StatusCode::NOT_FOUND),
        (
            format!("{root}/measurements?person_id={other}"),
            StatusCode::FORBIDDEN,
        ),
        (format!("{root}/weekly/2025-01-07"), StatusCode::NOT_FOUND),
        (format!("{root}/weekly/2099-01-05"), StatusCode::NOT_FOUND),
        (
            format!("/weekly-recaps/{}/{START}", foreign.household.id),
            StatusCode::NOT_FOUND,
        ),
        (pdf(fixture, fixture.minor.id), StatusCode::NOT_FOUND),
        (format!("{root}/health-history"), StatusCode::SEE_OTHER),
        (
            format!(
                "{root}/health-history?person_id={}&start_date={END}&end_date={START}",
                fixture.adult.id
            ),
            StatusCode::SEE_OTHER,
        ),
    ] {
        let reply = server
            .get(&path)
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(reply.status_code(), status, "{path}");
        assert!(!reply.as_bytes().starts_with(b"%PDF"));
        assert!(!reply.text().contains(&foreign.household.slug));
        if status == StatusCode::SEE_OTHER {
            assert_eq!(reply.header(header::LOCATION), root.as_str());
            assert_eq!(reply.header(header::CACHE_CONTROL), "no-store");
        }
    }
    assert!(downloads(fixture).await.is_empty());
    foreign.close().await;
    close_page_server(boot, server, app).await;
}

async fn withdraw_guardian(db: &impl ConnectionTrait, child: i64, guardian: i64) {
    let update = Query::update()
        .table("guardian_declarations")
        .value("withdrawn_at", Expr::expr(Func::cust("clock_timestamp")))
        .value("revision", 2)
        .and_where(Expr::col("subject_person_id").eq(child))
        .and_where(Expr::col("guardian_person_id").eq(guardian))
        .and_where(Expr::col("withdrawn_at").is_null())
        .to_owned();
    let result = db
        .execute_raw(db.get_database_backend().build(&update))
        .await
        .unwrap();
    assert_eq!(result.rows_affected(), 1);
}

#[tokio::test]
async fn report_waits_for_guardians_before_locking_the_household_for_schedule_refresh() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let child = guarded_child(&app).await;
    let guardian = fixture.adult.id;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let path = base(fixture);
    let option = format!("<option value=\"{child}\">Synthetic guarded child</option>");
    let before = signed_in_page::page_html(&server, &path, &cookie).await;
    assert!(before.contains(&option));

    let held = fixture.admin.begin().await.unwrap();
    let declaration = Query::select()
        .column("id")
        .from("guardian_declarations")
        .and_where(Expr::col("subject_person_id").eq(child))
        .and_where(Expr::col("guardian_person_id").eq(guardian))
        .and_where(Expr::col("withdrawn_at").is_null())
        .lock(LockType::Update)
        .to_owned();
    held.query_one_raw(held.get_database_backend().build(&declaration))
        .await
        .unwrap()
        .unwrap();
    let request = server.get(&path).add_header("cookie", cookie);
    let withdraw = async {
        wait_for_share(&fixture.admin, &held, "%guardian_declarations%FOR SHARE%").await;
        let probe = fixture.admin.begin().await.unwrap();
        let household = households::Entity::find_by_id(fixture.household.id)
            .lock_with_behavior(LockType::Update, LockBehavior::Nowait)
            .one(&probe)
            .await;
        probe.rollback().await.unwrap();
        withdraw_guardian(&held, child, guardian).await;
        held.commit().await.unwrap();
        household
    };
    let (reply, household) = tokio::join!(request, withdraw);
    assert!(
        matches!(&household, Ok(Some(_))),
        "Report already held the household while waiting for the declaration: {household:?}"
    );
    assert_eq!(reply.status_code(), StatusCode::OK);
    assert!(reply.text().contains("Synthetic guarded child"));
    assert!(!reply.text().contains(&option));
    close_page_server(boot, server, app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn guardian_withdrawal_at_health_history_audit_withholds_pdf_and_rolls_back_download() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let child = guarded_child(&app).await;
    let guardian = fixture.adult.id;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let (server, armed) = change_after_query(
        &app,
        "INSERT INTO \"security_audit_events\"",
        async move || {
            withdraw_guardian(&admin, child, guardian).await;
        },
    )
    .await;
    armed.store(true, Ordering::SeqCst);
    let reply = server
        .get(&pdf(fixture, child))
        .add_header("cookie", cookie)
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(reply.status_code(), StatusCode::FORBIDDEN);
    assert!(!reply.as_bytes().starts_with(b"%PDF"));
    assert!(downloads(fixture).await.is_empty());
    drop(server);
    app.close().await;
}

fn underage(actor: &people::Model) -> people::ActiveModel {
    let mut changed = actor.clone().into_active_model();
    changed.person_type = Set(1);
    changed.has_capacity = Set(false);
    changed.date_of_birth = Set(Some("2020-01-01".parse().unwrap()));
    changed
}

#[tokio::test]
async fn member_losing_adult_status_during_shared_schedule_refresh_cannot_read_reports() {
    for suffix in ["", "/weekly/2025-01-06"] {
        let app = Application::new().await;
        let fixture = &app.fixture;
        fixture.member().await;
        let cookie = platform::fixture_session(&app, fixture.account.id).await;
        let (boot, server) = boot_page_server(&app).await;
        let held = fixture.admin.begin().await.unwrap();
        households::Entity::find_by_id(fixture.household.id)
            .lock_exclusive()
            .one(&held)
            .await
            .unwrap()
            .unwrap();
        let path = format!("{}{suffix}", base(fixture));
        let request = server.get(&path).add_header("cookie", cookie.as_str());
        let change = async {
            wait_for_share(&fixture.admin, &held, "%households%FOR UPDATE%").await;
            underage(&fixture.adult).update(&held).await.unwrap();
            held.commit().await.unwrap();
        };
        let (reply, ()) = tokio::join!(request, change);
        assert_eq!(reply.status_code(), StatusCode::FORBIDDEN, "{path}");
        assert!(!reply.text().contains(&fixture.adult.name));
        assert!(!reply.text().contains("Weekly activity"));
        close_page_server(boot, server, app).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adult_status_loss_at_health_history_download_audit_rolls_back_and_withholds_pdf() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    fixture.member().await;
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let admin = fixture.admin.clone();
    let actor = fixture.adult.clone();
    let (server, armed) = change_after_query(
        &app,
        "INSERT INTO \"security_audit_events\"",
        async move || {
            underage(&actor).update(&admin).await.unwrap();
        },
    )
    .await;
    armed.store(true, Ordering::SeqCst);
    let reply = server
        .get(&pdf(fixture, fixture.adult.id))
        .add_header("cookie", cookie)
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(reply.status_code(), StatusCode::FORBIDDEN);
    assert!(!reply.as_bytes().starts_with(b"%PDF"));
    assert!(downloads(fixture).await.is_empty());
    drop(server);
    app.close().await;
}
