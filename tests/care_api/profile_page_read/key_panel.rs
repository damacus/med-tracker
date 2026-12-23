use crate::signed_in_page::{PageQueryBudget, boot_page_server, close_page_server, page_html};
use crate::{Application, platform};
use axum::http::{StatusCode, header};
use scraper::{Html, Selector};

#[tokio::test]
async fn profile_key_panel_full_page_and_dialog_are_private() {
    let app = Application::new().await;
    let f = &app.fixture;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let profile = page_html(&server, "/profile", &cookie).await;
    let panel = "/profile?panel=keys";
    let scoped = format!("{panel}&household={}", f.household.slug);
    let link = Selector::parse(r#"a[data-profile-flow-entry="keys"]"#).unwrap();
    let href = format!("{scoped}#security");
    assert!(
        Html::parse_document(&profile)
            .select(&link)
            .any(|a| a.attr("href") == Some(href.as_str()))
    );
    let formats = [
        ("text/html", true),
        ("text/vnd.medtracker.profile-flow+html", false),
    ];
    for path in [panel, scoped.as_str()] {
        for (accept, _) in formats {
            let denied = server.get(path).add_header(header::ACCEPT, accept).await;
            assert_eq!(denied.status_code(), StatusCode::SEE_OTHER);
            assert_eq!(denied.header(header::LOCATION), "/login");
            assert_eq!(denied.header(header::CACHE_CONTROL), "no-store");
            assert!(!denied.text().contains("authenticity_token"));
            assert!(!denied.text().contains(&f.account.email));
        }
    }
    page_html(&server, "/profile", &cookie).await;
    let budget = PageQueryBudget::new();
    for path in [panel, scoped.as_str()] {
        for (accept, full) in formats {
            let response = budget
                .measure(async {
                    server
                        .get(path)
                        .add_header(header::COOKIE, cookie.as_str())
                        .add_header(header::ACCEPT, accept)
                        .await
                })
                .await;
            assert_eq!(response.status_code(), StatusCode::OK);
            assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
            let html = response.text();
            assert_eq!(html.contains("data-profile-dialog-host"), full);
            assert_eq!(html.contains("<html"), full);
            assert!(html.contains(r#"data-profile-flow-root data-flow-kind="keys""#));
            assert!(html.contains(r#"name="permission_care:read""#));
            assert!(html.contains(&format!("name=\"household_{}\"", f.household.id)));
            let form = Selector::parse(r#"form[action^="/account/security/keys?"]"#).unwrap();
            let document = Html::parse_document(&html);
            let form = document.select(&form).next().unwrap();
            let mut action = "/account/security/keys?profile_flow=keys".to_owned();
            if path == scoped {
                action.push_str(&format!("&profile_household={}", f.household.slug));
            }
            assert_eq!(form.attr("action"), Some(action.as_str()));
            let csrf = Selector::parse(r#"input[name="authenticity_token"]"#).unwrap();
            assert!(
                form.select(&csrf)
                    .any(|input| input.attr("value").is_some_and(|token| !token.is_empty()))
            );
        }
    }
    let calls = budget.calls(4);
    println!("profile key panel full, dialog, scoped full, scoped dialog: {calls:?}");
    close_page_server(boot, server, app).await;
    assert!(
        calls[0] <= 43 && calls[1] <= 23 && calls[2] <= 35 && calls[3] <= 35,
        "{calls:?}"
    );
}
