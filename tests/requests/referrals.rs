use super::*;
use med_tracker::models::{_entities::versions, access};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, Set,
    sea_query::{Expr, ExprTrait, Query},
};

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
    let revision = |body: &str| {
        body.split("name=\"revision\" value=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .to_owned()
    };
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
