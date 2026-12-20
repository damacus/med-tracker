use super::*;
use med_tracker::models::{_entities::versions, access};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, Set,
    sea_query::{Expr, ExprTrait, Query},
};

async fn declared_minor(fixture: &RequestFixture, api: &TestServer, token: &str) -> i64 {
    let created = api
        .post(&format!(
            "/api/v1/households/{}/people",
            fixture.household.id
        ))
        .add_header("authorization", format!("Bearer {token}"))
        .json(&json!({"person": {
            "name": "Fictional child",
            "date_of_birth": "2016-01-01",
            "person_type": "minor",
            "has_capacity": false,
            "initial_guardian_declaration": true
        }}))
        .await;
    assert_eq!(created.status_code(), 201, "{}", created.text());
    created.json::<Value>()["data"]["id"].as_i64().unwrap()
}

async fn assert_referral_audit(
    fixture: &RequestFixture,
    request_id: &str,
    subject: i64,
    event: &str,
) {
    let audit = versions::Entity::find()
        .filter(versions::Column::RequestId.eq(request_id))
        .filter(versions::Column::ItemType.eq("AccountClinicalAccess"))
        .filter(versions::Column::Event.eq(event))
        .one(&fixture.admin)
        .await
        .unwrap()
        .expect("clinical audit event");
    assert_eq!(audit.item_id, fixture.account.id);
    assert_eq!(audit.audit_context["subject_person_id"], subject);
    assert_eq!(
        audit.audit_context["actor_person_id"],
        fixture.account.person_id
    );
    assert!(!audit.audit_context.to_string().contains("Fictional"));
}

#[tokio::test]
async fn guardian_referral_rechecks_saved_links_and_mobile_writes_after_withdrawal() {
    let (fixture, boot) = boot_request_fixture().await;
    let token = fixture.token().await;
    let api = server(&boot);
    let subject = declared_minor(&fixture, &api, &token).await;
    let collection = format!("/api/v1/auth/people/{subject}/referrals");
    let created = api
        .post(&collection)
        .add_header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "title": "Fictional paediatric assessment",
            "evidence": {"status": "planned", "source": "Fictional letter", "event_date": "2025-03"}
        }))
        .await;
    assert_eq!(created.status_code(), 201, "{}", created.text());
    assert_referral_audit(
        &fixture,
        created.header("x-request-id").to_str().unwrap(),
        subject,
        "personal_history_write",
    )
    .await;
    let record = created.json::<Value>();
    let id = record["data"]["id"].as_str().unwrap();
    let entry = &record["data"]["evidence"][0];
    assert_eq!(entry["recorded_by"]["name"], json!(fixture.account.name));
    assert_eq!(entry["event_date"], "2025-03");
    let get = |url: &str| {
        api.get(url)
            .add_header("authorization", format!("Bearer {token}"))
    };
    assert_eq!(get(&collection).await.json::<Value>()["data"][0]["id"], id);
    assert_eq!(
        get("/api/v1/auth/referrals").await.json::<Value>()["data"],
        json!([])
    );
    let detail = format!("{collection}/{id}");
    assert_eq!(get(&detail).await.json::<Value>(), record);
    assert_eq!(
        get(&format!("/api/v1/auth/referrals/{id}"))
            .await
            .status_code(),
        404
    );
    let update = || {
        api.post(&format!("{detail}/evidence"))
            .add_header("authorization", format!("Bearer {token}"))
            .json(&json!({"kind": "current", "evidence": {"status": "sent", "source": "Fictional call"}}))
    };
    let updated = update().await;
    assert_eq!(updated.status_code(), 201);
    assert_referral_audit(
        &fixture,
        updated.header("x-request-id").to_str().unwrap(),
        subject,
        "personal_history_write",
    )
    .await;
    let mut browser = server(&boot);
    browser.save_cookies();
    install_browser_session(&mut browser, &boot, fixture.account.id).await;
    let saved = format!("/profile/care-history/{subject}/referrals/{id}");
    let response = browser.get(&saved).await;
    assert_eq!(response.status_code(), 200);
    assert!(response.text().contains("Fictional paediatric assessment"));
    assert_referral_audit(
        &fixture,
        response.header("x-request-id").to_str().unwrap(),
        subject,
        "personal_history_read",
    )
    .await;
    let withdrawal = Query::update()
        .table("guardian_declarations")
        .value("withdrawn_at", chrono::Utc::now())
        .value("revision", 2)
        .and_where(Expr::col("subject_person_id").eq(subject))
        .and_where(Expr::col("guardian_person_id").eq(fixture.account.person_id))
        .to_owned();
    let withdrawn = fixture
        .admin
        .execute_raw(fixture.admin.get_database_backend().build(&withdrawal))
        .await
        .unwrap();
    assert_eq!(withdrawn.rows_affected(), 1);
    for response in [
        get(&collection).await,
        get(&detail).await,
        update().await,
        browser.get(&saved).await,
    ] {
        assert_eq!(response.status_code(), 404);
        assert!(!response.text().contains("Fictional paediatric assessment"));
        assert_eq!(response.header("cache-control"), "no-store");
        assert_referral_audit(
            &fixture,
            response.header("x-request-id").to_str().unwrap(),
            subject,
            "personal_history_denied",
        )
        .await;
    }
    drop(browser);
    drop(api);
    close_request(fixture, boot).await;
}

