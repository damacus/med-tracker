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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn enhanced_dashboard_dose_stream_preserves_selection_and_checks_access_after_commit() {
    use crate::signed_in_page::change_after_matching_query;
    use med_tracker::telemetry::db;
    use std::sync::atomic::Ordering;

    let mut measurements = Vec::new();
    #[derive(Clone, Copy)]
    enum Change {
        RevokeMembership,
        DeactivateAccount,
        SuspendRecipient,
    }
    for change in [
        None,
        Some(Change::RevokeMembership),
        Some(Change::DeactivateAccount),
        Some(Change::SuspendRecipient),
    ] {
        let app = Application::new().await;
        let fixture = &app.fixture;
        let dashboard = format!("/households/{}/dashboard", fixture.household.slug);
        let stock = fixture.medication.id.to_string();
        let path = format!("{dashboard}/doses/{stock}");
        let recipient = if matches!(change, Some(Change::SuspendRecipient)) {
            let mut assignment = fixture.assignment.clone().into_active_model();
            assignment.person_id = Set(fixture.minor.id);
            assignment.update(&fixture.admin).await.unwrap();
            fixture.minor.id
        } else {
            fixture.adult.id
        };
        let (boot, server, armed) = if let Some(change) = change {
            let admin = fixture.admin.clone();
            let viewer = fixture.membership.clone();
            let account = fixture.account.clone();
            let subject = fixture.minor_membership.clone();
            let (server, armed) = change_after_matching_query(
                &app,
                |sql| db::snapshot().is_none() && sql.contains("FROM \"person_medications\""),
                async move || match change {
                    Change::RevokeMembership => {
                        let mut revoked = viewer.clone().into_active_model();
                        revoked.status = Set("revoked".into());
                        revoked.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
                        revoked.update(&admin).await.unwrap();
                    }
                    Change::DeactivateAccount => {
                        let mut disabled = account.clone().into_active_model();
                        disabled.active = Set(false);
                        disabled.update(&admin).await.unwrap();
                    }
                    Change::SuspendRecipient => {
                        let mut suspended = subject.clone().into_active_model();
                        suspended.status = Set("suspended".into());
                        suspended.update(&admin).await.unwrap();
                    }
                },
            )
            .await;
            (None, server, Some(armed))
        } else {
            let (boot, server) = boot_page_server(&app).await;
            (Some(boot), server, None)
        };
        let cookie = platform::fixture_session(&app, fixture.account.id).await;
        let public = app.context.config.server.full_url();
        let url = url::Url::parse(&public).unwrap();
        let host = &url[url::Position::BeforeHost..url::Position::AfterPort];

        let page = server
            .get(&dashboard)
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
            ("dashboard_person_id", recipient.to_string()),
            ("dashboard_grouping", "time".into()),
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
                .add_header("x-medtracker-dashboard-dose", "1")
                .form(&form)
        };

        if let Some(armed) = armed {
            armed.store(true, Ordering::SeqCst);
            let response = request(&path).await;
            assert!(!armed.load(Ordering::SeqCst));
            assert_eq!(response.status_code(), StatusCode::OK);
            assert!(
                response
                    .headers()
                    .contains_key("x-medtracker-dose-recorded")
            );
            assert_eq!(
                response.text(),
                "<span data-dashboard-access-changed></span>"
            );
            assert_eq!(fixture.effect().await, (1, "8.00".into(), 1, 1));
            drop(server);
            app.close().await;
        } else {
            for _ in 0..2 {
                let (response, (calls, ms, failed)) = db::scope(&tracing::Span::none(), async {
                    let response = budget.measure(async { request(&path).await }).await;
                    (response, db::snapshot().unwrap())
                })
                .await;
                assert_eq!(response.status_code(), StatusCode::OK);
                assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
                let recorded = response.header("x-medtracker-dose-recorded");
                let recorded = recorded.to_str().unwrap();
                let html = response.text();
                assert!(
                    html.contains(&format!("data-dashboard-selected=\"{}\"", fixture.adult.id))
                );
                assert!(html.contains("data-dashboard-grouping=\"time\""));
                assert!(html.contains(&format!("data-medication-take-id=\"{recorded}\"")));
                assert!(html.contains("8 units"));
                assert_eq!(fixture.effect().await, (1, "8.00".into(), 1, 1));
                assert_eq!(failed, 0);
                assert!(calls > 0);
                measurements.push((calls, ms));
            }
            let writes = budget.calls(2);
            println!("writes {writes:?}, refresh (calls, ms) {measurements:?}");
            assert!(writes[0] <= 53 && writes[1] <= 36, "{writes:?}");
            close_page_server(boot.unwrap(), server, app).await;
        }
    }
    assert!(
        measurements.iter().all(|(calls, _)| *calls <= 18),
        "stream callbacks and ms: {measurements:?}"
    );
}
