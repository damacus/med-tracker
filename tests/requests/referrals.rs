use super::*;
use med_tracker::models::{_entities::versions, access};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, Set,
    sea_query::{Expr, ExprTrait, Func, LockType, Query},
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

async fn create_referral(api: &TestServer, token: &str, collection: &str) -> uuid::Uuid {
    let response = api
        .post(collection)
        .add_header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "title": "Fictional referral",
            "evidence": {"status": "planned", "source": "Fictional letter"}
        }))
        .await;
    assert_eq!(response.status_code(), 201, "{}", response.text());
    uuid::Uuid::parse_str(response.json::<Value>()["data"]["id"].as_str().unwrap()).unwrap()
}

#[tokio::test]
async fn guardian_referral_requires_first_party_credentials_and_an_effective_declaration() {
    let (fixture, boot) = boot_request_fixture().await;
    let api = server(&boot);
    let token = fixture.token().await;
    let subject = declared_minor(&fixture, &api, &token).await;
    let collection = format!("/api/v1/auth/people/{subject}/referrals");
    for bad_path in [
        "/api/v1/auth/people/not-a-person/referrals".to_string(),
        format!("{collection}/not-a-referral"),
    ] {
        let invalid = api
            .get(&bad_path)
            .add_header("authorization", format!("Bearer {token}"))
            .await;
        assert_eq!(invalid.status_code(), 404);
        assert_eq!(invalid.header("cache-control"), "no-store");
        assert!(!invalid.text().contains("not-a-"));
    }
    let session = fixture.credential("referral-household-session");
    fixture.session(&session).await;
    let application = fixture.credential("referral-household-application");
    fixture.app_token(&application).await;
    for credential in [session, application] {
        let response = api
            .get(&collection)
            .add_header("authorization", format!("Bearer {credential}"))
            .await;
        assert_eq!(response.status_code(), 403);
    }
    for denied in [
        fixture.minor.id,
        fixture.dependent.id,
        fixture.foreign.account.person_id,
    ] {
        let path = format!("/api/v1/auth/people/{denied}/referrals");
        let response = api.post(&path)
            .add_header("authorization", format!("Bearer {token}"))
            .json(&json!({"title": "Fictional referral", "evidence": {"status": "planned", "source": "Fictional letter"}}))
            .await;
        assert_eq!(response.status_code(), 404);
        assert_referral_audit(
            &fixture,
            response.header("x-request-id").to_str().unwrap(),
            denied,
            "personal_history_denied",
        )
        .await;
    }
    let mine = format!(
        "/api/v1/auth/people/{}/referrals",
        fixture.account.person_id
    );
    let own = create_referral(&api, &token, &mine).await;
    let cross = api
        .get(&format!("{collection}/{own}"))
        .add_header("authorization", format!("Bearer {token}"))
        .await;
    assert_eq!(cross.status_code(), 404);
    let legacy = api
        .get(&format!("/api/v1/auth/referrals/{own}"))
        .add_header("authorization", format!("Bearer {token}"))
        .await;
    assert_eq!(legacy.status_code(), 200);
    drop(api);
    close_request(fixture, boot).await;
}

#[tokio::test]
async fn guardian_referral_rls_selects_only_one_subject_and_never_falls_back_to_self() {
    let (fixture, boot) = boot_request_fixture().await;
    let api = server(&boot);
    let token = fixture.token().await;
    let subject = declared_minor(&fixture, &api, &token).await;
    let own = create_referral(&api, &token, "/api/v1/auth/referrals").await;
    let ward = create_referral(
        &api,
        &token,
        &format!("/api/v1/auth/people/{subject}/referrals"),
    )
    .await;
    let db = fixture.runtime.begin().await.unwrap();
    let backend = db.get_database_backend();
    let setting = |name: &'static str, value: String| {
        backend.build(
            &Query::select()
                .expr(Func::cust("pg_catalog.set_config").args([
                    Expr::val(name),
                    Expr::val(value),
                    Expr::val(true),
                ]))
                .to_owned(),
        )
    };
    db.execute_raw(setting(
        "med_tracker.current_account_id",
        fixture.account.id.to_string(),
    ))
    .await
    .unwrap();
    db.execute_raw(setting(
        "med_tracker.care_history_subject_id",
        subject.to_string(),
    ))
    .await
    .unwrap();
    for (mode, visible) in [("", Some(own)), ("true", Some(ward)), ("true", None)] {
        if visible.is_none() {
            db.execute_raw(setting(
                "med_tracker.care_history_subject_id",
                fixture.foreign.account.person_id.to_string(),
            ))
            .await
            .unwrap();
        }
        db.execute_raw(setting(
            "med_tracker.referral_subject_access",
            mode.to_string(),
        ))
        .await
        .unwrap();
        for (table, column) in [("referrals", "id"), ("referral_evidence", "referral_id")] {
            for id in [own, ward] {
                let query = Query::select()
                    .column("id")
                    .from(table)
                    .and_where(Expr::col(column).eq(id))
                    .to_owned();
                let row = db.query_one_raw(backend.build(&query)).await.unwrap();
                assert_eq!(row.is_some(), Some(id) == visible, "{table} with {mode}");
            }
        }
    }
    db.rollback().await.unwrap();
    drop(api);
    close_request(fixture, boot).await;
}