fn revision(body: &str) -> String {
    body.split("name=\"revision\" value=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn guardian_referral_browser_form_cannot_be_retargeted_to_the_guardian() {
    let (fixture, boot) = boot_request_fixture().await;
    let token = fixture.token().await;
    let mut browser = server(&boot);
    let subject = declared_minor(&fixture, &browser, &token).await;
    browser.save_cookies();
    install_browser_session(&mut browser, &boot, fixture.account.id).await;
    let ward = format!("/profile/care-history/{subject}/referrals");
    let own = format!(
        "/profile/care-history/{}/referrals",
        fixture.account.person_id
    );
    let form = browser.get(&format!("{ward}?form=true")).await;
    assert_eq!(form.status_code(), 200);
    let html = form.text();
    let csrf = administration_overview::authenticity_token(&html).unwrap();
    let initial = revision(&html);
    let submit = |url: &str| {
        browser
            .post(url)
            .add_header("sec-fetch-site", "same-origin")
            .form(&[
                ("authenticity_token", csrf),
                ("revision", initial.as_str()),
                ("title", "Fictional paediatric scan"),
                ("status", "planned"),
                ("source", "Fictional letter"),
                ("event_date", ""),
                ("private_notes", ""),
                ("expected_window", ""),
                ("factual_update", ""),
            ])
    };
    let crossed = submit(&own).await;
    assert!(matches!(crossed.status_code().as_u16(), 403 | 404 | 409));
    assert!(!crossed.text().contains("Fictional paediatric scan"));
    let saved = submit(&ward).await;
    assert_eq!(saved.status_code(), 303);
    let location = saved.header("location");
    let location = location.to_str().unwrap();
    assert!(location.starts_with(&format!("{ward}/")));
    assert_eq!(
        browser
            .get(&location.replacen(&ward, &own, 1))
            .await
            .status_code(),
        404
    );
    assert!(
        !browser
            .get(&own)
            .await
            .text()
            .contains("Fictional paediatric scan")
    );
    assert!(
        browser
            .get(location)
            .await
            .text()
            .contains("Fictional paediatric scan")
    );
    drop(browser);
    close_request(fixture, boot).await;
}

#[tokio::test]
async fn private_referral_access_rejects_other_accounts_and_household_credentials() {
    let (fixture, boot) = boot_request_fixture().await;
    let other = RequestFixture::new().await;
    let token = fixture.token().await;
    let other_token = other.token().await;
    let household_token = fixture.credential("referral-household");
    fixture.session(&household_token).await;
    let request = server(&boot);
    let collection = "/api/v1/auth/referrals";
    let created = request
        .post(collection)
        .add_header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "title": "Fictional hearing assessment",
            "evidence": {"status": "booked", "source": "Fictional letter", "private_notes": "Private"}
        }))
        .await;
    assert_eq!(created.status_code(), 201, "{}", created.text());
    let created = created.json::<Value>();
    let id = created["data"]["id"].as_str().unwrap();
    let foreign = request
        .get(&format!("{collection}/{id}"))
        .add_header("authorization", format!("Bearer {other_token}"))
        .await;
    assert_eq!(foreign.status_code(), 404);
    assert!(!foreign.text().contains("Fictional hearing assessment"));
    let denial = versions::Entity::find()
        .filter(versions::Column::RequestId.eq(foreign.header("x-request-id").to_str().unwrap()))
        .filter(versions::Column::Event.eq("personal_history_denied"))
        .one(&other.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(denial.item_id, other.account.id);
    assert_eq!(denial.audit_context["policy_query"], "read_self_referrals");
    let foreign_write = request
        .post(&format!("{collection}/{id}/evidence"))
        .add_header("authorization", format!("Bearer {other_token}"))
        .json(&json!({"kind": "current", "evidence": {"status": "closed", "source": "Fictional letter"}}))
        .await;
    assert_eq!(foreign_write.status_code(), 404);
    let foreign_list = request
        .get(collection)
        .add_header("authorization", format!("Bearer {other_token}"))
        .await;
    assert_eq!(foreign_list.status_code(), 200);
    assert_eq!(foreign_list.json::<Value>()["data"], json!([]));
    let household = request
        .get(collection)
        .add_header("authorization", format!("Bearer {household_token}"))
        .await;
    assert_eq!(household.status_code(), 403);
    let referral_id = uuid::Uuid::parse_str(id).unwrap();
    for (scope, visible) in [(fixture.scope(), true), (other.scope(), false)] {
        let tenant = access::begin(&fixture.runtime, &scope, None).await.unwrap();
        let db = tenant.transaction();
        for (table, column) in [("referrals", "id"), ("referral_evidence", "referral_id")] {
            let query = Query::select()
                .column("id")
                .from(table)
                .and_where(Expr::col(column).eq(referral_id))
                .to_owned();
            let row = db
                .query_one_raw(db.get_database_backend().build(&query))
                .await
                .unwrap();
            assert_eq!(row.is_some(), visible, "{table}");
        }
        tenant.commit().await.unwrap();
    }
    let mut membership = fixture.membership.clone().into_active_model();
    membership.status = Set("revoked".into());
    membership.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
    membership.update(&fixture.admin).await.unwrap();
    let mut account = fixture.account.clone().into_active_model();
    account.name = Set(Some("Changed fictional display name".into()));
    account.update(&fixture.admin).await.unwrap();
    let retained = request
        .get(&format!("{collection}/{id}"))
        .add_header("authorization", format!("Bearer {token}"))
        .await;
    assert_eq!(retained.status_code(), 200, "{}", retained.text());
    assert_eq!(retained.json::<Value>(), created);
    let audit = versions::Entity::find()
        .filter(versions::Column::RequestId.eq(retained.header("x-request-id").to_str().unwrap()))
        .filter(versions::Column::Event.eq("personal_history_read"))
        .one(&fixture.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(audit.item_id, fixture.account.id);
    assert_eq!(audit.audit_context["policy_query"], "read_self_referrals");
    assert!(
        !audit
            .audit_context
            .to_string()
            .contains("Fictional hearing assessment")
    );
    drop(request);
    other.close().await;
    close_request(fixture, boot).await;
}

#[tokio::test]
async fn private_referral_browser_checks_owner_csrf_and_original_attribution() {
    let (fixture, boot) = boot_request_fixture().await;
    let mut account = fixture.account.clone().into_active_model();
    account.name = Set(Some("Fictional Alex".into()));
    let account = account.update(&fixture.admin).await.unwrap();
    let mut browser = server(&boot);
    browser.save_cookies();
    install_browser_session(&mut browser, &boot, account.id).await;
    let base = format!("/profile/care-history/{}/referrals", account.person_id);
    let minor = format!("/profile/care-history/{}/referrals", fixture.minor.id);
    let add = browser.get(&format!("{base}?form=true")).await;
    assert_eq!(add.status_code(), 200);
    let html = add.text();
    let csrf = administration_overview::authenticity_token(&html).unwrap();
    let initial = revision(&html);
    let submit = |url: &str, token: &str| {
        browser
            .post(url)
            .add_header("sec-fetch-site", "same-origin")
            .form(&[
                ("authenticity_token", token),
                ("revision", initial.as_str()),
                ("title", "Fictional scan"),
                ("status", "planned"),
                ("source", "Fictional call"),
                ("event_date", "2020-01"),
                ("private_notes", "Private example"),
                ("expected_window", "Around twelve weeks"),
                ("factual_update", "Agreed at the appointment"),
            ])
    };
    assert_eq!(submit(&base, "invalid").await.status_code(), 403);
    assert_eq!(submit(&minor, csrf).await.status_code(), 404);
    assert!(!browser.get(&base).await.text().contains("Fictional scan"));
    let saved = submit(&base, csrf).await;
    assert_eq!(saved.status_code(), 303);
    let detail = saved.header("location").to_str().unwrap().to_owned();
    assert_eq!(submit(&base, csrf).await.status_code(), 409);
    let edit = format!("{detail}&form=true");
    let previous = revision(&browser.get(&edit).await.text());
    let correct = |rev: &str, status: &str| {
        browser
            .post(&detail)
            .add_header("sec-fetch-site", "same-origin")
            .form(&[
                ("authenticity_token", csrf),
                ("revision", rev),
                ("status", status),
                ("kind", "correction"),
                ("source", "Fictional update"),
                ("event_date", ""),
                ("factual_update", ""),
                ("private_notes", ""),
                ("expected_window", ""),
            ])
    };
    let (a, b) = tokio::join!(correct(&previous, "sent"), correct(&previous, "sent"));
    let mut statuses = [a.status_code().as_u16(), b.status_code().as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [303, 409]);
    let current = revision(&browser.get(&edit).await.text());
    assert_eq!(correct(&current, "closed").await.status_code(), 303);
    assert_eq!(correct(&previous, "sent").await.status_code(), 409);
    assert!(
        browser
            .get(&format!("{base}?past=true"))
            .await
            .text()
            .contains("Fictional scan")
    );
    let invalid = browser.get(&format!("{base}?after=private-example")).await;
    assert_eq!(invalid.status_code(), 400);
    assert_eq!(invalid.header("cache-control"), "no-store");
    assert!(!invalid.text().contains("private-example"));
    let mut changed = account.into_active_model();
    changed.name = Set(Some("Later fictional name".into()));
    changed.update(&fixture.admin).await.unwrap();
    let response = browser.get(&detail).await;
    assert_eq!(response.status_code(), 200);
    assert_eq!(response.header("cache-control"), "no-store");
    assert_eq!(response.header("referrer-policy"), "no-referrer");
    assert!(response.text().contains("Recorded by Fictional Alex"));
    assert!(response.text().contains("Private example"));
    let audit = versions::Entity::find()
        .filter(versions::Column::RequestId.eq(response.header("x-request-id").to_str().unwrap()))
        .filter(versions::Column::Event.eq("personal_history_read"))
        .one(&fixture.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(audit.audit_context["policy_query"], "read_self_referrals");
    let mut other = server(&boot);
    install_browser_session(&mut other, &boot, fixture.foreign.account.id).await;
    let foreign_base = format!(
        "/profile/care-history/{}/referrals",
        fixture.foreign.account.person_id
    );
    for url in [detail.replace(&base, &foreign_base), detail] {
        let denied = other.get(&url).await;
        assert_eq!(denied.status_code(), 404);
        assert!(!denied.text().contains("Private example"));
    }
    drop(other);
    drop(browser);
    close_request(fixture, boot).await;
}
