use super::{Message, harness, named};
use chrono::{Datelike, Duration as CalendarDuration, NaiveDate, TimeZone, Timelike, Utc};
use med_tracker::models::entities::{
    account, dosage, household, medication, medication_take, membership, security_audit_event,
};
use playwright_rs::{
    expect,
    protocol::{AriaRole, Page, Viewport},
};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, QueryFilter,
    QuerySelect, Set,
    prelude::Decimal,
    sea_query::{Expr, ExprTrait, Query},
};
use serde_json::Value;
use std::time::Duration;

const VIEWPORT: Viewport = Viewport {
    width: 1440,
    height: 1000,
};

async fn smtp_failure(capture: &str, enabled: bool) {
    reqwest::Client::new().put(format!("{capture}/api/v1/chaos"))
        .json(&serde_json::json!({"Sender":{"ErrorCode":421,"Probability":if enabled { 100 } else { 0 }}}))
        .send().await.unwrap().error_for_status().unwrap();
}

async fn wait_for_transition(db: &DatabaseConnection, reason: &str, attempt: Option<uuid::Uuid>) {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let audit = security_audit_event::Entity::find()
                .filter(security_audit_event::Column::HouseholdId.eq(72001))
                .filter(security_audit_event::Column::EventType.eq("weekly_recap.delivery"))
                .all(db)
                .await
                .unwrap();
            if audit.iter().any(|event| {
                let transition = &event.metadata["transition"];
                transition["outcome"] == reason
                    && attempt.is_none_or(|id| transition["attempt"] == id.to_string())
            }) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(75)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("weekly recap did not record {reason}"));
}

async fn due_now(db: &DatabaseConnection) {
    let update = Query::update()
        .table("weekly_recap_preferences")
        .value("next_check_at", Utc::now())
        .and_where(Expr::col("membership_id").eq(74001))
        .to_owned();
    assert_eq!(
        db.execute_raw(db.get_database_backend().build(&update))
            .await
            .unwrap()
            .rows_affected(),
        1
    );
}

async fn wait_for_opt_in(db: &DatabaseConnection) {
    let select = Query::select()
        .column("enabled_at")
        .from("weekly_recap_preferences")
        .and_where(Expr::col("membership_id").eq(74001))
        .and_where(Expr::col("enabled_at").is_not_null())
        .to_owned();
    tokio::time::timeout(Duration::from_secs(8), async {
        while db
            .query_one_raw(db.get_database_backend().build(&select))
            .await
            .unwrap()
            .is_none()
        {
            tokio::time::sleep(Duration::from_millis(75)).await;
        }
    })
    .await
    .expect("weekly recap preference was not saved");
}

fn preceding_recap(now: chrono::DateTime<chrono_tz::Tz>) -> NaiveDate {
    let days = i64::from(now.weekday().num_days_from_monday());
    let latest = if days == 0 && now.hour() < 8 {
        days + 7
    } else {
        days
    };
    now.date_naive() - CalendarDuration::days(latest + 14)
}

fn settings() -> (String, u16) {
    (
        std::env::var("MEDTRACKER_MAILPIT_URL").expect("run task test:local-mail"),
        std::env::var("MEDTRACKER_SMTP_PORT")
            .unwrap()
            .parse()
            .unwrap(),
    )
}