#[tokio::test]
async fn guardian_referral_rechecks_link_after_waiting_for_the_referral_lock() {
    assert_guardian_authority_after_lock(false).await;
}

#[tokio::test]
async fn guardian_referral_rechecks_oauth_expiry_after_waiting_for_the_referral_lock() {
    assert_guardian_authority_after_lock(true).await;
}

async fn assert_guardian_authority_after_lock(expire_token: bool) {
    let (fixture, boot) = boot_request_fixture().await;
    let api = server(&boot);
    let token = fixture.token().await;
    let subject = declared_minor(&fixture, &api, &token).await;
    let collection = format!("/api/v1/auth/people/{subject}/referrals");
    let id = create_referral(&api, &token, &collection).await;
    let blocker = fixture.admin.begin().await.unwrap();
    let backend = blocker.get_database_backend();
    let lock = Query::select()
        .column("id")
        .from("referrals")
        .and_where(Expr::col("id").eq(id))
        .lock(LockType::Update)
        .to_owned();
    assert!(
        blocker
            .query_one_raw(backend.build(&lock))
            .await
            .unwrap()
            .is_some()
    );
    if expire_token {
        let expire = Query::update()
            .table("oauth_grants")
            .value(
                "expires_in",
                (chrono::Utc::now() + chrono::Duration::seconds(2)).naive_utc(),
            )
            .and_where(Expr::col("id").eq(fixture.authorization.id))
            .to_owned();
        assert_eq!(
            fixture
                .admin
                .execute_raw(backend.build(&expire))
                .await
                .unwrap()
                .rows_affected(),
            1
        );
    }
    let save = async {
        api.post(&format!("{collection}/{id}/evidence"))
            .add_header("authorization", format!("Bearer {token}"))
            .json(&json!({"kind": "current", "evidence": {"status": "sent", "source": "Fictional update"}}))
            .await
    };
    let unlink = async {
        let waited = account_profile::query_waits_for_held_lock(
            &fixture,
            "%referrals%FOR UPDATE%",
            &blocker,
        )
        .await
        .unwrap();
        if expire_token {
            tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
            blocker.commit().await.unwrap();
            assert!(waited);
            return;
        }
        let unlink = Query::update()
            .table("carer_relationships")
            .value("active", false)
            .and_where(Expr::col("patient_id").eq(subject))
            .and_where(Expr::col("carer_id").eq(fixture.account.person_id))
            .to_owned();
        let count = blocker
            .execute_raw(backend.build(&unlink))
            .await
            .unwrap()
            .rows_affected();
        blocker.commit().await.unwrap();
        assert_eq!(count, 1);
        assert!(waited);
    };
    let (denied, ()) = tokio::join!(save, unlink);
    assert_eq!(
        denied.status_code(),
        if expire_token { 401 } else { 404 },
        "{}",
        denied.text()
    );
    assert_referral_audit(
        &fixture,
        denied.header("x-request-id").to_str().unwrap(),
        subject,
        "personal_history_denied",
    )
    .await;
    let entries = Query::select()
        .column("id")
        .from("referral_evidence")
        .and_where(Expr::col("referral_id").eq(id))
        .to_owned();
    assert_eq!(
        fixture
            .admin
            .query_all_raw(backend.build(&entries))
            .await
            .unwrap()
            .len(),
        1
    );
    drop(api);
    close_request(fixture, boot).await;
}

fn hidden<'a>(body: &'a str, field: &str) -> &'a str {
    body.split(&format!("name=\"{field}\" value=\""))
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
}

fn revision(body: &str) -> String {
    hidden(body, "revision").to_owned()
}

