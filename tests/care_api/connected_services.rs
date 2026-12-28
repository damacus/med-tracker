use super::fixture::Fixture;
use chrono::Utc;
use sea_orm::{
    ConnectionTrait, DatabaseTransaction, DbErr, TransactionTrait,
    sea_query::{Expr, ExprTrait, Func, Query},
};
use uuid::Uuid;

#[tokio::test]
async fn connected_services_personal_routes_are_private() {
    use super::{
        Application, platform,
        signed_in_page::{boot_page_server, close_page_server},
    };
    let mut app = Application::new().await;
    app.context.config.settings.as_mut().unwrap()["withings"] = serde_json::json!({
        "simulator":true,"key": "a7".repeat(32), "redirect_uri":"http://127.0.0.1:5150/profile/connected-services/withings/callback"
    });
    let token = app.token().await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let path = "/profile/connected-services";
    let response = server.get(path).add_header("cookie", cookie.as_str()).await;
    assert_eq!(response.status_code().as_u16(), 200);
    assert_eq!(response.header("cache-control"), "no-store");
    assert!(response.text().contains("Connect Withings"));
    assert!(!response.text().contains("medtracker-local-secret"));
    let cookies = format!(
        "{cookie}; medtracker_csrf={}",
        response.cookie("medtracker_csrf").value()
    );
    let csrf = platform::hidden_field(&response.text(), "authenticity_token");
    let started = server
        .post(path)
        .add_header("cookie", cookies.as_str())
        .add_header("sec-fetch-site", "same-origin")
        .form(&[
            ("action", "connect"),
            ("authenticity_token", csrf.as_str()),
            ("start", "2026-01-01"),
            ("measurements", "on"),
        ])
        .await;
    assert_eq!(started.status_code().as_u16(), 303);
    let destination = url::Url::parse(started.header("location").to_str().unwrap()).unwrap();
    assert_eq!(destination.host_str(), Some("127.0.0.1"));
    let state = destination
        .query_pairs()
        .find(|(name, _)| name == "state")
        .unwrap()
        .1;
    let declined = format!("{path}/withings/callback?state={state}&error=access_denied");
    let mut cookies = cookie.clone();
    for entry in started.iter_cookies() {
        cookies.push_str("; ");
        cookies.push_str(entry.name());
        cookies.push('=');
        cookies.push_str(entry.value());
    }
    let callback = server
        .get(&declined)
        .add_header("cookie", cookies.as_str())
        .await;
    assert_eq!(callback.status_code().as_u16(), 303);
    let replay = server
        .get(&declined)
        .add_header("cookie", cookies.as_str())
        .await;
    assert_eq!(replay.status_code().as_u16(), 403);
    let denied = server
        .get("/api/v1/auth/profile/connected-services/withings/observations")
        .await;
    assert_eq!(denied.status_code().as_u16(), 401);
    let unavailable = server
        .method(
            axum::http::Method::HEAD,
            "/api/v1/auth/profile/connected-services/withings/observations",
        )
        .add_header("authorization", format!("Bearer {token}"))
        .await;
    assert_eq!(unavailable.status_code().as_u16(), 404);
    assert!(unavailable.as_bytes().is_empty());
    assert_eq!(unavailable.header("cache-control"), "no-store");
    for query in [
        "before_id=bad",
        "before_time=bad",
        "before_time=2026-01-01T00:00:00Z",
        "before_id=00000000-0000-0000-0000-000000000001",
    ] {
        let invalid = server
            .get(&format!(
                "/api/v1/auth/profile/connected-services/withings/observations?{query}"
            ))
            .add_header("authorization", format!("Bearer {token}"))
            .await;
        assert_eq!(invalid.status_code().as_u16(), 422);
        assert_eq!(
            invalid.json::<serde_json::Value>()["error"]["code"],
            "validation_failed"
        );
    }
    let denied = server
        .post(path)
        .add_header("cookie", cookie.as_str())
        .form(&[("action", "delete")])
        .await;
    assert_eq!(denied.status_code().as_u16(), 403);
    close_page_server(boot, server, app).await;
}

async fn set_account(db: &DatabaseTransaction, account_id: i64) -> Result<(), DbErr> {
    let query = Query::select()
        .expr(Func::cust("pg_catalog.set_config").args([
            Expr::val("med_tracker.current_account_id"),
            Expr::val(account_id.to_string()),
            Expr::val(true),
        ]))
        .to_owned();
    db.execute_raw(db.get_database_backend().build(&query))
        .await?;
    Ok(())
}

