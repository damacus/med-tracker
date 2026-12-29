use crate::harness::{self, named};
use base64::Engine as _;
use med_tracker::models::_entities::{
    accounts, household_memberships, medication_dose_occurrences, medication_takes, people,
    person_medications,
};
use playwright_rs::expect;
use playwright_rs::protocol::{
    Animations, AriaRole, FilePayload, FulfillOptions, ScreenshotOptions, Viewport,
};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set, sea_query::Expr};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn connected_services_chooses_a_personal_import() {
    harness::withings_journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(&format!("{}/profile", journey.origin), None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Connected services"))
                    .click(None)
                    .await
                    .unwrap();
                let connect = page.get_by_role(AriaRole::Button, named("Connect Withings"));
                expect(connect.clone()).to_be_visible().await.unwrap();
                let choice = page.locator("input[name=intraday]");
                choice.focus().await.unwrap();
                page.keyboard().press("Space", None).await.unwrap();
                expect(choice).to_be_checked().await.unwrap();
                let directory = std::path::Path::new("docs/screenshots/connected-services");
                std::fs::create_dir_all(directory).unwrap();
                for (size, width) in [("mobile", 390), ("desktop", 1440)] {
                    page.set_viewport_size(Viewport { width, height: 900 })
                        .await
                        .unwrap();
                    for theme in ["light", "dark"] {
                        harness::device_appearance(page, theme).await;
                        connect.focus().await.unwrap();
                        expect(connect.clone()).to_be_focused().await.unwrap();
                        page.screenshot_to_file(
                            &directory.join(format!("connect-{size}-{theme}.png")),
                            ScreenshotOptions::builder()
                                .animations(Animations::Disabled)
                                .full_page(true)
                                .build(),
                        )
                        .await
                        .unwrap();
                    }
                }
                page.locator("input[name=intraday]")
                    .uncheck(None)
                    .await
                    .unwrap();
                page.locator("input[name=start]")
                    .fill("2026-01-01", None)
                    .await
                    .unwrap();
                page.locator("input[name=heart]").check(None).await.unwrap();
                connect.click(None).await.unwrap();
                let confirm = page.get_by_role(AriaRole::Button, named("Confirm and import"));
                expect(confirm.clone()).to_be_visible().await.unwrap();
                expect(page.locator("main"))
                    .to_contain_text("900001")
                    .await
                    .unwrap();
                confirm.click(None).await.unwrap();
                let stop =
                    page.get_by_role(AriaRole::Button, named("Disconnect and keep readings"));
                expect(stop.clone()).to_be_visible().await.unwrap();
                let main = page.locator("main");
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
                while !main.inner_text().await.unwrap().contains("weight · 72.4") || !main.inner_text().await.unwrap().contains("Heart — last synced") {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "No reading arrived from the simulator"
                    );
                    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                    page.reload(None).await.unwrap();
                }
                let audit = med_tracker::models::_entities::versions::Entity::find()
                    .filter(
                        med_tracker::models::_entities::versions::Column::Event
                            .eq("connected_service_import"),
                    )
                    .all(&journey.admin)
                    .await
                    .unwrap()
                    .into_iter().find(|v| v.audit_context["changed"] == 1).expect("audit import alongside the reading");
                assert_eq!(audit.audit_context["changed"], 1);
                assert!(!audit.audit_context.to_string().contains("72.4"));
                for scenario in ["expired-token", "correction", "ecg"] {
                    let port = journey.withings_port.unwrap();
                    let response = reqwest::Client::new()
                        .post(format!("http://127.0.0.1:{port}/sim/scenario"))
                        .form(&[("name", scenario)]).send().await.unwrap();
                    assert_eq!(response.json::<serde_json::Value>().await.unwrap()["status"], 0);
                }
                page.get_by_role(AriaRole::Button, named("Sync now")).click(None).await.unwrap();
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
                while !main.inner_text().await.unwrap().contains("weight · 72.7") || !main.inner_text().await.unwrap().contains("ecg_uv") {
                    assert!(std::time::Instant::now() < deadline, "Missing correction or late ECG after token expiry");
                    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                    page.reload(None).await.unwrap();
                }
                page.evaluate::<()>(
                    "() => { dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true })); }",
                    None::<()>,
                ).await.unwrap();
                assert!(!main.inner_text().await.unwrap().contains("72.7"));
                page.evaluate::<()>(
                    "() => { dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true })); }",
                    None::<()>,
                ).await.unwrap();
                expect(main.clone()).to_contain_text("weight · 72.7").await.unwrap();
                stop.click(None).await.unwrap();
                expect(page.locator("main"))
                    .to_contain_text("Disconnected")
                    .await
                    .unwrap();
                expect(main).to_contain_text("weight · 72.7").await.unwrap();
                page.locator("main details summary")
                    .click(None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Delete all my Withings readings"))
                    .click(None)
                    .await
                    .unwrap();
                expect(connect).to_be_visible().await.unwrap();
                expect(page.locator("main"))
                    .not()
                    .to_contain_text("Withings history")
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn push_status_waits_for_the_notifications_panel() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.add_init_script(
                    r#"(() => {
                const request = window.fetch;
                window.pushRequests = [];
                window.fetch = function (url, options) {
                    const path = new URL(url, location.href).pathname;
                    if (/^\/profile\/households\/[^/]+\/push(\/status)?$/.test(path)) {
                        window.pushRequests.push(options?.method || 'GET');
                    }
                    return request.call(this, url, options);
                };
            })()"#,
                )
                .await
                .unwrap();
                let profile = format!("{}/profile", journey.origin);
                let panel = page.locator("#notifications");
                let status = page.locator("[data-push-status]");
                page.goto(&profile, None).await.unwrap();
                expect(panel.clone()).to_be_hidden().await.unwrap();
                let initial = page
                    .evaluate::<Vec<String>>("() => window.pushRequests", None::<()>)
                    .await
                    .unwrap();
                println!("Default profile push requests {initial:?}");
                assert!(initial.is_empty(), "{initial:?}");
                let advanced = page.locator("[data-profile-tab=advanced]");
                advanced.click(None).await.unwrap();
                advanced.press("ArrowLeft", None).await.unwrap();
                expect(panel.clone()).to_be_visible().await.unwrap();
                expect(status.clone())
                    .to_have_text("Browser notification delivery is not configured.")
                    .await
                    .unwrap();
                page.locator("[data-profile-tab=profile]")
                    .click(None)
                    .await
                    .unwrap();
                page.locator("[data-profile-tab=notifications]")
                    .click(None)
                    .await
                    .unwrap();
                expect(panel.clone()).to_be_visible().await.unwrap();
                for suffix in ["", "#notifications"] {
                    if !suffix.is_empty() {
                        page.goto(&format!("{profile}?locale=en{suffix}"), None)
                            .await
                            .unwrap();
                        expect(panel.clone()).to_be_visible().await.unwrap();
                        expect(status.clone())
                            .to_have_text("Browser notification delivery is not configured.")
                            .await
                            .unwrap();
                    }
                    let calls = page
                        .evaluate::<Vec<String>>("() => window.pushRequests", None::<()>)
                        .await
                        .unwrap();
                    println!("Opened notifications {suffix:?} push requests {calls:?}");
                    assert_eq!(calls, ["GET"]);
                }
                for (mode, label, post) in [
                    (
                        "other",
                        "The notification request failed. Try again.",
                        false,
                    ),
                    (
                        "unavailable",
                        "The notification request failed. Try again.",
                        false,
                    ),
                    ("empty", "Browser notifications are disabled.", false),
                    ("registered", "Browser notifications are disabled.", true),
                    (
                        "denied",
                        "Notifications are blocked in browser settings.",
                        true,
                    ),
                ] {
                    page.goto(&profile, None).await.unwrap();
                    page.evaluate::<()>(include_str!("profile-push-fixture.js"), Some(mode))
                        .await
                        .unwrap();
                    expect(status.clone()).to_have_text(label).await.unwrap();
                    let calls = page
                        .evaluate::<Vec<String>>("() => window.pushRequests", None::<()>)
                        .await
                        .unwrap();
                    let expected = if post {
                        vec!["GET", "POST"]
                    } else {
                        vec!["GET"]
                    };
                    assert_eq!(calls, expected, "{mode}");
                    if matches!(mode, "other" | "unavailable" | "denied") {
                        expect(page.locator("[data-push-enable]"))
                            .to_be_disabled()
                            .await
                            .unwrap();
                    }
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn gravatar_survives_temporary_profile_session_loss() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.route("https://www.gravatar.com/avatar/**", |route| async move {
                    let image = "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40'/>";
                    route
                        .fulfill(
                            FulfillOptions::builder()
                                .content_type("image/svg+xml")
                                .body_string(image)
                                .build(),
                        )
                        .await
                })
                .await
                .unwrap();
                page.goto(&format!("{}/profile", journey.origin), None)
                    .await
                    .unwrap();
                let checkbox = page.locator("#profile-gravatar");
                let (send, mut saves) = tokio::sync::mpsc::unbounded_channel();
                page.on_response(move |response| {
                    if url::Url::parse(response.url()).unwrap().path() == "/profile"
                        && response.status() != 200
                    {
                        let _ = send.send(response.status());
                    }
                    async { Ok(()) }
                })
                .await
                .unwrap();
                let image = page
                    .locator("main [data-profile-avatar]")
                    .first()
                    .locator("img[src*='gravatar.com/avatar/']");
                for enabled in [true, false] {
                    page.locator("#profile-avatar > summary")
                        .press("Enter", None)
                        .await
                        .unwrap();
                    if enabled {
                        checkbox.check(None).await.unwrap();
                    } else {
                        checkbox.uncheck(None).await.unwrap();
                    }
                    page.context()
                        .unwrap()
                        .clear_cookies(
                            playwright_rs::protocol::ClearCookiesOptions::default()
                                .name("medtracker_session"),
                        )
                        .await
                        .unwrap();
                    page.get_by_role(AriaRole::Button, named("Save Gravatar choice"))
                        .press("Enter", None)
                        .await
                        .unwrap();
                    let status =
                        tokio::time::timeout(std::time::Duration::from_secs(10), saves.recv())
                            .await
                            .expect("profile save response");
                    assert_eq!(status, Some(303));
                    expect(image.clone())
                        .to_have_count(usize::from(enabled))
                        .await
                        .unwrap();
                    page.reload(None).await.unwrap();
                    if enabled {
                        expect(checkbox.clone()).to_be_checked().await.unwrap();
                        expect(image.clone()).to_be_visible().await.unwrap();
                    } else {
                        expect(checkbox.clone())
                            .not()
                            .to_be_checked()
                            .await
                            .unwrap();
                        expect(image.clone()).to_have_count(0).await.unwrap();
                    }
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn profile_avatar_errors_preserve_the_choice_and_allow_retry() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                people::ActiveModel { id: Set(73001), avatar_key: Set(2), ..Default::default() }
                    .update(&journey.admin).await.unwrap();
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.route("https://www.gravatar.com/avatar/**", |route| async move {
                    route
                        .fulfill(
                            FulfillOptions::builder()
                                .status(404)
                                .body_string("missing")
                                .build(),
                        )
                        .await
                })
                .await
                .unwrap();
                page.goto(&format!("{}/profile", journey.origin), None)
                    .await
                    .unwrap();
                page.locator("#profile-avatar > summary")
                    .press("Enter", None)
                    .await
                    .unwrap();
                let opt_in = page.locator("#profile-gravatar");
                let save = page.get_by_role(AriaRole::Button, named("Save Gravatar choice"));
                opt_in.check(None).await.unwrap();
                save.press("Enter", None).await.unwrap();
                let warning = page.locator("#profile-avatar-gravatar-form [role=alert]");
                expect(warning.clone()).to_be_visible().await.unwrap();
                expect(warning.clone())
                    .to_contain_text("We couldn't load your Gravatar")
                    .await
                    .unwrap();
                expect(opt_in.clone()).to_be_checked().await.unwrap();
                page.reload(None).await.unwrap();
                page.locator("#profile-avatar > summary")
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(warning.clone()).to_be_visible().await.unwrap();
                expect(opt_in.clone()).to_be_checked().await.unwrap();
                let input = page.locator("#profile-avatar-file");
                let submit = page.locator("#profile-avatar-upload-form button");
                let alert = page.locator("#profile-avatar-upload-form [role=alert]");
                let server_errors = page.evaluate::<Vec<String>>(r#"async () => {
                    const form = document.querySelector('#profile-avatar-upload-form');
                    const errors = [];
                    for (const [type, size] of [['image/heic', 4], ['image/png', 4], ['image/jpeg', 5242881]]) {
                        const body = new FormData(form);
                        body.set('avatar', new Blob([new Uint8Array(size)], {type}), 'photo');
                        const response = await fetch(form.action, {method:'POST', body});
                        const template = document.createElement('template');
                        template.innerHTML = await response.text();
                        errors.push(response.status + ' ' + template.content.querySelector('#profile-avatar-upload-form [role=alert]')?.textContent);
                    }
                    return errors;
                }"#, None::<()>).await.unwrap();
                for (error, prefix) in server_errors.iter().zip(["422 Choose a PNG", "422 We couldn't read", "422 This image is too large"]) {
                    assert!(error.starts_with(prefix), "{error}");
                }
                for (file, mime, message) in [
                    (
                        "photo.heic",
                        "image/heic",
                        "Choose a PNG, JPEG or WebP image",
                    ),
                    ("broken.png", "image/png", "We couldn't read this image"),
                ] {
                    input
                        .set_input_files_payload(FilePayload::new(file, mime, vec![1, 2, 3]), None)
                        .await
                        .unwrap();
                    submit.press("Enter", None).await.unwrap();
                    expect(alert.clone())
                        .to_contain_text(message)
                        .await
                        .unwrap();
                    expect(alert.clone()).to_be_focused().await.unwrap();
                    assert!(
                        input
                            .evaluate::<bool>("input => input.files.length === 1", None::<()>)
                            .await
                            .unwrap()
                    );
                }
                let directory = std::path::Path::new("docs/screenshots/avatar-picker");
                std::fs::create_dir_all(directory).unwrap();
                for (size, width, height) in [("mobile", 390, 844), ("desktop", 1440, 1000)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    for theme in ["light", "dark"] {
                        harness::device_appearance(page, theme).await;
                        submit
                            .evaluate::<()>(
                                "node => { node.scrollIntoView({block:'center', behavior:'instant'}); }",
                                None::<()>,
                            )
                            .await
                            .unwrap();
                        page.screenshot_to_file(
                            &directory.join(format!("errors-{size}-{theme}.png")),
                            ScreenshotOptions::builder()
                                .animations(Animations::Disabled)
                                .build(),
                        )
                        .await
                        .unwrap();
                    }
                }
                let upload = "**/profile/avatar*";
                page.route(upload, |route| async move {
                    route.fulfill(FulfillOptions::builder().status(503).body_string("Unavailable").build()).await
                }).await.unwrap();
                let bytes = base64::engine::general_purpose::STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABAQMAAAAl21bKAAAAA1BMVEX/AAAZ4gk3AAAACklEQVQI12NgAAAAAgAB4iG8MwAAAABJRU5ErkJggg==").unwrap();
                input.set_input_files_payload(FilePayload::new("retry.png", "image/png", bytes), None).await.unwrap();
                submit.press("Enter", None).await.unwrap();
                expect(alert).to_contain_text("Refresh your profile").await.unwrap();
                assert!(input.evaluate::<bool>("input => input.files[0].name === 'retry.png'", None::<()>).await.unwrap());
                page.unroute(upload).await.unwrap();
                let route = "https://www.gravatar.com/avatar/**";
                page.unroute(route).await.unwrap();
                page.route(route, |route| async move {
                    route.fulfill(FulfillOptions::builder().content_type("image/svg+xml").body_string("<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40'></svg>").build()).await
                }).await.unwrap();
                save.press("Enter", None).await.unwrap();
                expect(warning.clone()).to_be_hidden().await.unwrap();
                expect(page.locator("#profile-avatar > summary img")).to_be_visible().await.unwrap();
                expect(opt_in.clone()).to_be_checked().await.unwrap();
                opt_in.uncheck(None).await.unwrap();
                save.press("Enter", None).await.unwrap();
                expect(page.locator("#profile-avatar > summary img")).to_have_count(0).await.unwrap();
                expect(warning).to_be_hidden().await.unwrap();
                expect(opt_in).not().to_be_checked().await.unwrap();
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn profile_avatar_picker_previews_cancels_and_restores_retained_photo() {
    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| {
        Box::pin(async move {
            crate::polish_followups::prepare_avatar_storage().await;
            people::ActiveModel { id: Set(73001), avatar_key: Set(2), email: Set(Some("portrait@example.test".into())), ..Default::default() }
                .update(&journey.admin).await.unwrap();
            harness::sign_in(journey).await;
            let page = &journey.page;
            let profile = format!("{}/profile", journey.origin);
            let household_avatar = format!("{}/households/persistence-fixture/people/73001/avatar", journey.origin);
            let gravatar_requests = Arc::new(AtomicUsize::new(0));
            let requests = gravatar_requests.clone();
            page.route("https://www.gravatar.com/avatar/**", move |route| {
                let requests = requests.clone();
                async move {
                    requests.fetch_add(1, Ordering::Relaxed);
                    route.fulfill(FulfillOptions::builder()
                        .content_type("image/svg+xml")
                        .body_string("<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40'><circle cx='20' cy='20' r='20'/></svg>")
                        .build()).await
                }
            }).await.unwrap();
            page.goto(&profile, None).await.unwrap();
            let hero = page.locator("main [data-profile-avatar]").first();
            expect(hero.locator("svg use")).to_have_attribute("href", "/static/person-avatars.svg#flower").await.unwrap();
            let controls = page.locator("#profile-avatar > summary");
            controls.press("Enter", None).await.unwrap();
            page.locator("#profile-gravatar").check(None).await.unwrap();
            page.get_by_role(AriaRole::Button, named("Save Gravatar choice")).press("Enter", None).await.unwrap();
            expect(hero.locator("img[src*='gravatar.com/avatar/']")).to_be_visible().await.unwrap();
            page.locator("#profile-gravatar").uncheck(None).await.unwrap();
            page.get_by_role(AriaRole::Button, named("Save Gravatar choice")).press("Enter", None).await.unwrap();
            expect(hero.locator("img")).to_have_count(0).await.unwrap();
            gravatar_requests.store(0, Ordering::Relaxed);
            let image = page.evaluate::<String>(r#"() => {
                const canvas = document.createElement('canvas');
                canvas.width = 4608;
                canvas.height = 3456;
                const context = canvas.getContext('2d');
                context.fillStyle = 'red';
                context.fillRect(0, 0, canvas.width, canvas.height);
                return canvas.toDataURL('image/jpeg').split(',')[1];
            }"#, None::<()>).await.unwrap();
            let bytes = base64::engine::general_purpose::STANDARD.decode(image).unwrap();
            page.locator("#profile-avatar-file").set_input_files_payload(FilePayload::new("synthetic.jpg", "image/jpeg", bytes), None).await.unwrap();
            page.locator("#profile-avatar-upload-form button[type=submit]").click(None).await.unwrap();
            expect(hero.locator("img")).to_be_visible().await.unwrap();
            let request = page.context().unwrap().request().await.unwrap();
            assert_eq!(request.get(&household_avatar, None).await.unwrap().status(), 200);

            let chooser = page.get_by_text("Choose an avatar", true);
            chooser.press("Enter", None).await.unwrap();
            let picker = page.locator("[data-avatar-picker]");
            let preview = picker.locator("[data-avatar-preview] svg use");
            let select = |name| picker.get_by_role(AriaRole::Radio, named(name));
            expect(select("Flower")).to_be_checked().await.unwrap();
            select("Flower").press("ArrowRight", None).await.unwrap();
            expect(select("Sun")).to_be_focused().await.unwrap();
            expect(preview.clone()).to_have_attribute("href", "/static/person-avatars.svg#sun").await.unwrap();
            select("Rocket").press("Space", None).await.unwrap();
            expect(preview.clone()).to_have_attribute("href", "/static/person-avatars.svg#rocket").await.unwrap();
            expect(hero.locator("img")).to_be_visible().await.unwrap();

            let directory = std::path::Path::new("docs/screenshots/avatar-picker");
            std::fs::create_dir_all(directory).unwrap();
            for (size, width, height, appearance) in [("desktop", 1440, 1000, "light"), ("desktop", 1440, 1000, "dark"), ("mobile", 390, 844, "light"), ("mobile", 390, 844, "dark")] {
                page.set_viewport_size(Viewport { width, height }).await.unwrap();
                harness::device_appearance(page, appearance).await;
                assert!(picker.evaluate::<bool>("form => form.scrollWidth === form.clientWidth", None::<()>).await.unwrap());
                page.screenshot_to_file(&directory.join(format!("preview-{size}-{appearance}.png")), ScreenshotOptions::builder().animations(Animations::Disabled).full_page(true).build()).await.unwrap();
            }
            let report = crate::accessibility_level_a::audit(page, "profile-avatar-picker").await;
            assert_eq!(report["violations"], serde_json::json!([]), "{report}");

            let save = picker.get_by_role(AriaRole::Button, named("Save avatar"));
            let choice_route = "**/profile/avatar/choice*";
            page.route(choice_route, |route| async move {
                route.fulfill(FulfillOptions::builder().status(503).body_string("Synthetic save failure").build()).await
            }).await.unwrap();
            save.press("Enter", None).await.unwrap();
            expect(picker.locator("[data-profile-submit-error]")).to_be_focused().await.unwrap();
            expect(select("Rocket")).to_be_checked().await.unwrap();
            expect(hero.locator("img")).to_be_visible().await.unwrap();
            page.unroute(choice_route).await.unwrap();
            save.press("Enter", None).await.unwrap();
            expect(hero.locator("img")).to_have_count(0).await.unwrap();
            expect(hero.locator("svg use")).to_have_attribute("href", "/static/person-avatars.svg#rocket").await.unwrap();
            let notice = page.locator("[data-avatar-inline-status]");
            expect(notice.clone()).to_have_text("Avatar saved").await.unwrap();
            assert!(notice.evaluate::<bool>("notice => { const box = notice.getBoundingClientRect(); return box.top >= 0 && box.bottom <= window.innerHeight; }", None::<()>).await.unwrap());
            page.screenshot_to_file(&directory.join("saved-mobile-dark.png"), ScreenshotOptions::builder().animations(Animations::Disabled).full_page(true).build()).await.unwrap();
            assert_eq!(request.get(&household_avatar, None).await.unwrap().status(), 404);
            select("Sun").press("Space", None).await.unwrap();
            expect(preview).to_have_attribute("href", "/static/person-avatars.svg#sun").await.unwrap();
            expect(notice).to_have_text("").await.unwrap();
            picker.get_by_role(AriaRole::Button, named("Cancel")).press("Enter", None).await.unwrap();
            expect(chooser).to_be_focused().await.unwrap();
            expect(hero.locator("svg use")).to_have_attribute("href", "/static/person-avatars.svg#rocket").await.unwrap();
            page.reload(None).await.unwrap();
            expect(hero.locator("svg use")).to_have_attribute("href", "/static/person-avatars.svg#rocket").await.unwrap();
            let dashboard = format!("{}/households/persistence-fixture/dashboard?dashboard_person_id=73001", journey.origin);
            let reports = format!("{}/households/persistence-fixture/reports?person_id=73001", journey.origin);
            let photo_markup = scraper::Selector::parse("[data-dashboard-selector] summary img, [data-dashboard-selector] a[data-person-id='73001'] img").unwrap();
            for url in [&dashboard, &reports] {
                let html = request.get(url, None).await.unwrap().text().await.unwrap();
                let document = scraper::Html::parse_document(&html);
                assert_eq!(document.select(&photo_markup).count(), 0, "{url} must not ask the browser to load the dormant photo");
            }
            page.goto(&dashboard, None).await.unwrap();
            let selected = page.locator("[data-testid=dashboard-person-selector-summary]");
            expect(selected.locator("svg use")).to_have_attribute("href", "/static/person-avatars.svg#rocket").await.unwrap();
            expect(selected.locator("img")).to_have_count(0).await.unwrap();

            page.context().unwrap().clear_cookies(None).await.unwrap();
            harness::sign_in(journey).await;
            page.goto(&profile, None).await.unwrap();
            expect(hero.locator("svg use")).to_have_attribute("href", "/static/person-avatars.svg#rocket").await.unwrap();
            controls.press("Enter", None).await.unwrap();
            page.get_by_role(AriaRole::Button, named("Use uploaded photo")).press("Enter", None).await.unwrap();
            expect(hero.locator("img")).to_be_visible().await.unwrap();
            assert_eq!(request.get(&household_avatar, None).await.unwrap().status(), 200);
            assert_eq!(gravatar_requests.load(Ordering::Relaxed), 0);

            let opt_in = page.locator("#profile-gravatar");
            let save_gravatar = page.get_by_role(AriaRole::Button, named("Save Gravatar choice"));
            let gravatar = hero.locator("img[src*='gravatar.com/avatar/']");
            opt_in.check(None).await.unwrap();
            save_gravatar.press("Enter", None).await.unwrap();
            expect(gravatar.clone()).to_be_visible().await.unwrap();
            assert!(gravatar.evaluate::<bool>("async image => { await image.decode(); return true; }", None::<()>).await.unwrap());
            let consented_requests = gravatar_requests.load(Ordering::Relaxed);
            assert!(consented_requests > 0);
            select("Flower").press("Space", None).await.unwrap();
            save.press("Enter", None).await.unwrap();
            expect(gravatar.clone()).to_have_count(0).await.unwrap();
            page.reload(None).await.unwrap();
            expect(hero.locator("svg use")).to_have_attribute("href", "/static/person-avatars.svg#flower").await.unwrap();
            assert_eq!(gravatar_requests.load(Ordering::Relaxed), consented_requests);
            controls.press("Enter", None).await.unwrap();
            expect(opt_in.clone()).not().to_be_checked().await.unwrap();
            opt_in.check(None).await.unwrap();
            save_gravatar.press("Enter", None).await.unwrap();
            expect(gravatar.clone()).to_be_visible().await.unwrap();
            assert!(gravatar.evaluate::<bool>("async image => { await image.decode(); return true; }", None::<()>).await.unwrap());
            assert!(gravatar_requests.load(Ordering::Relaxed) > consented_requests);
        })
    }).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn household_free_profile_preserves_editing_and_personal_history_breadcrumb() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                crate::polish_followups::prepare_avatar_storage().await;
                harness::sign_in(journey).await;
                let page = &journey.page;
                let account = accounts::Entity::find()
                    .filter(accounts::Column::Email.eq("persistence@example.test"))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                let profile_icon = page.locator("[data-app-profile] [data-profile-avatar] svg use");
                let saved_icon = profile_icon.get_attribute("href").await.unwrap().unwrap();
                assert!(saved_icon.starts_with("/static/person-avatars.svg#"));
                let assignment = person_medications::Entity::find().filter(person_medications::Column::PersonId.eq(account.person_id)).one(&journey.admin).await.unwrap().unwrap();
                let now = chrono::Utc::now().naive_utc();
                medication_takes::ActiveModel {
                    household_id: Set(assignment.household_id), person_medication_id: Set(Some(assignment.id)),
                    taken_from_medication_id: Set(Some(assignment.medication_id)), dose_amount: Set(Some(sea_orm::prelude::Decimal::new(2, 0))), dose_unit: Set(Some("tablet".into())),
                    taken_at: Set(Some(now)), created_at: Set(now), updated_at: Set(now), ..Default::default()
                }.insert(&journey.admin).await.unwrap();
                let recorder = household_memberships::Entity::find()
                    .filter(household_memberships::Column::HouseholdId.eq(assignment.household_id))
                    .filter(household_memberships::Column::PersonId.eq(account.person_id))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                let scheduled = now - chrono::Duration::days(1);
                medication_dose_occurrences::ActiveModel {
                    household_id: Set(assignment.household_id),
                    person_medication_id: Set(Some(assignment.id)),
                    portable_id: Set(uuid::Uuid::new_v4().to_string()),
                    window_starts_on: Set(scheduled.date()),
                    window_ends_on: Set(Some(scheduled.date())),
                    position: Set(1),
                    scheduled_at: Set(Some(scheduled)),
                    outcome: Set("not_taken".into()),
                    reason: Set(Some("refused".into())),
                    note: Set(Some("Synthetic refused dose".into())),
                    resolved_by_membership_id: Set(Some(recorder.id)),
                    resolved_at: Set(Some(now)),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .insert(&journey.admin)
                .await
                .unwrap();
                let history_url = format!("{}/profile/care-history/{}", journey.origin, account.person_id);
                page.goto(&history_url, None).await.unwrap();
                page.reload(None).await.unwrap();
                let breadcrumb = page.get_by_role(AriaRole::Navigation, named("Breadcrumb"));
                expect(page.locator("main")).to_contain_text("Personal records across households").await.unwrap();
                let health = breadcrumb.get_by_role(AriaRole::Link, named("Health"));
                let destination = format!("/households/persistence-fixture/people/{}/health", account.person_id);
                expect(health.clone()).to_have_attribute("href", &destination).await.unwrap();
                expect(breadcrumb.locator("[aria-current=page]")).to_have_text("Care history").await.unwrap();
                let directory = std::path::Path::new("docs/screenshots/care-history");
                std::fs::create_dir_all(directory).unwrap();
                for (size, width) in [("desktop", 1440), ("mobile", 390)] {
                    page.set_viewport_size(Viewport { width, height: 900 }).await.unwrap();
                    for theme in ["light", "dark"] {
                        harness::device_appearance(page, theme).await;
                        health.focus().await.unwrap();
                        expect(health.clone()).to_be_focused().await.unwrap();
                        page.screenshot_to_file(
                            &directory.join(format!("breadcrumb-{size}-{theme}.png")),
                            ScreenshotOptions::builder().animations(Animations::Disabled).build(),
                        ).await.unwrap();
                    }
                }
                page.set_viewport_size(Viewport { width: 320, height: 900 }).await.unwrap();
                let overflow = page.evaluate::<Vec<String>>(r#"() => {
                    document.documentElement.style.fontSize = '200%';
                    const nav = document.querySelector('nav[aria-label="Breadcrumb"]');
                    for (const item of nav.querySelectorAll('a, [aria-current]')) {
                        item.scrollIntoView({inline: 'nearest', block: 'nearest'});
                        const box = item.getBoundingClientRect();
                        if (box.left < 0 || box.right > innerWidth || !box.height) return [item.textContent];
                    }
                    if (document.documentElement.scrollWidth <= innerWidth) return [];
                    return [...document.querySelectorAll('body *')]
                        .filter(item => item.getBoundingClientRect().right > innerWidth)
                        .map(item => item.tagName + '.' + item.className);
                }"#, None::<()>).await.unwrap();
                assert!(overflow.is_empty(), "{overflow:?}");
                health.press("Enter", None).await.unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Health overview"))).to_be_visible().await.unwrap();
                page.go_back(None).await.unwrap();
                expect(breadcrumb.clone()).to_be_visible().await.unwrap();
                household_memberships::Entity::update_many()
                    .col_expr(
                        household_memberships::Column::Status,
                        Expr::value("revoked"),
                    )
                    .col_expr(
                        household_memberships::Column::RevokedAt,
                        Expr::value(chrono::Utc::now().naive_utc()),
                    )
                    .filter(household_memberships::Column::PersonId.eq(account.person_id))
                    .exec(&journey.admin)
                    .await
                    .unwrap();
                page.reload(None).await.unwrap();
                expect(breadcrumb.locator("a")).to_have_count(0).await.unwrap();
                expect(breadcrumb).to_contain_text("Health").await.unwrap();
                page.goto(&format!("{}{destination}", journey.origin), None).await.unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Health overview")))
                    .to_have_count(0)
                    .await
                    .unwrap();
                page.goto(&format!("{}/households/choose", journey.origin), None)
                    .await
                    .unwrap();
                let directory = std::path::Path::new("docs/screenshots/personal-profile");
                std::fs::create_dir_all(directory).unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    page.screenshot_to_file(&directory.join(format!("arrival-{size}.png")), ScreenshotOptions::builder().full_page(true).build()).await.unwrap();
                }
                page.get_by_role(AriaRole::Link, named("Profile"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("[data-testid=profile-personal-info-card]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.locator("[data-profile-tab=look-and-feel]")).to_be_visible().await.unwrap();
                let tabs = page.locator("[role=tablist]");
                let selected = tabs.locator("[role=tab][aria-selected=true]");
                for (width, appearance) in [(1280, "light"), (320, "dark")] {
                    page.set_viewport_size(Viewport { width, height: 900 }).await.unwrap();
                    harness::device_appearance(page, appearance).await;
                    for (key, id) in [("ArrowRight", "look-and-feel"), ("End", "advanced"), ("ArrowLeft", "notifications"), ("Home", "profile")] {
                        selected.press(key, None).await.unwrap();
                        expect(selected.clone()).to_be_focused().await.unwrap();
                        expect(selected.clone()).to_have_attribute("aria-controls", id).await.unwrap();
                        expect(page.locator(format!("[role=tabpanel]#{id}"))).to_be_visible().await.unwrap();
                        assert!(tabs.evaluate::<bool>(include_str!("section-selection.js"), None::<()>).await.unwrap(), "visible selection and labels at {width}px");
                        if id == "look-and-feel" {
                            page.screenshot_to_file(&directory.join(format!("sections-{width}.png")), ScreenshotOptions::builder().animations(Animations::Disabled).build()).await.unwrap();
                        }
                    }
                }
                let current = page.context().unwrap();
                let welsh = current.browser().unwrap().new_context_with_options(
                    playwright_rs::protocol::BrowserContextOptions::builder()
                        .locale("cy-GB".into())
                        .viewport(Viewport { width: 320, height: 800 })
                        .build()
                ).await.unwrap();
                welsh.add_cookies(&current.cookies(None).await.unwrap()).await.unwrap();
                let translated = welsh.new_page().await.unwrap();
                translated.goto(&format!("{}/profile#look-and-feel", journey.origin), None).await.unwrap();
                expect(translated.locator("[role=tab][aria-selected=true]")).to_have_text("Golwg a theimlad").await.unwrap();
                assert!(translated.locator("[role=tablist]").evaluate::<bool>(include_str!("section-selection.js"), None::<()>).await.unwrap());
                welsh.close().await.unwrap();
                page.set_viewport_size(Viewport { width: 390, height: 844 }).await.unwrap();
                harness::device_appearance(page, "light").await;
                expect(page.locator("#use-display-name")).to_be_visible().await.unwrap();
                assert_eq!(
                    page.locator("[data-app-drawer-layout]")
                        .count()
                        .await
                        .unwrap(),
                    0
                );
                page.locator("#use-display-name").check(None).await.unwrap();
                for name in ["Synthetic account first", "Synthetic account final"] {
                    page.locator("#account-display-name").fill(name, None).await.unwrap();
                    page.locator("#profile-identity-form button[type=submit]").click(None).await.unwrap();
                    expect(page.locator("#profile-identity-form:not([data-submitting]) button[type=submit]")).to_be_focused().await.unwrap();
                    assert_eq!(page.evaluate::<String>("() => document.querySelector('#account-display-name').value", None::<()>).await.unwrap(), name);
                }
                for name in ["Synthetic clinical first", "Synthetic clinical final"] {
                    page.locator("#clinical-name").fill(name, None).await.unwrap();
                    page.locator("#profile-identity-form button[type=submit]").click(None).await.unwrap();
                    expect(page.locator("#profile-identity-form:not([data-submitting]) button[type=submit]")).to_be_focused().await.unwrap();
                    assert_eq!(page.evaluate::<String>("() => document.querySelector('#clinical-name').value", None::<()>).await.unwrap(), name);
                }
                page.locator("#use-display-name").uncheck(None).await.unwrap();
                expect(page.locator("#account-display-name")).not().to_be_visible().await.unwrap();
                page.locator("#profile-identity-form button[type=submit]").click(None).await.unwrap();
                expect(page.locator("#profile-identity-form:not([data-submitting]) button[type=submit]")).to_be_focused().await.unwrap();
                let identity = accounts::Entity::find_by_id(account.id).one(&journey.admin).await.unwrap().unwrap();
                assert_eq!(identity.name.as_deref(), Some("Synthetic clinical final"));
                page.locator("#use-display-name").check(None).await.unwrap();
                assert_eq!(page.evaluate::<String>("() => document.querySelector('#account-display-name').value", None::<()>).await.unwrap(), "Synthetic account final");
                page.locator("#use-display-name").uncheck(None).await.unwrap();
                page.locator("#profile-avatar > summary").click(None).await.unwrap();
                let bytes = base64::engine::general_purpose::STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABAQMAAAAl21bKAAAAA1BMVEX/AAAZ4gk3AAAACklEQVQI12NgAAAAAgAB4iG8MwAAAABJRU5ErkJggg==").unwrap();
                page.locator("#profile-avatar-file").set_input_files_payload(FilePayload::new("synthetic.png", "image/png", bytes), None).await.unwrap();
                page.locator("form[action='/profile/avatar'] button[type=submit]").click(None).await.unwrap();
                expect(page.locator("form[action='/profile/avatar/remove']")).to_be_visible().await.unwrap();
                assert!(page.evaluate::<bool>("async () => { const image = document.querySelector('[data-profile-avatar] img'); await image.decode(); return image.naturalWidth > 0 && new URL(image.src).pathname === '/profile/avatar'; }", None::<()>).await.unwrap());
                page.locator("form[action='/profile/avatar/remove'] button").click(None).await.unwrap();
                expect(page.locator("form[action='/profile/avatar/remove']")).to_have_count(0).await.unwrap();
                expect(page.locator("#profile-avatar > summary svg use")).to_have_attribute("href", &saved_icon).await.unwrap();
                page.locator("#profile-avatar > summary").click(None).await.unwrap();
                page.locator("[data-profile-tab=look-and-feel]").click(None).await.unwrap();
                page.locator("#profile-timezone > summary")
                    .click(None)
                    .await
                    .unwrap();
                page.evaluate::<bool>("() => { document.querySelector('#profile-timezone-select').add(new Option('Invalid/Zone', 'Invalid/Zone')); return true; }", None::<()>).await.unwrap();
                page.locator("#profile-timezone-select").select_option("Invalid/Zone", None).await.unwrap();
                page.locator("#profile-timezone-form button[type=submit]").click(None).await.unwrap();
                expect(page.locator("#profile-timezone-form [role=alert]")).to_be_visible().await.unwrap();
                expect(page.locator("#profile-timezone-form [role=alert]")).to_be_focused().await.unwrap();
                expect(page.locator("[data-profile-status]")).to_have_text("").await.unwrap();
                page.screenshot_to_file(&directory.join("invalid-timezone-mobile.png"), ScreenshotOptions::builder().full_page(true).build()).await.unwrap();
                page.locator("#profile-timezone-select")
                    .select_option("America/New_York", None)
                    .await
                    .unwrap();
                page.locator("#profile-timezone-form button[type=submit]")
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("#profile-timezone-summary"))
                    .to_contain_text("America/New_York")
                    .await
                    .unwrap();
                page.reload(None).await.unwrap();
                expect(page.locator("#profile-timezone-summary"))
                    .to_contain_text("America/New_York")
                    .await
                    .unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    for theme in ["default-light", "default-dark"] {
                        page.evaluate::<()>(
                            "theme => { document.documentElement.dataset.theme = theme; document.querySelector('.theme-controller').value = theme; }",
                            Some(&theme),
                        )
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
                        page.screenshot_to_file(
                            &directory.join(format!("profile-{size}-{theme}.png")),
                            ScreenshotOptions::builder()
                                .animations(Animations::Disabled)
                                .full_page(true)
                                .build(),
                        )
                        .await
                        .unwrap();
                    }
                }
                page.locator("[data-profile-tab=profile]").click(None).await.unwrap();
                page.get_by_role(AriaRole::Link, named("My taken-dose history"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("My taken-dose history")))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Synthetic tablets"))).to_be_visible().await.unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    assert!(!page.evaluate::<bool>("() => document.documentElement.scrollWidth > innerWidth", None::<()>).await.unwrap());
                    page.screenshot_to_file(
                        &directory.join(format!("history-{size}.png")),
                        ScreenshotOptions::builder().full_page(true).build(),
                    ).await.unwrap();
                }
                let previous = page.url();
                page.evaluate::<()>("() => history.replaceState({...history.state, testPosition: 7}, '')", None::<()>).await.unwrap();
                let care = page.get_by_role(AriaRole::Link, named("Care history"));
                care.click(None).await.unwrap();
                expect(page.get_by_role(AriaRole::Navigation, named("Breadcrumb"))).to_be_visible().await.unwrap();
                page.go_back(None).await.unwrap();
                expect(page.locator("[data-profile-tab=profile]")).to_be_visible().await.unwrap();
                assert_eq!(page.url(), previous);
                assert!(page.evaluate::<bool>("() => history.state?.testPosition === 7", None::<()>).await.unwrap());
                page.get_by_role(AriaRole::Link, named("My taken-dose history")).click(None).await.unwrap();
                care.press("Enter", None).await.unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Care history"))).to_be_visible().await.unwrap();
                let refusal = "li:has-text('Synthetic refused dose')";
                let trail = page.get_by_role(AriaRole::Navigation, named("Breadcrumb"));
                expect(trail.locator("a")).to_have_count(0).await.unwrap();
                expect(trail.locator("ol > li")).to_have_count(2).await.unwrap();
                expect(trail.locator("li:first-child")).to_contain_text("Health").await.unwrap();
                expect(trail.locator("li[aria-current=page]")).to_have_text("Care history").await.unwrap();
                expect(page.locator(refusal)).to_contain_text("Scheduled for").await.unwrap();
                expect(page.locator(refusal)).to_contain_text("Recorded at").await.unwrap();
                let directory = std::path::Path::new("docs/screenshots/care-history");
                std::fs::create_dir_all(directory).unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height }).await.unwrap();
                    assert!(!page.evaluate::<bool>("() => document.documentElement.scrollWidth > innerWidth", None::<()>).await.unwrap());
                    page.screenshot_to_file(
                        &directory.join(format!("{size}.png")),
                        ScreenshotOptions::builder().full_page(true).build(),
                    ).await.unwrap();
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn profile_zip_explains_archive_limits_before_download() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(
                    &format!(
                        "{}/profile?household=persistence-fixture#advanced",
                        journey.origin
                    ),
                    None,
                )
                .await
                .unwrap();
                page.get_by_text("Data exports", true).click(None).await.unwrap();
                let directory = std::path::Path::new("docs/screenshots/personal-profile");
                std::fs::create_dir_all(directory).unwrap();
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    let warning = page.get_by_text(concat!(env!("MEDTRACKER_WORDMARK"), " cannot restore data from this ZIP"), false);
                    expect(warning).to_be_visible().await.unwrap();
                    let archive =
                        page.get_by_role(AriaRole::Button, named("Unencrypted ZIP archive"));
                    expect(archive.clone())
                        .to_have_attribute("aria-describedby", "profile-zip-warning")
                        .await
                        .unwrap();
                    expect(archive).to_be_visible().await.unwrap();
                    page.evaluate::<()>(
                        "() => { document.querySelector('#profile-zip-warning').scrollIntoView({block: 'center', behavior: 'instant'}); }",
                        None::<()>,
                    )
                        .await
                        .unwrap();
                    page.screenshot_to_file(
                        &directory.join(format!("zip-archive-{size}.png")),
                        ScreenshotOptions::builder()
                            .full_page(false)
                            .animations(Animations::Disabled)
                            .build(),
                    )
                    .await
                    .unwrap();
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn profile_saves_refresh_shortcuts_from_the_saved_page() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                page.goto(
                    &format!("{}/profile?household=persistence-fixture", journey.origin),
                    None,
                )
                .await
                .unwrap();
                let mut budget = crate::interaction::Interaction::observe(journey).await;
                let dock = page.locator("[data-mobile-shortcuts]");
                for (setting, limit) in [("avatar", 173), ("timezone", 149), ("shortcuts", 149)] {
                    if setting == "timezone" {
                        page.locator("[data-profile-tab=look-and-feel]")
                            .click(None)
                            .await
                            .unwrap();
                    }
                    let summary = page.locator(format!("#profile-{setting} > summary"));
                    expect(summary.clone()).to_be_visible().await.unwrap();
                    summary.click(None).await.unwrap();
                    let form = match setting {
                        "avatar" => {
                            page.locator("#profile-avatar-library > summary")
                                .click(None)
                                .await
                                .unwrap();
                            let rocket =
                                page.locator("#profile-avatar-picker-form input[value=rocket]");
                            expect(rocket.clone()).to_be_visible().await.unwrap();
                            rocket.press("Space", None).await.unwrap();
                            expect(rocket).to_be_checked().await.unwrap();
                            "avatar-picker"
                        }
                        "timezone" => {
                            page.locator("#profile-timezone-select")
                                .select_option("America/New_York", None)
                                .await
                                .unwrap();
                            setting
                        }
                        _ => {
                            for (index, choice) in
                                ["profile", "inventory", "dashboard"].iter().enumerate()
                            {
                                page.locator(format!("#profile-shortcut-{}", index + 1))
                                    .select_option(*choice, None)
                                    .await
                                    .unwrap();
                            }
                            setting
                        }
                    };
                    dock.evaluate::<()>("dock => dock.replaceChildren()", None::<()>)
                        .await
                        .unwrap();
                    budget.begin();
                    page.locator(format!("#profile-{form}-form button[type=submit]"))
                        .press("Enter", None)
                        .await
                        .unwrap();
                    expect(dock.locator("a").first())
                        .to_be_visible()
                        .await
                        .unwrap();
                    match setting {
                        "avatar" => {
                            expect(page.locator("main [data-profile-avatar] svg use").first())
                                .to_have_attribute("href", "/static/person-avatars.svg#rocket")
                                .await
                                .unwrap()
                        }
                        "timezone" => expect(page.locator("#profile-timezone-summary"))
                            .to_contain_text("America/New_York")
                            .await
                            .unwrap(),
                        _ => expect(dock.locator("a").first())
                            .to_have_attribute("aria-current", "page")
                            .await
                            .unwrap(),
                    }
                    budget.assert_save(journey, setting, false, limit).await;
                }
            })
        },
    )
    .await;
}
