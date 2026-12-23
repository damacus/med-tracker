use super::*;
use crate::signed_in_page::{
    PageQueryBudget, boot_page_server, change_after_query, close_page_server,
};
use axum::http::{StatusCode, header};
use loco_rs::TestServer;
use sea_orm::sea_query::{Expr, Query};
use std::sync::atomic::Ordering;
use uuid::Uuid;

#[path = "plan_page_read/appointments.rs"]
mod appointments;
#[path = "plan_page_read/follow_up.rs"]
mod follow_up;

fn reports(app: &Application) -> String {
    format!("/households/{}/reports", app.fixture.household.slug)
}

async fn html(budget: &PageQueryBudget, server: &TestServer, path: &str, cookie: &str) -> String {
    let response = budget
        .measure(async { server.get(path).add_header("cookie", cookie).await })
        .await;
    assert_eq!(response.status_code(), StatusCode::OK, "{path}");
    assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
    assert_eq!(response.header(header::REFERRER_POLICY), "no-referrer");
    response.text()
}

async fn audit(app: &Application, event: &str, expected: &Value) {
    let fixture = &app.fixture;
    let rows = security_audit_events::Entity::find()
        .filter(security_audit_events::Column::HouseholdId.eq(fixture.household.id))
        .filter(security_audit_events::Column::EventType.eq(event))
        .all(&fixture.admin)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1, "{event}");
    assert_eq!(rows[0].actor_account_id, Some(fixture.account.id));
    assert_eq!(rows[0].actor_membership_id, Some(fixture.membership.id));
    assert_eq!(&rows[0].metadata, expected);
    assert!(rows[0].request_id.as_ref().is_some_and(|id| !id.is_empty()));
}

fn check_budget<const N: usize>(routes: &[&str; N], samples: &[Vec<u64>], limits: [u64; N]) {
    assert_eq!(samples[0], samples[1], "growth on {routes:?}");
    assert_eq!(samples[0].len(), N);
    for ((route, count), limit) in routes.iter().zip(&samples[0]).zip(limits) {
        assert!(
            *count <= limit,
            "{route}: {count} database calls, limit {limit}"
        );
    }
}