#[tokio::test]
async fn connected_services_storage_requires_personal_authority() {
    let fixture = Fixture::new().await;
    let other = fixture.foreign_household().await;
    let transaction = fixture.runtime.begin().await.unwrap();
    let connection_id = Uuid::new_v4();
    let observation_id = Uuid::new_v4();
    let now = Utc::now();
    let profile = Uuid::new_v4().to_string();
    set_account(&transaction, fixture.account.id).await.unwrap();

    let connection = Query::insert()
        .into_table("connected_service_connections")
        .columns([
            "id",
            "person_id",
            "provider",
            "external_profile_hash",
            "credentials",
            "categories",
            "start_date",
            "generation",
        ])
        .values_panic([
            connection_id.into(),
            fixture.account.person_id.into(),
            "withings".into(),
            profile.into(),
            vec![1_u8, 2, 3].into(),
            serde_json::json!(["weight"]).into(),
            now.date_naive().into(),
            1_i64.into(),
        ])
        .to_owned();
    transaction
        .execute_raw(transaction.get_database_backend().build(&connection))
        .await
        .unwrap();
    let state = Query::insert()
        .into_table("connected_service_sync_states")
        .columns(["connection_id", "category", "last_success"])
        .values_panic([connection_id.into(), "weight".into(), now.into()])
        .to_owned();
    transaction
        .execute_raw(transaction.get_database_backend().build(&state))
        .await
        .unwrap();
    let observation = Query::insert()
        .into_table("connected_service_observations")
        .columns([
            "id",
            "connection_id",
            "category",
            "external_id_hash",
            "modified",
            "observed_at",
            "payload",
        ])
        .values_panic([
            observation_id.into(),
            connection_id.into(),
            "weight".into(),
            Uuid::new_v4().to_string().into(),
            now.into(),
            now.into(),
            vec![4_u8, 5, 6].into(),
        ])
        .to_owned();
    transaction
        .execute_raw(transaction.get_database_backend().build(&observation))
        .await
        .unwrap();

    for (table, key) in [
        ("connected_service_connections", "id"),
        ("connected_service_sync_states", "connection_id"),
        ("connected_service_observations", "connection_id"),
    ] {
        let query = Query::select()
            .column(key)
            .from(table)
            .and_where(Expr::col(key).eq(connection_id))
            .to_owned();
        set_account(&transaction, fixture.account.id).await.unwrap();
        assert!(
            transaction
                .query_one_raw(transaction.get_database_backend().build(&query))
                .await
                .unwrap()
                .is_some(),
            "owner visibility in {table}"
        );
        set_account(&transaction, other.account.id).await.unwrap();
        assert!(
            transaction
                .query_one_raw(transaction.get_database_backend().build(&query))
                .await
                .unwrap()
                .is_none(),
            "cross-account visibility in {table}"
        );
    }

    transaction.rollback().await.unwrap();
    other.close().await;
    fixture.close().await;
}

#[tokio::test]
async fn connected_services_oauth_attempts_are_private_and_single_use() {
    let fixture = Fixture::new().await;
    let other = fixture.foreign_household().await;
    let transaction = fixture.runtime.begin().await.unwrap();
    let person = fixture.account.person_id;
    let account = fixture.account.id;
    let state = Uuid::new_v4();
    let expired = Uuid::new_v4();
    let now = Utc::now();
    set_account(&transaction, account).await.unwrap();

    let table = "connected_service_oauth_attempts";
    let insert = Query::insert()
        .into_table(table)
        .columns(["person_id", "provider", "account_id", "state", "expires_at"])
        .values_panic([
            person.into(),
            "withings".into(),
            account.into(),
            state.into(),
            (now + chrono::Duration::minutes(10)).into(),
        ])
        .values_panic([
            person.into(),
            "other".into(),
            account.into(),
            expired.into(),
            (now - chrono::Duration::minutes(10)).into(),
        ])
        .to_owned();
    let backend = transaction.get_database_backend();
    transaction
        .execute_raw(backend.build(&insert))
        .await
        .unwrap();

    let consume = |provider: &'static str, state: Uuid| {
        Query::delete()
            .from_table(table)
            .and_where(Expr::col("provider").eq(provider))
            .and_where(Expr::col("person_id").eq(person))
            .and_where(Expr::col("account_id").eq(account))
            .and_where(Expr::col("state").eq(state))
            .and_where(Expr::col("expires_at").gt(Func::cust("pg_catalog.clock_timestamp")))
            .to_owned()
    };
    let live = backend.build(&consume("withings", state));
    set_account(&transaction, other.account.id).await.unwrap();
    assert_eq!(
        transaction
            .execute_raw(live.clone())
            .await
            .unwrap()
            .rows_affected(),
        0
    );
    set_account(&transaction, account).await.unwrap();
    let expired = backend.build(&consume("other", expired));
    assert_eq!(
        transaction
            .execute_raw(expired)
            .await
            .unwrap()
            .rows_affected(),
        0
    );
    assert_eq!(
        transaction
            .execute_raw(live.clone())
            .await
            .unwrap()
            .rows_affected(),
        1
    );
    assert_eq!(
        transaction.execute_raw(live).await.unwrap().rows_affected(),
        0
    );

    transaction.rollback().await.unwrap();
    other.close().await;
    fixture.close().await;
}
