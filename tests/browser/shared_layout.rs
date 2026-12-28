use crate::harness::{self, named};
use playwright_rs::protocol::{Animations, ScreenshotOptions, Viewport};
use playwright_rs::protocol::{AriaRole, BrowserContextOptions};
use playwright_rs::{expect, expect_page};
use sea_orm::{ActiveModelTrait, ConnectionTrait, EntityTrait, IntoActiveModel, Set};

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn profile_connect_mobile_shows_the_proxy_origin() {
    harness::proxy_journey(
        Viewport { width: 1440, height: 1000 },
        |journey| {
            Box::pin(async move {
                let page = &journey.page;
                let request = page.context().unwrap().request().await.unwrap();
                let login = request.post(&format!("{}/api/auth/sign-in/email", journey.origin),
                    playwright_rs::protocol::FetchOptions::builder()
                        .headers(std::collections::HashMap::from([
                            ("Origin".into(), "https://medtracker.example.org:8443".into()),
                            ("Content-Type".into(), "application/json".into()),
                        ]))
                        .post_data(serde_json::json!({"email":"persistence@example.test","password":"password"}).to_string())
                        .build()).await.unwrap();
                assert_eq!(login.status(), 200);
                page.goto(&format!("{}/profile", journey.origin), None).await.unwrap();
                let summary = page.locator("#profile-connect-mobile summary");
                summary.focus().await.unwrap();
                page.keyboard().press("Enter", None).await.unwrap();
                let address = page.locator("#profile-connect-mobile code");
                expect(address).to_have_text("https://medtracker.example.org:8443").await.unwrap();
                expect(page.locator("#profile-connect-mobile svg")).to_be_visible().await.unwrap();
                let expanded = page.evaluate::<bool>(r#"async () => {
                    const panel = document.querySelector('#profile-connect-mobile');
                    const deadline = performance.now() + 3000;
                    while (performance.now() < deadline) {
                        await new Promise(requestAnimationFrame);
                        if (panel.open && panel.querySelector('code').getBoundingClientRect().bottom
                            <= panel.getBoundingClientRect().bottom) return true;
                    }
                    return false;
                }"#, None::<()>).await.unwrap();
                assert!(expanded);
                for (width, height) in [(1440, 1000), (390, 844)] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    for mode in ["light", "dark"] {
                        harness::device_appearance(page, mode).await;
                        page.evaluate::<bool>(r#"() => {
                          document.querySelector('#profile-connect-mobile').scrollIntoView({block:'center',behavior:'instant'});
                          return true;
                        }"#, None::<()>).await.unwrap();
                        capture(page, &format!("connect-mobile-{width}-{mode}")).await;
                    }
                }
            })
        },
    ).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn shared_layout_favicon_loads_on_login_and_dashboard() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let page = &journey.page;
                for screen in ["login", "dashboard"] {
                    if screen == "dashboard" {
                        harness::sign_in(journey).await;
                    }
                    for (name, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                        page.set_viewport_size(Viewport { width, height })
                            .await
                            .unwrap();
                        let path = if screen == "login" {
                            "/login"
                        } else {
                            "/households/persistence-fixture/dashboard"
                        };
                        page.goto(&format!("{}{path}", journey.origin), None)
                            .await
                            .unwrap();
                        let icon = page.evaluate::<serde_json::Value>(r#"async () => {
                        const link = document.querySelector('link[rel="icon"]');
                        if (!link) return null;
                        const response = await fetch(link.href);
                        const image = new Image();
                        image.src = link.href;
                        await image.decode();
                        return {href: new URL(link.href).pathname, type: link.type,
                            status: response.status, contentType: response.headers.get('content-type'),
                            width: image.naturalWidth, height: image.naturalHeight};
                    }"#, None::<()>).await.unwrap();
                        assert_eq!(icon, serde_json::json!({
                        "href": "/favicon.ico", "type": "image/png", "status": 200,
                        "contentType": "image/png", "width": 512, "height": 512
                    }), "{screen} at {width}px");
                        capture(page, &format!("favicon-{screen}-{name}")).await;
                    }
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn shared_layout_desktop_navigation_survives_route_changes() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let page = &journey.page;
                harness::sign_in(journey).await;
                for (path, section) in [
                    ("dashboard", "dashboard"),
                    ("medications", "inventory"),
                    ("people", "people"),
                    ("locations", "locations"),
                    ("profile", "profile"),
                    ("reports", "reports"),
                    ("admin", "administration"),
                    ("medications/new", "inventory"),
                    ("medications/finder", "finder"),
                ] {
                    if path.contains('/') {
                        page.goto(
                            &format!("{}/households/persistence-fixture/{path}", journey.origin),
                            None,
                        )
                        .await
                        .unwrap();
                    } else {
                        page.locator(format!(".app-sidebar [data-section={section}]"))
                            .click(None)
                            .await
                            .unwrap();
                    }
                    expect(page.locator(".app-sidebar"))
                        .to_be_visible()
                        .await
                        .unwrap();
                    expect(page.locator(format!(
                        ".app-sidebar [data-section={section}][aria-current=page]"
                    )))
                    .to_be_visible()
                    .await
                    .unwrap();
                    assert_eq!(
                        page.locator(".app-sidebar [aria-current=page]")
                            .count()
                            .await
                            .unwrap(),
                        1
                    );
                    let switcher = page.locator(".app-sidebar [data-household-trigger]");
                    expect(switcher.clone())
                        .to_contain_text("Synthetic household")
                        .await
                        .unwrap();
                    expect(switcher.clone()).to_be_visible().await.unwrap();
                    expect(switcher)
                        .to_have_attribute("title", "Households")
                        .await
                        .unwrap();
                    if ["dashboard", "medications", "profile", "reports"].contains(&path) {
                        if path == "reports" {
                            expect(page.locator("body[data-navigation-ready]"))
                                .to_be_visible()
                                .await
                                .unwrap();
                        }
                        capture(page, &format!("{section}-desktop")).await;
                    }
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_header_controls_reflow_at_enlarged_text() {
    harness::journey(
        Viewport {
            width: 320,
            height: 700,
        },
        |journey| {
            Box::pin(async move {
                let page = &journey.page;
                harness::sign_in(journey).await;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/dashboard",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("body[data-navigation-ready]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.evaluate::<()>(
                    "() => { document.documentElement.style.fontSize = '200%'; }",
                    None::<()>,
                )
                .await
                .unwrap();

                for (width, height) in [(320, 700), (390, 844), (1440, 1000)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    let search = if width < 1024 {
                        ".app-header [data-global-search-trigger]"
                    } else {
                        "[data-sidebar-search]"
                    };
                    let mut controls = vec![
                        (search, "#global_search_panel"),
                        ("[data-app-profile]", ".app-account-options"),
                    ];
                    if width < 1024 {
                        controls.insert(0, ("[data-app-drawer]", "#app-drawer"));
                    }
                    for (selector, panel) in controls {
                        let trigger = page.locator(selector);
                        trigger.focus().await.unwrap();
                        let reachable: bool = trigger
                            .evaluate(
                                r"control => {
                                    const {left, right, top, bottom, x, y, width, height} =
                                        control.getBoundingClientRect();
                                    return left >= 0 && right <= document.documentElement.clientWidth &&
                                        top >= 0 && bottom <= innerHeight &&
                                        control.contains(document.elementFromPoint(
                                            x + width / 2, y + height / 2
                                        ));
                                }",
                                None::<()>,
                            )
                            .await
                            .unwrap();
                        assert!(reachable, "{selector} must fit and be reachable at {width}px");
                        page.keyboard().press("Enter", None).await.unwrap();
                        let panel = page.locator(panel);
                        expect(panel.clone()).to_be_visible().await.unwrap();
                        page.keyboard().press("Escape", None).await.unwrap();
                        expect(panel).to_be_hidden().await.unwrap();
                        expect(trigger).to_be_focused().await.unwrap();
                    }
                    for theme in ["light", "dark"] {
                        harness::device_appearance(page, theme).await;
                        capture(page, &format!("dashboard-header-{width}-200-percent-{theme}"))
                            .await;
                    }
                }
            })
        },
    )
    .await;
}

async fn capture(page: &playwright_rs::protocol::Page, name: &str) {
    let directory = std::path::Path::new("docs/screenshots/shared-layout");
    std::fs::create_dir_all(directory).unwrap();
    page.screenshot_to_file(
        &directory.join(format!("{name}.png")),
        ScreenshotOptions::builder()
            .animations(Animations::Disabled)
            .build(),
    )
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn shared_layout_account_menu_signs_out_from_desktop_and_mobile() {
    for (name, width, height, scripts) in [
        ("desktop", 1440, 1000, true),
        ("mobile", 390, 844, true),
        ("desktop-no-script", 1440, 1000, false),
        ("mobile-no-script", 390, 844, false),
    ] {
        harness::journey(Viewport { width, height }, |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let original = journey.page.context().unwrap();
                let isolated = original
                    .browser()
                    .unwrap()
                    .new_context_with_options(
                        BrowserContextOptions::builder()
                            .javascript_enabled(scripts)
                            .viewport(Viewport { width, height })
                            .build(),
                    )
                    .await
                    .unwrap();
                isolated
                    .add_cookies(&original.cookies(None).await.unwrap())
                    .await
                    .unwrap();
                let account_page = isolated.new_page().await.unwrap();
                let page = &account_page;
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/medications",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                page.locator("[data-app-profile]").focus().await.unwrap();
                page.keyboard().press("Enter", None).await.unwrap();
                expect(page.locator("[data-account-menu] a[href$='/dashboard']"))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.locator("[data-account-menu] a[href$='/profile']"))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.locator("[data-account-menu] a[href$='/admin']"))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.locator("[data-account-menu] form[action='/logout'] button"))
                    .to_be_visible()
                    .await
                    .unwrap();
                assert!(page.evaluate::<bool>("() => { const menu = document.querySelector('.app-account-options'); const rect = menu.getBoundingClientRect(); return getComputedStyle(menu).position === 'absolute' && rect.left >= 0 && rect.right <= innerWidth && rect.bottom <= innerHeight && document.querySelector('.shell-header').getBoundingClientRect().height < 100; }", None::<()>).await.unwrap());
                capture(page, &format!("account-menu-{name}")).await;
                if name == "desktop" {
                    let themes: Vec<_> = include_str!("../../assets/static/css/themes.css")
                        .lines()
                        .filter_map(|line| line.trim().strip_prefix("name: \"")?.strip_suffix("\";"))
                        .collect();
                    assert!(!themes.is_empty());
                    let failures = page
                        .evaluate::<Vec<String>>(include_str!("theme-contrast.js"), Some(&themes))
                        .await
                        .unwrap();
                    assert!(failures.is_empty(), "{failures:?}");
                }
                let items = page.locator(".app-account-options :is(a, button)");
                assert_eq!(items.count().await.unwrap(), 4);
                for index in 0..4 {
                    let item = items.nth(index);
                    for state in ["rest", "hover", "focus"] {
                        match state {
                            "hover" => item.hover(None).await.unwrap(),
                            "focus" => item.focus().await.unwrap(),
                            _ => {}
                        }
                        let fits = page.evaluate::<bool>(r"index => {
                            const panel = document.querySelector('.app-account-options');
                            const items = [...panel.querySelectorAll('a, button')];
                            const labels = items.map(item => {
                                const range = document.createRange();
                                range.selectNodeContents(item);
                                return range.getBoundingClientRect();
                            });
                            const box = items[index].getBoundingClientRect();
                            const label = labels[index];
                            return box.height >= 44 && box.width >= 44 &&
                                Math.abs(box.left + box.width / 2 - label.left - label.width / 2) <= 1 &&
                                Math.abs(box.top + box.height / 2 - label.top - label.height / 2) <= 2 &&
                                panel.offsetWidth <= Math.max(...labels.map(rect => rect.width)) + 64;
                        }", Some(&index)).await.unwrap();
                        assert!(fits, "{name} account menu item {index} in {state}");
                    }
                }
                if scripts {
                    page.keyboard().press("Escape", None).await.unwrap();
                } else {
                    page.locator("[data-app-profile]")
                        .click(None)
                        .await
                        .unwrap();
                }
                expect(page.locator("[data-app-profile]"))
                    .to_be_focused()
                    .await
                    .unwrap();
                expect(page.locator("[data-account-menu] form[action='/logout'] button"))
                    .to_be_hidden()
                    .await
                    .unwrap();
                page.locator("[data-app-profile]")
                    .click(None)
                    .await
                    .unwrap();
                page.locator("[data-account-menu] a[href$='/profile']")
                    .click(None)
                    .await
                    .unwrap();
                assert!(page.url().ends_with("/profile"));
                page.locator("[data-app-profile]")
                    .click(None)
                    .await
                    .unwrap();
                page.locator("[data-account-menu] form[action='/logout'] button")
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("form[action='/login']"))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.goto(
                    &format!(
                        "{}/households/persistence-fixture/medications",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                expect(page.locator("form[action='/login']"))
                    .to_be_visible()
                    .await
                    .unwrap();
                isolated.close().await.unwrap();
            })
        })
        .await;
    }
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn shared_layout_mobile_drawer_and_narrow_pages() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                let page = &journey.page;
                harness::sign_in(journey).await;
                for width in [390, 320] {
                    page.set_viewport_size(Viewport { width, height: 844 })
                        .await
                        .unwrap();
                    for (path, section) in [
                        ("medications", "inventory"),
                        ("people", "people"),
                        ("profile", "profile"),
                        ("reports", "reports"),
                        ("add-medication", "inventory"),
                    ] {
                        let destination = if path == "profile" {
                            "/profile".to_owned()
                        } else {
                            format!("/households/persistence-fixture/{path}")
                        };
                        page.goto(
                            &format!("{}{destination}", journey.origin),
                            None,
                        )
                        .await
                        .unwrap();
                        let trigger = page.get_by_label("Open menu", true);
                        trigger.click(None).await.unwrap();
                        expect(page.locator("#app-drawer"))
                            .to_be_visible()
                            .await
                            .unwrap();
                        expect(page.locator(format!(
                            "#app-drawer [data-section={section}][aria-current=page]"
                        )))
                        .to_be_visible()
                        .await
                        .unwrap();
                        page.keyboard().press("Escape", None).await.unwrap();
                        expect(page.locator("[data-app-drawer]")).to_be_focused().await.unwrap();
                    let overflowing = page.evaluate::<serde_json::Value>("() => [...document.querySelectorAll(\"main *\")].filter(e => e.getBoundingClientRect().right > innerWidth).filter(e => !e.closest(\".overflow-x-auto\")).map(e => ({tag:e.tagName,classes:e.className,text:e.textContent.slice(0,80),right:e.getBoundingClientRect().right}))", None::<()>).await.unwrap();
                    assert!(!page.evaluate::<bool>("() => document.documentElement.scrollWidth > innerWidth",None::<()>).await.unwrap(), "{path} at {width}: {overflowing}");
                    assert_eq!(
                            page.locator(".dashboard-mobile-rail")
                                .count()
                                .await
                                .unwrap(),
                            0
                        );
                        assert_eq!(
                            page.locator("[data-mobile-shortcuts]")
                                .count()
                                .await
                                .unwrap(),
                            1
                        );
                        if path == "add-medication" {
                            expect(page.locator("[data-mobile-shortcuts] a[href$=\"/medications\"][aria-current=page]")).to_be_visible().await.unwrap();
                        }
                        let screenshot = if path == "add-medication" { path } else { section };
                        if path == "reports" {
                            expect(page.locator("body[data-navigation-ready]"))
                                .to_be_visible()
                                .await
                                .unwrap();
                        }
                        capture(page, &format!("{screenshot}-{width}")).await;
                    }
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn shared_layout_fallback_and_permission_boundaries() {
    harness::journey(Viewport {width:1440,height:1000}, |journey| {
        Box::pin(async move {
            let page=&journey.page;
            page.goto(&format!("{}/login",journey.origin),None).await.unwrap();
            assert_eq!(page.locator(".app-sidebar").count().await.unwrap(),0);
            capture(page,"login-desktop").await;
            harness::sign_in(journey).await;
            let context=page.context().unwrap();
            let no_script=context.browser().unwrap().new_context_with_options(BrowserContextOptions::builder().javascript_enabled(false).viewport(Viewport {width:390,height:844}).build()).await.unwrap();
            no_script.add_cookies(&context.cookies(None).await.unwrap()).await.unwrap();
            let fallback=no_script.new_page().await.unwrap();
            fallback.goto(&format!("{}/households/persistence-fixture/medications",journey.origin),None).await.unwrap();
            fallback.locator("[data-app-drawer]").click(None).await.unwrap();
            expect(fallback.locator("#app-drawer a[href$='/dashboard']")).to_be_visible().await.unwrap();
            expect(fallback.locator("#app-drawer a[href$='/profile']")).to_be_visible().await.unwrap();
            expect(fallback.locator("#app-drawer form[action='/logout'] button")).to_be_visible().await.unwrap();
            fallback.locator("#app-drawer [data-household-trigger]").click(None).await.unwrap();
            expect(fallback.locator("#drawer-households button[aria-current=true]")).to_be_visible().await.unwrap();
            fallback.locator("#drawer-households button[aria-current=true]").click(None).await.unwrap();
            assert!(fallback.url().ends_with("/dashboard"));
            fallback.locator("[data-app-profile]").click(None).await.unwrap();
            expect(fallback.locator("[data-account-menu] form[action='/logout'] button")).to_be_visible().await.unwrap();
            fallback.locator("[data-account-section=profile]").click(None).await.unwrap();
            expect(fallback.locator("#security form[action='/logout'] button")).to_be_visible().await.unwrap();
            expect(fallback.locator("[data-profile-navigation-fallback]")).to_have_count(0).await.unwrap();
            assert_eq!(fallback.locator("[data-dialog-open='appearance-dialog']").count().await.unwrap(), 0);
            capture(&fallback,"inventory-no-script-390").await;
            fallback.goto(&format!("{}/households/persistence-fixture/dashboard",journey.origin),None).await.unwrap();
            fallback.locator("[data-dashboard-selector] > summary").click(None).await.unwrap();
            fallback.locator("[data-person-id=all]").click(None).await.unwrap();
            expect(fallback.locator("[data-dashboard-selector]")).to_have_attribute("data-selected-person", "all").await.unwrap();
            expect(fallback.locator("[data-dashboard-selector] button")).to_have_count(0).await.unwrap();
            no_script.close().await.unwrap();
            page.route("**/profile/households/*/navigation",|route|async move {route.abort(None).await}).await.unwrap();
            page.route("**/assets/*/js/app-navigation.js",|route|async move {route.abort(None).await}).await.unwrap();
            page.reload(None).await.unwrap();
            expect(page.locator(".app-sidebar [data-section=dashboard]")).to_be_visible().await.unwrap();
            page.locator("[data-app-profile]").click(None).await.unwrap();
            page.locator("[data-account-section=profile]").click(None).await.unwrap();
            page.locator("#profile-tab-security").click(None).await.unwrap();
            expect(page.locator("#security form[action='/logout'] button")).to_be_visible().await.unwrap();
            page.unroute("**/assets/*/js/app-navigation.js").await.unwrap();
            page.unroute("**/profile/households/*/navigation").await.unwrap();
            journey.admin.execute_unprepared("UPDATE household_memberships SET role='member' WHERE id=74001").await.unwrap();
            page.reload(None).await.unwrap();
            expect(page.locator("[data-app-profile]")).to_be_visible().await.unwrap();
            expect(page.locator("[data-account-section=administration]")).to_have_count(0).await.unwrap();
            assert_eq!(page.locator(".app-sidebar [data-section=administration]").count().await.unwrap(),0);
            journey.admin.execute_unprepared("UPDATE household_memberships SET status='revoked',revoked_at=now(),permissions_version=permissions_version+1 WHERE id=74001").await.unwrap();
            page.goto(&format!("{}/households/choose?switch=1",journey.origin),None).await.unwrap();
            assert_eq!(page.locator(".app-sidebar").count().await.unwrap(),0);
            capture(page,"householdless-desktop").await;
            page.goto(&format!("{}/households/persistence-fixture/medications",journey.origin),None).await.unwrap();
            assert_eq!(page.locator(".app-sidebar").count().await.unwrap(),0);
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn shared_layout_server_navigation_and_rail_persist_across_household_pages() {
    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| Box::pin(async move {
        harness::sign_in(journey).await;
        let page = &journey.page;
        page.locator("label[for=app-sidebar-expanded]").click(None).await.unwrap();
        for path in ["dashboard", "medications", "people", "locations", "reports", "profile", "admin"] {
            let destination = if path == "profile" { "/profile".to_owned() } else { format!("/households/persistence-fixture/{path}") };
            page.goto(&format!("{}{destination}", journey.origin), None).await.unwrap();
            assert!(page.evaluate::<bool>("() => { const toggle = document.querySelector('[data-sidebar-expanded]'); return !toggle.checked && !toggle.hasAttribute('checked') && document.querySelector('.app-sidebar').getBoundingClientRect().width === 80 && !performance.getEntriesByType('resource').some(entry => new URL(entry.name).pathname.match(/^\\/profile\\/households\\/[^/]+\\/navigation$/)); }", None::<()>).await.unwrap(), "{path}");
            expect(page.get_by_role(AriaRole::Link, named(med_tracker::WORDMARK))).to_be_visible().await.unwrap();
            assert!(page.evaluate::<bool>("() => getComputedStyle(document.querySelector('.app-sidebar-search kbd')).display === 'none'", None::<()>).await.unwrap(), "shortcut hint visible in {path} icon rail");
            expect(page.locator("[data-account-section=profile]")).to_have_attribute("href", "/profile").await.unwrap();
            page.locator(".app-sidebar [data-household-trigger]").click(None).await.unwrap();
            expect(page.locator("#sidebar-households button[aria-current=true]")).to_be_visible().await.unwrap();
            page.keyboard().press("Escape", None).await.unwrap();
        }
        capture(page, "profile-icon-rail").await;
        page.set_viewport_size(Viewport { width: 390, height: 844 }).await.unwrap();
        expect(page.locator("[data-sidebar-expanded]")).to_be_hidden().await.unwrap();
    })).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn shared_layout_direct_pages_persist_new_csrf_cookie_for_shell_forms() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let original = journey.page.context().unwrap();
                let session_cookies = original
                    .cookies(None)
                    .await
                    .unwrap()
                    .into_iter()
                    .filter(|cookie| !cookie.name.contains("csrf"))
                    .collect::<Vec<_>>();
                for path in [
                    "search",
                    "medications/workflow",
                    "medications/80001/dosage_options",
                ] {
                    let isolated = original
                        .browser()
                        .unwrap()
                        .new_context_with_options(
                            BrowserContextOptions::builder()
                                .javascript_enabled(false)
                                .viewport(Viewport {
                                    width: 1440,
                                    height: 1000,
                                })
                                .build(),
                        )
                        .await
                        .unwrap();
                    isolated.add_cookies(&session_cookies).await.unwrap();
                    let page = isolated.new_page().await.unwrap();
                    page.goto(
                        &format!("{}/households/persistence-fixture/{path}", journey.origin),
                        None,
                    )
                    .await
                    .unwrap();
                    assert!(
                        isolated
                            .cookies(None)
                            .await
                            .unwrap()
                            .iter()
                            .any(|cookie| cookie.name.contains("csrf") && !cookie.value.is_empty()),
                        "{path}"
                    );
                    page.locator(".app-sidebar [data-household-trigger]")
                        .click(None)
                        .await
                        .unwrap();
                    page.locator(
                        "#sidebar-households form[action='/households/select'] button[aria-current=true]",
                    )
                    .click(None)
                    .await
                    .unwrap();
                    assert!(page.url().ends_with("/dashboard"), "{path}: {}", page.url());
                    isolated.close().await.unwrap();
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn shared_layout_system_administration_and_profile_work_without_a_household() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let page = &journey.page;
                harness::sign_in(journey).await;
                let now = chrono::Utc::now().naive_utc();
                med_tracker::models::_entities::platform_admins::ActiveModel {
                    account_id: Set(71001),
                    status: Set("active".into()),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                page.reload(None).await.unwrap();
                page.locator("[data-app-profile]")
                    .click(None)
                    .await
                    .unwrap();
                page.locator("[data-account-section=profile]")
                    .click(None)
                    .await
                    .unwrap();
                page.locator("#profile-tab-security")
                    .click(None)
                    .await
                    .unwrap();
                let administration = page.locator(".app-sidebar [data-section=administration]");
                expect(administration.clone())
                    .to_be_visible()
                    .await
                    .unwrap();
                assert_eq!(administration.count().await.unwrap(), 1);
                if let Err(error) = administration.click(None).await {
                    let hit = page.evaluate::<serde_json::Value>(
                        "() => { const link = document.querySelector('.app-sidebar [data-section=administration]'); if (!link) return { missing: true }; const bounds = link.getBoundingClientRect(); const hit = document.elementFromPoint(bounds.x + bounds.width / 2, bounds.y + bounds.height / 2); return { withinLink: link.contains(hit), hitTag: hit?.tagName, hitClass: hit?.getAttribute('class'), openDialogs: [...document.querySelectorAll('dialog[open]')].map(dialog => dialog.id) }; }",
                        None::<()>,
                    ).await;
                    panic!("Administration click failed: {error}; hit test: {hit:?}");
                }
                expect(page.locator(".admin-navigation a[href='/administration/nhs-dmd']"))
                    .to_be_visible()
                    .await
                    .unwrap();
                assert_eq!(page.locator(".app-sidebar").count().await.unwrap(), 1);
                capture(page, "administration-desktop").await;
                let mut membership =
                    med_tracker::models::_entities::household_memberships::Entity::find_by_id(
                        74001,
                    )
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap()
                    .into_active_model();
                membership.status = Set("revoked".into());
                membership.revoked_at = Set(Some(now));
                membership.update(&journey.admin).await.unwrap();
                page.set_viewport_size(Viewport {
                    width: 390,
                    height: 844,
                })
                .await
                .unwrap();
                page.goto(&format!("{}/administration/nhs-dmd", journey.origin), None)
                    .await
                    .unwrap();
                expect(page.locator(".admin-navigation a[aria-current=page]"))
                .to_be_visible()
                .await
                .unwrap();
                expect(page.locator(".admin-navigation a[aria-current=page]"))
                    .to_contain_text("NHS dm+d")
                    .await
                    .unwrap();
                assert_eq!(page.locator(".app-sidebar").count().await.unwrap(), 0);
                expect(page.get_by_role(AriaRole::Link, named("Profile")))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.set_viewport_size(Viewport {
                    width: 1440,
                    height: 1000,
                })
                .await
                .unwrap();
                page.goto(&format!("{}/account/security", journey.origin), None)
                    .await
                    .unwrap();
                assert_eq!(page.locator(".app-sidebar").count().await.unwrap(), 0);
                capture(page, "account-security-desktop").await;
                page.set_viewport_size(Viewport {
                    width: 320,
                    height: 844,
                })
                .await
                .unwrap();
                assert!(
                    !page
                        .evaluate::<bool>(
                            "() => document.documentElement.scrollWidth > innerWidth",
                            None::<()>
                        )
                        .await
                        .unwrap()
                );
                capture(page, "account-security-320").await;
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn shared_layout_search_and_account_do_not_compete() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let page = &journey.page;
                harness::sign_in(journey).await;
                page.locator("[data-sidebar-search]")
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("#global_search_panel"))
                    .to_be_visible()
                    .await
                    .unwrap();
                assert_eq!(
                    page.locator("#global_search_panel .modal-box [data-global-search-close]")
                        .count()
                        .await
                        .unwrap(),
                    0,
                );
                expect(page.locator("#global_search_query"))
                    .to_be_focused()
                    .await
                    .unwrap();
                for width in [1440, 390, 320] {
                    page.set_viewport_size(Viewport {
                        width,
                        height: 1000,
                    })
                    .await
                    .unwrap();
                    capture(page, &format!("search-spotlight-{width}")).await;
                }
                page.set_viewport_size(Viewport {
                    width: 1440,
                    height: 1000,
                })
                .await
                .unwrap();
                page.keyboard().press("Escape", None).await.unwrap();
                expect(page.locator("[data-sidebar-search]"))
                    .to_be_focused()
                    .await
                    .unwrap();
                page.locator(".app-sidebar [data-household-trigger]")
                    .click(None)
                    .await
                    .unwrap();
                page.keyboard().press("Control+k", None).await.unwrap();
                expect(page.locator("#global_search_panel"))
                    .to_be_visible()
                    .await
                    .unwrap();
                assert_eq!(
                    page.locator(".app-navigation-panel[open]")
                        .count()
                        .await
                        .unwrap(),
                    0
                );
                page.keyboard().press("Escape", None).await.unwrap();
                expect(page.locator(".app-sidebar [data-household-trigger]"))
                    .to_be_focused()
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn shared_layout_mobile_native_dialog_transitions() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                let page = &journey.page;
                harness::sign_in(journey).await;
                let trigger = page.locator("[data-app-drawer]");
                trigger.click(None).await.unwrap();
                expect(page.locator("#app-drawer:modal"))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.locator("#app-drawer [data-household-trigger]")
                    .click(None)
                    .await
                    .unwrap();
                capture(page, "mobile-dialog-households").await;
                page.keyboard().press("Escape", None).await.unwrap();
                expect(page.locator("#app-drawer"))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.keyboard().press("Control+k", None).await.unwrap();
                expect(page.locator("#global_search_panel"))
                    .to_be_visible()
                    .await
                    .unwrap();
                capture(page, "mobile-dialog-search").await;
                page.keyboard().press("Escape", None).await.unwrap();
                expect(trigger.clone()).to_be_focused().await.unwrap();
                trigger.click(None).await.unwrap();
                expect(page.locator("#app-drawer:modal"))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.mouse().click(350.0, 400.0, None).await.unwrap();
                expect(page.locator("#app-drawer"))
                    .to_be_hidden()
                    .await
                    .unwrap();
                expect(trigger.clone()).to_be_focused().await.unwrap();
                trigger.click(None).await.unwrap();
                expect(page.locator("#app-drawer:modal"))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.set_viewport_size(Viewport {
                    width: 1440,
                    height: 1000,
                })
                .await
                .unwrap();
                expect(page.locator("#app-drawer"))
                    .to_be_hidden()
                    .await
                    .unwrap();
                capture(page, "mobile-dialog-resized-desktop").await;
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn shared_layout_search_handles_rapid_escape_and_queued_dialog_close() {
    harness::journey(Viewport { width:1440,height:1000 },|journey|Box::pin(async move {
        let page=&journey.page;
        harness::sign_in(journey).await;
        expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
        let observed=page.evaluate::<serde_json::Value>(r#"async () => {
            const panel=document.querySelector('[data-global-search]');
            const input=panel.querySelector('#global_search_query');
            const search=document.querySelector('[data-sidebar-search]');
            const account=document.querySelector('.app-sidebar [data-household-trigger]');
            const dialog=document.querySelector('#sidebar-households');
            const focus=[];
            document.addEventListener('focusin',event=>focus.push(event.target.id || event.target.getAttribute('data-sidebar-search')!==null && 'sidebar-search' || event.target.getAttribute('data-household-trigger')!==null && 'sidebar-account' || event.target.tagName));
            search.focus();
            search.click();
            const rapidBefore=document.activeElement===input?'input':'opener';
            const queuedSearchClose=new Promise(resolve=>panel.addEventListener('close',resolve,{once:true}));
            panel.dispatchEvent(new Event('cancel',{cancelable:true}));
            const rapid={closed:!panel.open,restored:document.activeElement===search,before:rapidBefore};
            panel.querySelector('[data-global-search-close]').click();
            account.click();
            const closed=new Promise(resolve=>dialog.addEventListener('close',resolve,{once:true}));
            document.activeElement.dispatchEvent(new KeyboardEvent('keydown',{key:'k',ctrlKey:true,bubbles:true,cancelable:true}));
            input.focus();
            await closed;
            await queuedSearchClose;
            const queued={closed:!panel.open,inputFocused:document.activeElement===input,dialogClosed:!dialog.closest('details').open};
            return {rapid,queued,focus};
        }"#,None::<()>).await.unwrap();
        assert_eq!(observed["rapid"]["closed"],true,"{observed}");
        assert_eq!(observed["rapid"]["restored"],true,"{observed}");
        assert_eq!(observed["queued"]["closed"],false,"{observed}");
        assert_eq!(observed["queued"]["inputFocused"],true,"{observed}");
        assert_eq!(observed["queued"]["dialogClosed"],true,"{observed}");
        page.keyboard().press("Escape",None).await.unwrap();
        expect(page.locator(".app-sidebar [data-household-trigger]")).to_be_focused().await.unwrap();
    })).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn shared_layout_search_suggests_commands_on_a_blank_query() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let original_url = page.url();
                let trigger = page.locator("[data-sidebar-search]");
                let input = page.locator("#global_search_query");
                let results = page.locator("[data-global-search-result]");
                let active = page.locator("[data-global-search-active='true']");
                let inventory = page.locator("[data-global-search-result][href$='/medications']");
                trigger.focus().await.unwrap();
                page.keyboard().press("Control+k", None).await.unwrap();

                expect(inventory.clone()).to_be_visible().await.unwrap();
                expect(input.clone()).to_be_focused().await.unwrap();
                expect(page.locator("#global_search_keyboard_hint"))
                    .to_have_text("↑/↓ to select, Enter to open, Esc to close")
                    .await
                    .unwrap();
                let suggested = results.count().await.unwrap();
                assert!(suggested > 1);

                page.keyboard().press("Enter", None).await.unwrap();
                expect(input.clone()).to_be_focused().await.unwrap();
                assert_eq!(page.url(), original_url);
                assert_eq!(active.count().await.unwrap(), 0);

                let ime_key_untouched: bool = page
                    .evaluate(
                        r#"() => document.activeElement.dispatchEvent(new KeyboardEvent('keydown', {
                            key: 'ArrowDown', bubbles: true, cancelable: true, isComposing: true
                        }))"#,
                        None::<&()>,
                    )
                    .await
                    .unwrap();
                assert!(ime_key_untouched);
                assert_eq!(active.count().await.unwrap(), 0);

                page.keyboard().press("ArrowUp", None).await.unwrap();
                let last = results.last();
                assert_eq!(
                    active.get_attribute("href").await.unwrap(),
                    last.get_attribute("href").await.unwrap()
                );
                expect(input.clone()).to_be_focused().await.unwrap();

                input.fill("Inventory", None).await.unwrap();
                expect(inventory.clone()).to_be_visible().await.unwrap();
                assert!(results.count().await.unwrap() < suggested);
                input.fill("", None).await.unwrap();
                expect(results.clone())
                    .to_have_count(suggested)
                    .await
                    .unwrap();
                assert_eq!(active.count().await.unwrap(), 0);
                page.evaluate::<()>(
                    r#"() => {
                            document.querySelector('[data-global-search-result]')
                                .dispatchEvent(new MouseEvent('mouseenter'));
                        }"#,
                    None::<&()>,
                )
                .await
                .unwrap();
                assert_eq!(active.count().await.unwrap(), 1);
                page.keyboard().press("Enter", None).await.unwrap();
                expect(input.clone()).to_be_focused().await.unwrap();
                assert_eq!(page.url(), original_url);
                capture(page, "search-suggestions-desktop").await;
                page.set_viewport_size(Viewport {
                    width: 320,
                    height: 844,
                })
                .await
                .unwrap();
                capture(page, "search-suggestions-narrow").await;

                page.set_viewport_size(Viewport {
                    width: 1440,
                    height: 1000,
                })
                .await
                .unwrap();
                page.keyboard().press("Escape", None).await.unwrap();
                expect(trigger).to_be_focused().await.unwrap();
                page.keyboard().press("Control+k", None).await.unwrap();
                expect(inventory.clone()).to_be_visible().await.unwrap();
                page.keyboard().press("ArrowUp", None).await.unwrap();
                let selected = active.get_attribute("href").await.unwrap().unwrap();
                page.keyboard().press("Enter", None).await.unwrap();
                expect(page.locator("#global_search_panel"))
                    .to_be_hidden()
                    .await
                    .unwrap();
                expect_page(page)
                    .to_have_url(&format!("{}{selected}", journey.origin))
                    .await
                    .unwrap();

                page.goto(&original_url, None).await.unwrap();
                page.keyboard().press("Control+k", None).await.unwrap();
                input.fill("Reports", None).await.unwrap();
                expect(page.locator("[data-global-search-result][href$='/reports']"))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.keyboard().press("Enter", None).await.unwrap();
                expect_page(page)
                    .to_have_url(&format!(
                        "{}/households/persistence-fixture/reports",
                        journey.origin
                    ))
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}
