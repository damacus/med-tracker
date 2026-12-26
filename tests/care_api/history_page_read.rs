use super::*;
use crate::signed_in_page::{PageQueryBudget, boot_page_server, close_page_server};
use axum::http::{StatusCode, header};
use med_tracker::models::_entities::{audit_ledger_entries, health_events};

struct History<'a> {
    fixture: &'a Fixture,
    server: &'a loco_rs::TestServer,
    cookie: String,
    budget: PageQueryBudget,
}

async fn assert_access(f: &Fixture, request: &str, allowed: bool) {
    let rows = versions::Entity::find()
        .filter(versions::Column::RequestId.eq(request))
        .filter(versions::Column::ItemType.eq("AccountClinicalAccess"))
        .all(&f.admin)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.item_id, f.account.id);
    assert_eq!(
        row.event,
        if allowed {
            "personal_history_read"
        } else {
            "personal_history_denied"
        }
    );
    let entry = audit_ledger_entries::Entity::find()
        .filter(audit_ledger_entries::Column::SourceTable.eq("versions"))
        .filter(audit_ledger_entries::Column::SourceId.eq(row.id))
        .one(&f.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        entry.envelope["outcome"],
        if allowed { "success" } else { "denied" }
    );
    assert_eq!(entry.envelope["agent"]["account_id"], f.account.id);
    assert!(entry.household_id.is_none());
}

impl<'a> History<'a> {
    async fn new(app: &'a Application, server: &'a loco_rs::TestServer) -> Self {
        Self {
            fixture: &app.fixture,
            server,
            cookie: platform::fixture_session(app, app.fixture.account.id).await,
            budget: PageQueryBudget::new(),
        }
    }

    async fn get(
        &self,
        path: &str,
        status: StatusCode,
        extra: Option<(&'static str, &str)>,
    ) -> String {
        let mut request = self
            .server
            .get(path)
            .add_header("cookie", self.cookie.as_str());
        if let Some((name, value)) = extra {
            request = request.add_header(name, value);
        }
        let reply = self.budget.measure(async { request.await }).await;
        assert_eq!(reply.status_code(), status, "{path}");
        assert_eq!(reply.header(header::CACHE_CONTROL), "no-store");
        if path != "/profile/schedules" {
            let id = reply.header("x-request-id");
            let allowed = status.is_success()
                || (path.ends_with("/timeline/authority") && status == StatusCode::CONFLICT);
            assert_access(self.fixture, id.to_str().unwrap(), allowed).await;
        }
        if path.contains("/measurements/export") && status.is_success() {
            assert!(
                reply
                    .header(header::CONTENT_DISPOSITION)
                    .to_str()
                    .unwrap()
                    .starts_with("attachment;")
            );
        }
        if status == StatusCode::NO_CONTENT {
            assert!(reply.as_bytes().is_empty());
        }
        reply.text()
    }

    async fn html(&self, path: &str) -> String {
        self.get(path, StatusCode::OK, Some(("accept", "text/html")))
            .await
    }

    fn counts(&self, names: &[&str], samples: usize) -> Vec<u64> {
        let calls = self.budget.calls(names.len() * samples);
        for (index, counts) in calls.chunks(names.len()).enumerate() {
            println!("History {names:?} sample {index} callbacks {counts:?}");
        }
        calls
    }
}

fn check_budget(calls: &[u64], ceilings: &[u64]) {
    assert_eq!(calls.len(), ceilings.len());
    for (index, (count, ceiling)) in calls.iter().zip(ceilings).enumerate() {
        assert!(
            count <= ceiling,
            "request {index} used {count} callbacks, limit {ceiling}"
        );
    }
}

#[tokio::test]
async fn self_taken_doses_care_and_schedule_audits_survive_departure() {
    let app = Application::new().await;
    let f = &app.fixture;
    let response = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/medication_takes",
            app.origin, f.household.id
        ))
        .bearer_auth(app.token().await)
        .json(&shared_take_body(f))
        .send()
        .await
        .unwrap();
    Application::assert_status(response, 201).await;
    let (boot, server) = boot_page_server(&app).await;
    let history = History::new(&app, &server).await;
    let path = format!("/profile/care-history/{}", f.adult.id);
    let health = format!(
        "/households/{}/people/{}/health",
        f.household.slug, f.adult.id
    );
    for sample in 0..2 {
        if sample == 1 {
            avatar::revoke_membership(f, &f.membership).await;
        }
        let doses = history.html("/profile/history").await;
        assert!(doses.contains("Synthetic tablets"));
        assert!(doses.contains(&path));
        assert!(!doses.contains("Synthetic cabinet"));
        let care = history.html(&path).await;
        assert!(care.contains(&format!("{path}/timeline")));
        assert_eq!(care.contains(&health), sample == 0);
        let plans = history.html("/profile/schedules").await;
        assert!(plans.contains("data-profile-flow-done"));
        let count = versions::Entity::find()
            .filter(versions::Column::ItemId.eq(f.account.id))
            .filter(versions::Column::ItemType.eq("AccountClinicalAccess"))
            .filter(versions::Column::Event.eq("personal_plans_read"))
            .count(&f.admin)
            .await
            .unwrap();
        assert_eq!(count, sample + 1);
    }
    let calls = history.counts(&["doses", "care", "schedules"], 2);
    close_page_server(boot, server, app).await;
    check_budget(&calls, &[27, 33, 26, 19, 23, 18]);
}