async fn capture(capture: &str, recipient: &str, subject: &str, count: usize) -> Message {
    let client = reqwest::Client::new();
    let id = tokio::time::timeout(Duration::from_secs(12), async {
        loop {
            let list: Value = client
                .get(format!("{capture}/api/v1/messages"))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json()
                .await
                .unwrap();
            let matching = list["messages"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|entry| {
                    entry["Subject"] == subject
                        && entry["To"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|to| to["Address"] == recipient)
                })
                .collect::<Vec<_>>();
            if matching.len() >= count {
                assert_eq!(matching.len(), count);
                return matching[0]["ID"].as_str().unwrap().to_owned();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no local SMTP capture for {subject}"));
    let message: Message = client
        .get(format!("{capture}/api/v1/message/{id}"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(message.to.len(), 1);
    assert_eq!(message.to[0].address, recipient);
    assert!(!message.from.address.is_empty());
    assert_eq!(message.subject, subject);
    message
}

fn local_link(message: &Message, origin: &str) -> url::Url {
    let link = message
        .text
        .split_whitespace()
        .find(|word| word.starts_with("http://"))
        .unwrap();
    let link = url::Url::parse(link).unwrap();
    assert_eq!(link.origin().ascii_serialization(), origin);
    link
}

async fn sign_in(page: &Page, email: &str, password: &str) {
    page.get_by_label("Email address", true)
        .fill(email, None)
        .await
        .unwrap();
    page.get_by_label("Password", true)
        .fill(password, None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Sign in"))
        .click(None)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "local SMTP acceptance runs through task test:local-mail"]
async fn native_security_emails() {
    let (mailpit, port) = settings();
    harness::smtp_journey(VIEWPORT, port, |journey| Box::pin(async move {
        let page = &journey.page;
        let origin = &journey.origin;
        let email = format!("local-mail-{}@example.test", uuid::Uuid::new_v4());
        let password = "Synthetic acceptance password 42!";
        page.goto(&format!("{origin}/create-account"), None).await.unwrap();
        page.get_by_label("Name", true).fill("SMTP acceptance account", None).await.unwrap();
        page.get_by_label("Date of birth", true).fill("1985-03-15", None).await.unwrap();
        page.get_by_label("Email", true).fill(&email, None).await.unwrap();
        page.locator("#signup-password").fill(password, None).await.unwrap();
        page.get_by_role(AriaRole::Button, named("Create Account")).click(None).await.unwrap();
        let first = capture(&mailpit, &email, "Verify your account", 1).await;
        let first_link = local_link(&first, origin);
        page.goto(first_link.as_str(), None).await.unwrap();
        expect(page.get_by_role(AriaRole::Button, named("Verify and continue"))).to_be_visible().await.unwrap();
        page.goto(&format!("{origin}/verify-account-resend"), None).await.unwrap();
        page.get_by_label("Email address", true).fill(&email, None).await.unwrap();
        page.get_by_role(AriaRole::Button, named("Resend verification email")).click(None).await.unwrap();
        let resent = capture(&mailpit, &email, "Verify your account", 2).await;
        page.goto(local_link(&resent, origin).as_str(), None).await.unwrap();
        page.get_by_role(AriaRole::Button, named("Verify and continue")).click(None).await.unwrap();
        page.get_by_role(AriaRole::Button, named("Continue to your account")).click(None).await.unwrap();
        expect(page.get_by_role(AriaRole::Heading, named("Choose a household"))).to_be_visible().await.unwrap();

        harness::clear_browser_cookies(journey).await;
        page.goto(&format!("{origin}/reset-password"), None).await.unwrap();
        page.get_by_label("Email address", true).fill(&email, None).await.unwrap();
        page.get_by_role(AriaRole::Button, named("Send reset link")).click(None).await.unwrap();
        let recovery = capture(&mailpit, &email, "Reset your password", 1).await;
        page.goto(local_link(&recovery, origin).as_str(), None).await.unwrap();
        expect(page.get_by_label("New password", true)).to_be_visible().await.unwrap();

        harness::sign_in(journey).await;
        let statuses: Vec<u16> = page.evaluate(r#"async password => {
            const post = (path, data) => fetch(path, {
                method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(data),
            });
            const start = await post('/api/auth/security/operation/start', {action: 'close_account'});
            if (!start.ok) return [start.status];
            const {operation_id} = await start.json();
            const confirm = await post('/api/auth/security/password/confirm', {operation_id, password});
            return [start.status, confirm.status];
        }"#, Some(&"password")).await.unwrap();
        assert_eq!(statuses, [200, 200], "account-closure operation");
        let closure = capture(&mailpit, "persistence@example.test", "Account closed", 1).await;
        assert!(closure.text.to_ascii_lowercase().contains("closed"));
    })).await;
}

#[tokio::test]
#[ignore = "local SMTP acceptance runs through task test:local-mail"]
async fn weekly_recap_email() {
    let (mailpit, port) = settings();
    harness::smtp_journey(VIEWPORT, port, |journey| {
        Box::pin(async move {
            let db = &journey.admin;
            let now = Utc::now();
            membership::Entity::update_many()
                .col_expr(
                    membership::Column::JoinedAt,
                    Expr::val((now - CalendarDuration::weeks(3)).naive_utc()),
                )
                .filter(membership::Column::Id.eq(74001))
                .exec(db)
                .await
                .unwrap();
            harness::sign_in(journey).await;
            let page = &journey.page;
            let origin = &journey.origin;
            page.goto(
                &format!("{origin}/profile?household=persistence-fixture#notifications"),
                None,
            )
            .await
            .unwrap();
            let opt_in = page.get_by_role(AriaRole::Checkbox, named("Weekly recap email"));
            expect(opt_in.clone()).to_be_visible().await.unwrap();
            opt_in.focus().await.unwrap();
            page.keyboard().press("Space", None).await.unwrap();
            page.locator("#profile-notification-form button[type=submit]")
                .click(None)
                .await
                .unwrap();
            wait_for_opt_in(db).await;
            expect(opt_in).to_be_checked().await.unwrap();

            let zone = chrono_tz::America::New_York;
            household::Entity::update_many()
                .col_expr(household::Column::Timezone, Expr::val(zone.name()))
                .filter(household::Column::Id.eq(72001))
                .exec(db)
                .await
                .unwrap();
            medication::Entity::update_many()
                .col_expr(medication::Column::CurrentSupply, Expr::val(60))
                .filter(medication::Column::HouseholdId.eq(72001))
                .exec(db)
                .await
                .unwrap();
            dosage::Entity::insert_many([(2, 0), (3, 60)].map(|(amount, quantity)| {
                dosage::ActiveModel {
                    medication_id: Set(80001),
                    household_id: Set(72001),
                    amount: Set(Decimal::from(amount)),
                    unit: Set("tablet".into()),
                    frequency: Set("daily".into()),
                    default_dose_cycle: Set(0),
                    default_max_daily_doses: Set(1),
                    default_min_hours_between_doses: Set(Decimal::ZERO),
                    current_supply: Set(Some(Decimal::from(quantity))),
                    reorder_threshold: Set(Some(Decimal::ONE)),
                    created_at: Set(now.naive_utc()),
                    updated_at: Set(now.naive_utc()),
                    ..Default::default()
                }
            }))
            .exec(db)
            .await
            .unwrap();
            let old_week = preceding_recap(now.with_timezone(&zone));
            let subscribed_at = now - CalendarDuration::weeks(2);
            let expired_attempt = uuid::Uuid::new_v4();
            let update = Query::update()
                .table("weekly_recap_preferences")
                .values([
                    ("enabled_at", subscribed_at.into()),
                    ("evaluated_week", old_week.into()),
                    ("next_check_at", now.into()),
                ])
                .and_where(Expr::col("membership_id").eq(74001))
                .to_owned();
            assert_eq!(
                db.execute_raw(db.get_database_backend().build(&update))
                    .await
                    .unwrap()
                    .rows_affected(),
                1
            );
            let previous = Query::insert()
                .into_table("weekly_recap_deliveries")
                .columns([
                    "id",
                    "membership_id",
                    "household_id",
                    "account_id",
                    "state",
                    "week_start",
                    "subscribed_at",
                    "claim",
                    "claim_until",
                ])
                .values_panic([
                    uuid::Uuid::new_v4().into(),
                    74001_i64.into(),
                    72001_i64.into(),
                    71001_i64.into(),
                    "pending".into(),
                    old_week.into(),
                    subscribed_at.into(),
                    expired_attempt.into(),
                    (now - CalendarDuration::minutes(1)).into(),
                ])
                .to_owned();
            db.execute_raw(db.get_database_backend().build(&previous))
                .await
                .unwrap();
            let runtime = harness::runtime_connection(journey).await;
            let reservation_scope = med_tracker::models::access::HouseholdScope {
                actor: med_tracker::models::access::Actor { account_id: 71001 },
                household_id: 72001,
                request_id: "synthetic-recap-stock-lock".into(),
            };
            let reservation =
                med_tracker::models::access::begin(&runtime, &reservation_scope, None)
                    .await
                    .unwrap();
            account::Entity::find_by_id(71001)
                .lock(sea_orm::sea_query::LockType::Share)
                .one(reservation.transaction())
                .await
                .unwrap()
                .unwrap();
            smtp_failure(&mailpit, true).await;
            let run = harness::run_weekly_recap_task(journey, port);
            let duplicate = harness::run_weekly_recap_task(journey, port);
            tokio::join!(run, duplicate);
            wait_for_transition(db, "smtp_failure", None).await;
            reservation.commit().await.unwrap();
            wait_for_transition(db, "newer_recap", None).await;
            wait_for_transition(db, "acceptance_unknown", Some(expired_attempt)).await;
            smtp_failure(&mailpit, false).await;
            due_now(db).await;
            harness::run_weekly_recap_task(journey, port).await;
            let message = capture(
                &mailpit,
                "persistence@example.test",
                "Your MedTracker weekly recap",
                1,
            )
            .await;
            wait_for_transition(db, "smtp_accepted", None).await;
            let link = local_link(&message, origin);
            assert!(link.path().starts_with("/weekly-recaps/72001/"));
            assert_eq!(
                message.text.trim(),
                format!("Your weekly recap is ready. Sign in to view it: {link}")
            );
            harness::clear_browser_cookies(journey).await;
            page.goto(link.as_str(), None).await.unwrap();
            sign_in(page, "persistence@example.test", "password").await;
            expect(page.get_by_role(AriaRole::Heading, named("Weekly recap")))
                .to_be_visible()
                .await
                .unwrap();
            expect(page.get_by_role(AriaRole::Heading, named("Refills to arrange")))
                .to_be_visible()
                .await
                .unwrap();
            expect(page.get_by_text("Synthetic tablets · 2 tablet", true))
                .to_be_visible()
                .await
                .unwrap();
            expect(page.locator("header [data-app-profile]:visible"))
                .to_be_visible()
                .await
                .unwrap();
            for (width, height, layout) in [(1440, 1000, "desktop"), (390, 844, "mobile")] {
                page.set_viewport_size(Viewport { width, height })
                    .await
                    .unwrap();
                for mode in ["light", "dark"] {
                    harness::device_appearance(page, mode).await;
                    assert!(
                        page.locator("html")
                            .get_attribute("data-theme")
                            .await
                            .unwrap()
                            .unwrap()
                            .ends_with(mode)
                    );
                    assert!(
                        page.evaluate::<bool>(
                            "() => document.documentElement.scrollWidth <= innerWidth",
                            None::<()>
                        )
                        .await
                        .unwrap()
                    );
                    harness::capture(page, &format!("weekly-recap-{layout}-{mode}")).await;
                }
            }
            let week: NaiveDate = link.path().rsplit('/').next().unwrap().parse().unwrap();
            let sunday_night = zone
                .from_local_datetime(
                    &(week + CalendarDuration::days(6))
                        .and_hms_opt(23, 30, 0)
                        .unwrap(),
                )
                .single()
                .unwrap()
                .naive_utc();
            medication_take::ActiveModel {
                household_id: Set(72001),
                person_medication_id: Set(Some(81001)),
                dose_amount: Set(Some(Decimal::from(2))),
                dose_unit: Set(Some("tablet".into())),
                taken_at: Set(Some(sunday_night)),
                taken_from_medication_id: Set(Some(80001)),
                taken_from_location_id: Set(Some(79001)),
                created_at: Set(sunday_night),
                updated_at: Set(sunday_night),
                ..Default::default()
            }
            .insert(db)
            .await
            .unwrap();
            page.reload(None).await.unwrap();
            expect(
                page.get_by_text("Recorded doses", true)
                    .locator("..")
                    .locator("dd"),
            )
            .to_have_text("1")
            .await
            .unwrap();
            let details = page.get_by_role(AriaRole::Link, named("View detailed report"));
            details.focus().await.unwrap();
            expect(details).to_be_focused().await.unwrap();
            page.keyboard().press("Enter", None).await.unwrap();
            expect(page.get_by_role(AriaRole::Heading, named("Health Report")))
                .to_be_visible()
                .await
                .unwrap();
            let count = page
                .get_by_text("Doses logged in period", true)
                .locator("..")
                .locator("p.text-3xl");
            expect(count.clone()).to_contain_text("1/").await.unwrap();
            page.goto(
                &format!(
                    "{origin}/households/persistence-fixture/reports?start_date={week}&end_date={}",
                    week + CalendarDuration::days(6)
                ),
                None,
            )
            .await
            .unwrap();
            expect(count).to_contain_text("0/").await.unwrap();
            harness::run_weekly_recap_task(journey, port).await;
            capture(
                &mailpit,
                "persistence@example.test",
                "Your MedTracker weekly recap",
                1,
            )
            .await;
            membership::Entity::update_many()
                .col_expr(
                    membership::Column::JoinedAt,
                    Expr::val(Utc::now().naive_utc()),
                )
                .filter(membership::Column::Id.eq(74001))
                .exec(db)
                .await
                .unwrap();
            page.goto(
                &format!("{origin}/profile?household=persistence-fixture#notifications"),
                None,
            )
            .await
            .unwrap();
            let rejoined = page.get_by_role(AriaRole::Checkbox, named("Weekly recap email"));
            expect(rejoined.clone()).to_be_visible().await.unwrap();
            expect(rejoined).not().to_be_checked().await.unwrap();
        })
    })
    .await;
}