async fn appoint_successor(fixture: &RequestFixture, subject: i64) {
    use med_tracker::models::{
        _entities::household_memberships,
        care::administration::recovery::{
            self, RecoveryAction, RecoveryCommand, RecoveryGuardianId, RecoveryOutcome,
            RecoverySubjectId,
        },
    };
    let second = &fixture.foreign;
    let now = chrono::Utc::now().naive_utc();
    let withdrawal = Query::update()
        .table("guardian_declarations")
        .value("withdrawn_at", now)
        .value("revision", 2)
        .and_where(Expr::col("subject_person_id").eq(subject))
        .and_where(Expr::col("guardian_person_id").eq(fixture.account.person_id))
        .to_owned();
    fixture
        .admin
        .execute_raw(fixture.admin.get_database_backend().build(&withdrawal))
        .await
        .unwrap();
    household_memberships::ActiveModel {
        household_id: Set(second.household.id),
        person_id: Set(subject),
        role: Set("member".into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await
    .unwrap();
    let tenant = access::begin(&second.runtime, &second.scope(), None)
        .await
        .unwrap();
    let options = recovery::options(&tenant).await.unwrap();
    let selected = options
        .subjects
        .iter()
        .find(|option| option.id.get() == subject)
        .unwrap();
    let appointment = recovery::execute(
        &tenant,
        RecoveryCommand {
            subject: RecoverySubjectId::parse(subject).unwrap(),
            guardian: RecoveryGuardianId::parse(second.account.person_id).unwrap(),
            expected: selected.snapshot,
            action: RecoveryAction::Appoint,
            reason: "Fictional transfer to successor guardian".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(appointment.outcome, RecoveryOutcome::Appointed);
    tenant.commit().await.unwrap();
}

#[tokio::test]
async fn guardian_referral_preserves_attribution_and_rejects_another_guardians_page() {
    let (fixture, boot) = boot_request_fixture().await;
    let mut author = fixture.account.clone().into_active_model();
    author.name = Set(Some("Fictional first guardian".into()));
    author.update(&fixture.admin).await.unwrap();
    let token = fixture.token().await;
    let mut first = server(&boot);
    let subject = declared_minor(&fixture, &first, &token).await;
    let id = create_referral(
        &first,
        &token,
        &format!("/api/v1/auth/people/{subject}/referrals"),
    )
    .await;
    let mut first_name = fixture.account.clone().into_active_model();
    first_name.name = Set(Some("Fictional later name".into()));
    first_name.update(&fixture.admin).await.unwrap();
    first.save_cookies();
    install_browser_session(&mut first, &boot, fixture.account.id).await;
    let mut second = server(&boot);
    second.save_cookies();
    install_browser_session(&mut second, &boot, fixture.foreign.account.id).await;
    let base = format!("/profile/care-history/{subject}/referrals");
    let detail = format!("{base}/{id}");
    let edit = format!("{detail}?form=true");
    assert_eq!(second.get(&detail).await.status_code(), 404);
    let original = first.get(&edit).await.text();
    let viewer = hidden(&original, "viewer");
    let check = format!("{base}?check=true");
    assert_eq!(
        first
            .get(&check)
            .add_header("x-referral-viewer", viewer)
            .await
            .status_code(),
        204
    );
    let submit = |browser: &TestServer, form: &str| {
        browser
            .post(&detail)
            .add_header("sec-fetch-site", "same-origin")
            .form(&[
                (
                    "authenticity_token",
                    administration_overview::authenticity_token(form).unwrap(),
                ),
                ("viewer", hidden(form, "viewer")),
                ("revision", hidden(form, "revision")),
                ("status", "sent"),
                ("kind", "current"),
                ("source", "Fictional update"),
                ("event_date", ""),
                ("factual_update", ""),
                ("private_notes", ""),
                ("expected_window", ""),
            ])
    };
    let revoked = Query::update()
        .table("household_memberships")
        .value("status", "revoked")
        .value("revoked_at", chrono::Utc::now().naive_utc())
        .and_where(Expr::col("household_id").eq(fixture.household.id))
        .and_where(Expr::col("person_id").eq(subject))
        .to_owned();
    fixture
        .admin
        .execute_raw(fixture.admin.get_database_backend().build(&revoked))
        .await
        .unwrap();
    assert_eq!(first.get(&detail).await.status_code(), 404);
    assert_eq!(submit(&first, &original).await.status_code(), 404);
    appoint_successor(&fixture, subject).await;
    let successor = second.get(&edit).await.text();
    assert_eq!(
        second
            .get(&check)
            .add_header("x-referral-viewer", viewer)
            .await
            .status_code(),
        404
    );
    let crossed = successor.replace(hidden(&successor, "viewer"), viewer);
    assert_eq!(submit(&second, &crossed).await.status_code(), 404);
    let mut another_session = server(&boot);
    another_session.save_cookies();
    install_browser_session(&mut another_session, &boot, fixture.foreign.account.id).await;
    let other_form = another_session.get(&edit).await.text();
    assert_eq!(
        another_session
            .get(&check)
            .add_header("x-referral-viewer", hidden(&successor, "viewer"))
            .await
            .status_code(),
        404
    );
    let (a, b) = tokio::join!(
        submit(&second, &successor),
        submit(&another_session, &other_form)
    );
    let mut codes = [a.status_code().as_u16(), b.status_code().as_u16()];
    codes.sort_unstable();
    assert_eq!(codes, [303, 409]);
    let retained = second.get(&detail).await;
    assert_eq!(retained.status_code(), 200);
    assert!(retained.text().contains("Fictional first guardian"));
    assert!(!retained.text().contains("Fictional later name"));
    drop((first, second, another_session));
    close_request(fixture, boot).await;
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
    let viewer = hidden(&html, "viewer");
    let initial = revision(&html);
    let submit = |url: &str| {
        browser
            .post(url)
            .add_header("sec-fetch-site", "same-origin")
            .form(&[
                ("authenticity_token", csrf),
                ("viewer", viewer),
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
    let viewer = hidden(&html, "viewer");
    let initial = revision(&html);
    let submit = |url: &str, token: &str| {
        browser
            .post(url)
            .add_header("sec-fetch-site", "same-origin")
            .form(&[
                ("authenticity_token", token),
                ("viewer", viewer),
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
                ("viewer", viewer),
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
