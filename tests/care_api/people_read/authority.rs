use super::*;
use crate::signed_in_page::{
    ActorChange, assert_actor_change_denied, change_after_query, wait_for_share,
};
use sea_orm::{
    TransactionTrait,
    sea_query::{Expr, ExprTrait, Func, Query},
};
use std::sync::atomic::Ordering;

#[tokio::test]
async fn permission_version_drift_after_actor_lookup_denies_both_pages() {
    for section in SECTIONS {
        let app = Application::new_single_connection(None).await;
        let url = path(&app.fixture, section);
        let expected = app.fixture.minor.name.clone();
        assert_actor_change_denied(app, &url, &expected, ActorChange::ChangePermissions).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn suspension_after_loading_portraits_blocks_disclosure() {
    for section in SECTIONS {
        let app = Application::new().await;
        let fixture = &app.fixture;
        let url = path(fixture, section);
        let cookie = platform::fixture_session(&app, fixture.account.id).await;
        let admin = fixture.admin.clone();
        let participant = fixture.minor_membership.clone();
        let (server, armed) = change_after_query(&app, "account_avatars", async move || {
            let mut suspended = participant.clone().into_active_model();
            suspended.status = Set("suspended".into());
            suspended.update(&admin).await.unwrap();
        })
        .await;
        let initial = page_html(&server, &url, &cookie).await;
        assert!(initial.as_str().contains(&fixture.minor.name));
        armed.store(true, Ordering::SeqCst);
        let denied = server.get(&url).add_header("cookie", cookie.as_str()).await;
        assert!(!armed.load(Ordering::SeqCst));
        assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
        assert!(!denied.text().as_str().contains(&fixture.minor.name));
        let changed = page_html(&server, &url, &cookie).await;
        assert_rows(
            &Html::parse_document(&changed),
            fixture,
            section,
            &[fixture.adult.id, fixture.dependent.id],
            None,
        );
        drop(server);
        app.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_participants_avatar_opt_out_after_loading_portraits_hides_the_image() {
    for section in SECTIONS {
        let app = Application::new().await;
        let fixture = &app.fixture;
        let url = path(fixture, section);
        let cookie = platform::fixture_session(&app, fixture.account.id).await;
        let subject = fixture.foreign_household().await;
        let admin = fixture.admin.clone();
        membership(fixture.household.id, subject.account.person_id)
            .insert(&admin)
            .await
            .unwrap();
        let digest = hex::encode(Sha256::digest(subject.account.email.as_bytes()));
        let mut account = subject.account.clone().into_active_model();
        account.preferences = Set(json!({"gravatar_enabled": true}));
        let opted_in = account.update(&admin).await.unwrap();
        let (server, armed) = change_after_query(&app, "account_avatars", async move || {
            let mut account = opted_in.clone().into_active_model();
            account.preferences = Set(json!({"gravatar_enabled": false}));
            account.update(&admin).await.unwrap();
        })
        .await;
        let initial = page_html(&server, &url, &cookie).await;
        let image = Selector::parse("#main img[data-avatar-image]").unwrap();
        assert!(
            Html::parse_document(&initial)
                .select(&image)
                .any(|img| img.attr("src").is_some_and(|src| src.contains(&digest)))
        );
        armed.store(true, Ordering::SeqCst);
        let changed = page_html(&server, &url, &cookie).await;
        assert!(!armed.load(Ordering::SeqCst));
        assert!(!changed.as_str().contains(&digest));
        assert_rows(
            &Html::parse_document(&changed),
            fixture,
            section,
            &[
                fixture.adult.id,
                fixture.minor.id,
                fixture.dependent.id,
                subject.account.person_id,
            ],
            None,
        );
        drop(server);
        subject.close().await;
        app.close().await;
    }
}

pub(crate) async fn guarded_child(app: &Application) -> i64 {
    let response = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/people",
            app.origin, app.fixture.household.id
        ))
        .bearer_auth(app.token().await)
        .json(&json!({"person": {
            "name": "Synthetic guarded child", "person_type": "minor",
            "date_of_birth": "2020-01-01", "has_capacity": false,
            "initial_guardian_declaration": true
        }}))
        .send()
        .await
        .unwrap();
    Application::assert_status(response, 201).await["data"]["id"]
        .as_i64()
        .unwrap()
}

#[tokio::test]
async fn people_waits_for_guardian_withdrawal_then_removes_only_the_childs_manage_action() {
    let app = Application::new().await;
    let fixture = &app.fixture;
    let child = guarded_child(&app).await;
    let url = path(fixture, "people");
    let cookie = platform::fixture_session(&app, fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let action = |id| {
        format!(
            "/households/{}/add-medication?person_id={id}\"",
            fixture.household.slug
        )
    };
    let initial = page_html(&server, &url, &cookie).await;
    assert!(initial.contains(&action(child)));

    let held = fixture.admin.begin().await.unwrap();
    let update = Query::update()
        .table("guardian_declarations")
        .value("withdrawn_at", Expr::expr(Func::cust("clock_timestamp")))
        .value("revision", 2)
        .and_where(Expr::col("subject_person_id").eq(child))
        .and_where(Expr::col("guardian_person_id").eq(fixture.adult.id))
        .and_where(Expr::col("withdrawn_at").is_null())
        .to_owned();
    let result = held
        .execute_raw(held.get_database_backend().build(&update))
        .await
        .unwrap();
    assert_eq!(result.rows_affected(), 1);
    let withdraw = async {
        wait_for_share(&fixture.admin, &held, "%guardian_declarations%FOR SHARE%").await;
        held.commit().await.unwrap();
    };
    let (changed, ()) = tokio::join!(page_html(&server, &url, &cookie), withdraw);
    assert!(changed.contains("Synthetic guarded child"));
    assert!(!changed.contains(&action(child)));
    assert!(changed.contains(&action(fixture.adult.id)));
    close_page_server(boot, server, app).await;
}
