use super::*;
use crate::signed_in_page::{PageQueryBudget, boot_page_server, close_page_server};
use axum::http::{StatusCode, header};

#[tokio::test]
async fn assignment_dose_post_and_retry_preserve_stock_and_audit_within_budget() {
    let mut counts = Vec::new();
    for (dashboard, member) in [(true, false), (false, false), (true, true), (false, true)] {
        let app = Application::new().await;
        let fixture = &app.fixture;
        if member {
            fixture.member().await;
        }
        let base = format!("/households/{}", fixture.household.slug);
        let stock = fixture.medication.id.to_string();
        let detail = format!("{base}/medications/{stock}");
        let (path, redirect) = if dashboard {
            (
                format!("{base}/dashboard/doses/{stock}"),
                format!("{base}/dashboard?dashboard_person_id=all&dashboard_grouping=person"),
            )
        } else {
            (format!("{detail}/doses"), detail.clone())
        };
        let cookie = platform::fixture_session(&app, fixture.account.id).await;
        let public = app.context.config.server.full_url();
        let url = url::Url::parse(&public).unwrap();
        let host = &url[url::Position::BeforeHost..url::Position::AfterPort];
        let (boot, server) = boot_page_server(&app).await;
        let page = server
            .get(&detail)
            .add_header(header::HOST, host)
            .add_header(header::COOKIE, cookie.as_str())
            .await;
        assert_eq!(page.status_code(), StatusCode::OK);
        let cookie = format!(
            "{cookie}; medtracker_csrf={}",
            page.cookie("medtracker_csrf").value()
        );
        let html = page.text();
        let form = [
            (
                "authenticity_token",
                platform::hidden_field(&html, "authenticity_token"),
            ),
            ("client_uuid", fixture.client_uuid.to_string()),
            ("source_type", "person_medication".into()),
            ("source_id", fixture.assignment.id.to_string()),
            ("dose_amount", "2".into()),
            ("expected_dose_amount", "2".into()),
            ("actual_dose_amount", "2".into()),
            ("dose_unit", "tablet".into()),
            (
                "taken_at",
                chrono::Utc::now().format("%Y-%m-%dT%H:%M").to_string(),
            ),
            ("taken_from_medication_id", stock),
        ];
        let budget = PageQueryBudget::new();
        let request = |path: &str| {
            server
                .post(path)
                .add_header("sec-fetch-site", "same-origin")
                .add_header("host", host)
                .add_header("origin", public.trim_end_matches('/'))
                .add_header("cookie", cookie.as_str())
                .form(&form)
        };
        if !dashboard {
            let other = fixture
                .medication("Different tablets", sea_orm::prelude::Decimal::TEN)
                .await;
            fixture.personal_assignment(other.id, 1).await;
            let mismatch = budget
                .measure(async { request(&format!("{base}/medications/{}/doses", other.id)).await })
                .await;
            assert_eq!(mismatch.status_code(), StatusCode::FORBIDDEN);
            assert!(mismatch.text().contains("Different tablets"));
            assert!(mismatch.text().contains("data-navigation-ready=\"true\""));
            assert_eq!(fixture.effect().await, (0, "10.00".into(), 0, 0));
        }
        for _ in 0..2 {
            let response = budget.measure(async { request(&path).await }).await;
            assert_eq!(response.status_code(), StatusCode::SEE_OTHER);
            assert_eq!(
                response.header(header::LOCATION).to_str().unwrap(),
                redirect
            );
            assert_eq!(fixture.effect().await, (1, "8.00".into(), 1, 1));
        }
        avatar::revoke_membership(fixture, &fixture.membership).await;
        let denied = budget.measure(async { request(&path).await }).await;
        assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
        assert_eq!(fixture.effect().await, (1, "8.00".into(), 1, 1));
        counts.push(budget.calls(if dashboard { 3 } else { 4 }));
        close_page_server(boot, server, app).await;
    }
    println!(
        "Manager then member dashboard and detail (detail mismatch first) create/replay/revoked {counts:?}"
    );
    let dashboard_limits: &[u64] = &[82, 62, 21];
    let detail_limits: &[u64] = &[161, 78, 58, 21];
    let (pairs, remainder) = counts.as_chunks::<2>();
    assert!(remainder.is_empty());
    for pair in pairs {
        for (actual, limits) in pair.iter().zip([dashboard_limits, detail_limits]) {
            assert_eq!(actual.len(), limits.len());
            assert!(
                actual.iter().zip(limits).all(|(n, limit)| n <= limit),
                "{counts:?}"
            );
        }
    }
}