#[tokio::test]
async fn referral_list_detail_and_viewer_are_private_after_departure() {
    let app = Application::new().await;
    let f = &app.fixture;
    let response=app.client.post(format!("{}/api/v1/auth/referrals",app.origin)).bearer_auth(app.token().await).json(&json!({
        "title":"Fictional MRI","evidence":{"status":"planned","source":"Personal recollection","event_date":"2020-03","private_notes":"Synthetic confidential question"}
    })).send().await.unwrap();
    let created = Application::assert_status(response, 201).await;
    let id = created["data"]["id"].as_str().unwrap();
    let base = format!("/profile/care-history/{}/referrals", f.adult.id);
    let (boot, server) = boot_page_server(&app).await;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let overview = format!(
        "/households/{}/people/{}/health",
        f.household.slug, f.adult.id
    );
    let budget = PageQueryBudget::new();
    for (flags, expected) in [("", 1), ("care", 2), ("no-referrals", 0)] {
        let scoped = format!(
            "{cookie}; medtracker.tiles.{}.{}.{}={flags}",
            f.account.id, f.household.id, f.adult.id
        );
        let reply = budget
            .measure(async {
                server
                    .get(&overview)
                    .add_header("cookie", scoped.as_str())
                    .await
            })
            .await;
        assert_eq!(reply.status_code(), StatusCode::OK);
        let html = reply.text();
        assert_eq!(
            html.contains("Fictional MRI") && html.contains("1 waiting"),
            expected > 0
        );
        assert!(!html.contains("Synthetic confidential question"));
        let request = reply.header("x-request-id");
        let rows = versions::Entity::find()
            .filter(versions::Column::RequestId.eq(request.to_str().unwrap()))
            .filter(versions::Column::ItemType.eq("AccountClinicalAccess"))
            .all(&f.admin)
            .await
            .unwrap();
        assert_eq!(rows.len(), expected);
        let policies = rows
            .iter()
            .map(|row| row.audit_context["policy_query"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(policies.contains(&"read_self_referrals"), expected > 0);
        assert_eq!(policies.contains(&"read_care_history"), expected == 2);
        for row in rows {
            assert_eq!(row.item_id, f.account.id);
            let entry = audit_ledger_entries::Entity::find()
                .filter(audit_ledger_entries::Column::SourceTable.eq("versions"))
                .filter(audit_ledger_entries::Column::SourceId.eq(row.id))
                .one(&f.admin)
                .await
                .unwrap()
                .unwrap();
            assert!(entry.household_id.is_none());
            assert_eq!(entry.envelope["agent"]["account_id"], f.account.id);
        }
    }
    let calls = budget.calls(3);
    println!("Health with referrals, both personal tiles and neither {calls:?}");
    assert!(
        calls[0] <= 25 && calls[1] <= 26 && calls[2] <= 25,
        "{calls:?}"
    );
    let history = History::new(&app, &server).await;
    for sample in 0..2 {
        if sample == 1 {
            avatar::revoke_membership(f, &f.membership).await;
        }
        let list = history.html(&base).await;
        assert!(list.contains("Fictional MRI"));
        let viewer = attribute(&list, "data-viewer");
        let detail = history.html(&format!("{base}/{id}")).await;
        assert!(detail.contains("Synthetic confidential question"));
        let health = format!(
            "/households/{}/people/{}/health?locale=",
            f.household.slug, f.adult.id
        );
        assert_eq!(detail.contains(&health), sample == 0);
        assert_eq!(list.contains(&health), sample == 0);
        let check = format!("{base}?check=true");
        history
            .get(
                &check,
                StatusCode::NO_CONTENT,
                Some(("x-referral-viewer", viewer)),
            )
            .await;
        let denied = history
            .get(
                &check,
                StatusCode::NOT_FOUND,
                Some(("x-referral-viewer", "stale")),
            )
            .await;
        assert!(!denied.contains("Fictional MRI"));
    }
    let calls = history.counts(&["referrals", "detail", "viewer", "wrong viewer"], 2);
    close_page_server(boot, server, app).await;
    check_budget(&calls, &[42, 41, 24, 15, 32, 33, 24, 15]);
}

fn attribute<'a>(body: &'a str, name: &str) -> &'a str {
    body.split_once(&format!("{name}=\""))
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0
}

#[tokio::test]
async fn timeline_source_and_authority_preserve_neutral_rows_and_audits() {
    let app = Application::new().await;
    let f = &app.fixture;
    let now = chrono::Utc::now().naive_utc();
    let day = "2026-10-25";
    let episode = health_events::ActiveModel {
        household_id: Set(f.household.id),
        person_id: Set(f.adult.id),
        started_on: Set(day.parse().unwrap()),
        started_time: Set(Some("04:30:00".parse().unwrap())),
        time_zone: Set(Some("Europe/Paris".into())),
        event_kind: Set(0),
        title: Set("Synthetic private title".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&f.admin)
    .await
    .unwrap();
    let base = format!("/profile/care-history/{}/timeline", f.adult.id);
    let (boot, server) = boot_page_server(&app).await;
    let history = History::new(&app, &server).await;
    for sample in 0..2 {
        if sample == 1 {
            avatar::revoke_membership(f, &f.membership).await;
        }
        let rows = history
            .html(&format!("{base}?from={day}&to={day}&kind=episodes"))
            .await;
        assert!(!rows.contains(&episode.title));
        assert!(rows.contains(&format!("row-episode-began-{}", episode.id)));
        let stamp = attribute(&rows, "data-timeline-state");
        let source = history
            .html(&format!("{base}/source/episode-began/{}", episode.id))
            .await;
        assert!(source.contains("04:30") && source.contains("Europe/Paris"));
        let authority = format!("{base}/authority");
        for (value, status) in [
            (stamp, StatusCode::NO_CONTENT),
            ("stale", StatusCode::CONFLICT),
        ] {
            let body = history
                .get(
                    &authority,
                    status,
                    Some(("x-medtracker-timeline-state", value)),
                )
                .await;
            assert!(body.is_empty());
        }
    }
    let calls = history.counts(&["timeline", "source", "current", "stale"], 2);
    close_page_server(boot, server, app).await;
    check_budget(&calls, &[39, 40, 26, 26, 31, 32, 26, 26]);
}

#[tokio::test]
async fn explicit_schedule_shell_neither_switches_the_session_nor_redirects_care_links() {
    let app = Application::new().await;
    let f = &app.fixture;
    let other = f.foreign_household().await;
    people_read::membership(other.household.id, f.adult.id)
        .insert(&f.admin)
        .await
        .unwrap();
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let mut session = signed_in_page::fixture_browser_session(&app)
        .await
        .into_active_model();
    session.active_household_id = Set(Some(f.household.id));
    session.update(&f.admin).await.unwrap();
    let (boot, server) = boot_page_server(&app).await;
    let explicit = format!("/profile/schedules?household={}", other.household.slug);
    let html = signed_in_page::page_html(&server, &explicit, &cookie).await;
    assert_eq!(
        attribute(&html, "data-navigation-household"),
        other.household.slug
    );
    let invalid = signed_in_page::page_html(
        &server,
        "/profile/schedules?household=not-a-member",
        &cookie,
    )
    .await;
    assert!(invalid.contains("data-profile-flow-done"));
    assert!(!invalid.contains("data-navigation-household="));
    let care = format!("/profile/care-history/{}", f.adult.id);
    let current = format!(
        "/households/{}/people/{}/health",
        f.household.slug, f.adult.id
    );
    let alternate = format!(
        "/households/{}/people/{}/health",
        other.household.slug, f.adult.id
    );
    let explicit_referrals = format!("{care}/referrals?household={}", other.household.slug);
    for suffix in ["", "&past=true", "&form=true"] {
        let html =
            signed_in_page::page_html(&server, &format!("{explicit_referrals}{suffix}"), &cookie)
                .await;
        assert!(html.contains(&alternate));
        assert!(!html.contains(&current));
        assert!(html.contains(&format!("locale=en&amp;household={}", other.household.slug)));
    }
    for path in [care.clone(), format!("{care}/referrals")] {
        let page = signed_in_page::page_html(&server, &path, &cookie).await;
        assert!(page.contains(&current));
        assert!(!page.contains(&alternate));
    }
    assert_eq!(
        signed_in_page::fixture_browser_session(&app)
            .await
            .active_household_id,
        Some(f.household.id)
    );
    other.close().await;
    close_page_server(boot, server, app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn guardian_does_not_keep_household_health_link_after_child_leaves_during_audit() {
    use std::sync::atomic::Ordering;
    for suffix in ["", "/referrals"] {
        let app = Application::new().await;
        let f = &app.fixture;
        let child = people_read::authority::guarded_child(&app).await;
        let destination = f.foreign_household().await;
        for person in [f.adult.id, child] {
            people_read::membership(destination.household.id, person)
                .insert(&f.admin)
                .await
                .unwrap();
        }
        let admin = f.admin.clone();
        let membership = household_memberships::Entity::find()
            .filter(household_memberships::Column::HouseholdId.eq(destination.household.id))
            .filter(household_memberships::Column::PersonId.eq(child))
            .one(&admin)
            .await
            .unwrap()
            .unwrap();
        let cookie = platform::fixture_session(&app, f.account.id).await;
        let mut session = signed_in_page::fixture_browser_session(&app)
            .await
            .into_active_model();
        session.active_household_id = Set(Some(destination.household.id));
        session.update(&admin).await.unwrap();
        let (server, armed) =
            signed_in_page::change_after_query(&app, "INSERT INTO \"versions\"", async move || {
                let mut row = membership.clone().into_active_model();
                row.status = Set("revoked".into());
                row.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
                row.permissions_version = Set(membership.permissions_version + 1);
                row.update(&admin).await.unwrap();
            })
            .await;
        let path = format!("/profile/care-history/{child}{suffix}");
        let link = format!(
            "/households/{}/people/{child}/health",
            destination.household.slug
        );
        let initial = signed_in_page::page_html(&server, &path, &cookie).await;
        assert!(initial.contains(&link));
        armed.store(true, Ordering::SeqCst);
        let changed = server
            .get(&path)
            .add_header("cookie", cookie.as_str())
            .await;
        assert!(!armed.load(Ordering::SeqCst));
        assert!(matches!(
            changed.status_code(),
            StatusCode::OK | StatusCode::FORBIDDEN
        ));
        assert!(
            !changed.text().contains(&link),
            "stale Health destination on {path}"
        );
        assert_access(
            f,
            changed.header("x-request-id").to_str().unwrap(),
            changed.status_code() == StatusCode::OK,
        )
        .await;
        let retained = signed_in_page::page_html(&server, &path, &cookie).await;
        assert!(retained.contains("Synthetic guarded child"));
        assert!(!retained.contains(&link));
        drop(server);
        destination.close().await;
        app.close().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selected_note_corrected_after_export_snapshot_refuses_stale_download() {
    use sea_orm::sea_query::{Expr, ExprTrait, Query};
    use std::sync::atomic::Ordering;
    let app = Application::new().await;
    let f = &app.fixture;
    let old = "Synthetic original temperature note";
    let new = "Synthetic corrected temperature note";
    let id = seed_temperature(&app, old).await;
    let subject = f.adult.id;
    let household = f.household.id;
    let admin = f.admin.clone();
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (server, armed) =
        signed_in_page::change_after_query(&app, "INSERT INTO \"versions\"", async move || {
            let update = Query::update()
                .table("measurements")
                .value("version", 2_i64)
                .value("note", new)
                .value("updated_at", chrono::Utc::now().naive_utc())
                .and_where(Expr::col("id").eq(id))
                .and_where(Expr::col("person_id").eq(subject))
                .and_where(Expr::col("household_id").eq(household))
                .and_where(Expr::col("version").eq(1_i64))
                .to_owned();
            let result = admin
                .execute_raw(admin.get_database_backend().build(&update))
                .await
                .unwrap();
            assert_eq!(result.rows_affected(), 1);
        })
        .await;
    let base = format!("/profile/care-history/{subject}/measurements/export?note_id={id}");
    let path = format!("{base}:1");
    let initial = signed_in_page::page_html(&server, &path, &cookie).await;
    assert!(initial.contains(old));
    armed.store(true, Ordering::SeqCst);
    let denied = server
        .get(&path)
        .add_header("cookie", cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::CONFLICT);
    assert_eq!(denied.header(header::CACHE_CONTROL), "no-store");
    assert!(!denied.text().contains(old));
    assert!(!denied.text().contains(new));
    assert_access(f, denied.header("x-request-id").to_str().unwrap(), false).await;
    let current = signed_in_page::page_html(&server, &format!("{base}:2"), &cookie).await;
    assert!(current.contains(new));
    assert!(!current.contains(old));
    drop(server);
    app.close().await;
}

async fn seed_temperature(app: &Application, note: &str) -> uuid::Uuid {
    let f = &app.fixture;
    let id = uuid::Uuid::new_v4();
    let response=app.client.post(format!("{}/api/v1/households/{}/measurements",app.origin,f.household.id)).bearer_auth(app.token().await).json(&json!({
        "measurement":{"portable_id":id,"person_id":f.adult.portable_id,"kind":"temperature","observed_at":"2026-10-25T01:30:00+01:00","time_zone":"Europe/London","components":[{"code":"temperature","value":"98.6","unit":"[degF]"}],"context":{"site":"oral"},"note":note}
    })).send().await.unwrap();
    Application::assert_status(response, 201).await;
    id
}

#[tokio::test]
async fn measurement_representations_and_note_revisions_follow_the_subject() {
    let app = Application::new().await;
    let f = &app.fixture;
    let note = "Synthetic private measurement note";
    let id = seed_temperature(&app, note).await;
    let (boot, server) = boot_page_server(&app).await;
    let history = History::new(&app, &server).await;
    let base = format!("/profile/care-history/{}/measurements", f.adult.id);
    let list = format!("{base}?kind=temperature");
    let export = format!("{base}/export");
    for sample in 0..2 {
        if sample == 1 {
            avatar::revoke_membership(f, &f.membership).await;
        }
        let html = history.html(&list).await;
        assert!(html.contains("98.6 °F"));
        assert!(html.contains("01:30 +01:00"));
        let payload = history
            .get(&list, StatusCode::OK, Some(("accept", "application/json")))
            .await;
        let data: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(data["data"][0]["portable_id"], json!(id));
        let body = history.get(&export, StatusCode::OK, None).await;
        let payload: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(payload["person_id"], f.adult.portable_id);
        assert_eq!(payload["measurements"][0]["portable_id"], json!(id));
        assert_eq!(payload["measurements"][0]["note"], Value::Null);
        assert!(!body.contains(note));
        let selected = history
            .get(&format!("{export}?note_id={id}:1"), StatusCode::OK, None)
            .await;
        assert_eq!(
            serde_json::from_str::<Value>(&selected).unwrap()["measurements"][0]["note"],
            note
        );
        let stale = history
            .get(
                &format!("{export}?note_id={id}:2"),
                StatusCode::CONFLICT,
                None,
            )
            .await;
        assert!(!stale.contains(note));
    }
    let calls = history.counts(
        &["HTML", "JSON", "export", "selected note", "stale note"],
        2,
    );
    close_page_server(boot, server, app).await;
    check_budget(&calls, &[30, 19, 29, 30, 22, 22, 19, 29, 30, 22]);
}

#[tokio::test]
async fn guardian_access_is_distinct_from_household_participation() {
    let app = Application::new().await;
    let f = &app.fixture;
    let child = people_read::authority::guarded_child(&app).await;
    let (boot, server) = boot_page_server(&app).await;
    let history = History::new(&app, &server).await;
    let guarded = history
        .html(&format!("/profile/care-history/{child}"))
        .await;
    assert!(guarded.contains("Synthetic guarded child"));
    let other = format!("/profile/care-history/{}", f.minor.id);
    for suffix in ["", "/measurements", "/measurements/export", "/timeline"] {
        let denied = history
            .get(&format!("{other}{suffix}"), StatusCode::FORBIDDEN, None)
            .await;
        assert!(!denied.contains(&f.minor.name));
        assert!(!denied.contains(&f.minor.portable_id));
    }
    history
        .get(&format!("{other}/referrals"), StatusCode::NOT_FOUND, None)
        .await;
    history
        .get(
            &format!("/profile/history?person_id={child}"),
            StatusCode::BAD_REQUEST,
            None,
        )
        .await;
    let calls = history.counts(
        &[
            "guardian",
            "denied care",
            "denied measurements",
            "denied export",
            "denied timeline",
            "denied referrals",
            "invalid history",
        ],
        1,
    );
    close_page_server(boot, server, app).await;
    check_budget(&calls, &[38, 27, 13, 13, 25, 28, 23]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn guardian_withdrawal_after_provisional_history_audit_denies_disclosure() {
    use sea_orm::sea_query::{Expr, ExprTrait, Func, Query};
    use std::sync::atomic::Ordering;
    for suffix in ["", "/measurements", "/measurements/export", "/timeline"] {
        let app = Application::new().await;
        let f = &app.fixture;
        let child = people_read::authority::guarded_child(&app).await;
        let cookie = platform::fixture_session(&app, f.account.id).await;
        let admin = f.admin.clone();
        let guardian = f.adult.id;
        let (server, armed) =
            signed_in_page::change_after_query(&app, "INSERT INTO \"versions\"", async move || {
                let update = Query::update()
                    .table("guardian_declarations")
                    .value("withdrawn_at", Expr::expr(Func::cust("clock_timestamp")))
                    .value("revision", 2)
                    .and_where(Expr::col("subject_person_id").eq(child))
                    .and_where(Expr::col("guardian_person_id").eq(guardian))
                    .and_where(Expr::col("withdrawn_at").is_null())
                    .to_owned();
                let result = admin
                    .execute_raw(admin.get_database_backend().build(&update))
                    .await
                    .unwrap();
                assert_eq!(result.rows_affected(), 1);
            })
            .await;
        let path = format!("/profile/care-history/{child}{suffix}");
        let initial = server
            .get(&path)
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(initial.status_code(), StatusCode::OK, "{suffix}");
        armed.store(true, Ordering::SeqCst);
        let denied = server.get(&path).add_header("cookie", cookie).await;
        assert!(!armed.load(Ordering::SeqCst), "{suffix}");
        assert_eq!(denied.status_code(), StatusCode::FORBIDDEN, "{suffix}");
        assert!(!denied.text().contains("Synthetic guarded child"));
        assert_eq!(denied.header(header::CACHE_CONTROL), "no-store");
        assert_access(f, denied.header("x-request-id").to_str().unwrap(), false).await;
        drop(server);
        app.close().await;
    }
}

async fn assert_profile_flow_loses_navigation(path: &str, kind: &str) {
    use std::sync::atomic::Ordering;
    let app = Application::new().await;
    let f = &app.fixture;
    let admin = f.admin.clone();
    let member = f.membership.clone();
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (server, armed) =
        signed_in_page::change_after_query(&app, "INSERT INTO \"versions\"", async move || {
            let mut revoked = member.clone().into_active_model();
            revoked.status = Set("revoked".into());
            revoked.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
            revoked.permissions_version = Set(member.permissions_version + 1);
            revoked.update(&admin).await.unwrap();
        })
        .await;
    let flow = format!("data-flow-kind=\"{kind}\"");
    let initial = signed_in_page::page_html(&server, path, &cookie).await;
    assert!(initial.contains(&flow), "{path}");
    assert_eq!(
        attribute(&initial, "data-navigation-household"),
        f.household.slug
    );
    armed.store(true, Ordering::SeqCst);
    let denied = server.get(path).add_header("cookie", cookie.as_str()).await;
    assert!(!armed.load(Ordering::SeqCst), "{path}");
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN, "{path}");
    assert!(!denied.text().contains(&f.household.slug));
    assert!(!denied.text().contains("gravatar.com"));
    if kind == "history" {
        assert_access(f, denied.header("x-request-id").to_str().unwrap(), false).await;
    } else {
        let committed = versions::Entity::find()
            .filter(versions::Column::ItemId.eq(f.account.id))
            .filter(versions::Column::ItemType.eq("AccountClinicalAccess"))
            .filter(versions::Column::Event.eq("personal_plans_read"))
            .count(&f.admin)
            .await
            .unwrap();
        assert_eq!(committed, 1);
    }
    let next = signed_in_page::page_html(&server, path, &cookie).await;
    assert!(next.contains(&flow));
    assert!(!next.contains("data-navigation-household="));
    assert!(!next.contains(&f.household.slug));
    drop(server);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn visible_history_panel_rechecks_household_after_audit() {
    assert_profile_flow_loses_navigation("/profile?panel=history", "history").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn visible_plans_panel_rechecks_household_after_audit() {
    assert_profile_flow_loses_navigation("/profile?panel=plans", "plans").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn history_flow_page_rechecks_household_after_audit() {
    assert_profile_flow_loses_navigation("/profile/history?profile_flow=history", "history").await;
}

#[tokio::test]
async fn profile_history_and_plans_fragments_omit_household_navigation() {
    let app = Application::new().await;
    let f = &app.fixture;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    for sample in 0..2 {
        if sample == 1 {
            avatar::revoke_membership(f, &f.membership).await;
        }
        for kind in ["history", "plans"] {
            let path = format!("/profile?panel={kind}");
            let response = server
                .get(&path)
                .add_header("cookie", cookie.as_str())
                .add_header("accept", "text/vnd.medtracker.profile-flow+html")
                .await;
            assert_eq!(response.status_code(), StatusCode::OK, "{path}");
            let html = response.text();
            assert!(html.contains(&format!("data-flow-kind=\"{kind}\"")));
            assert!(!html.contains("data-navigation-household="));
            assert!(!html.contains(&f.household.slug));
            assert!(!html.contains("gravatar.com"));
        }
    }
    close_page_server(boot, server, app).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn departure_during_care_history_audit_denies_stale_navigation_then_allows_account_only() {
    use std::sync::atomic::Ordering;
    let app = Application::new().await;
    let f = &app.fixture;
    let admin = f.admin.clone();
    let member = f.membership.clone();
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (server, armed) =
        signed_in_page::change_after_query(&app, "INSERT INTO \"versions\"", async move || {
            let mut revoked = member.clone().into_active_model();
            revoked.status = Set("revoked".into());
            revoked.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
            revoked.permissions_version = Set(member.permissions_version + 1);
            revoked.update(&admin).await.unwrap();
        })
        .await;
    let path = format!("/profile/care-history/{}", f.adult.id);
    armed.store(true, Ordering::SeqCst);
    let denied = server
        .get(&path)
        .add_header("cookie", cookie.as_str())
        .await;
    assert!(!armed.load(Ordering::SeqCst));
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    assert!(!denied.text().contains(&f.household.slug));
    assert_access(f, denied.header("x-request-id").to_str().unwrap(), false).await;
    let next = signed_in_page::page_html(&server, &path, &cookie).await;
    assert!(next.contains(&format!("{path}/timeline")));
    assert!(!next.contains(&f.household.slug));
    drop(server);
    app.close().await;
}
