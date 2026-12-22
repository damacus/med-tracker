use crate::harness::{self, named};
use playwright_rs::expect;
use playwright_rs::protocol::{Animations, AriaRole, Page, ScreenshotOptions, Viewport};
use sea_orm::ConnectionTrait;
use sea_orm::{ActiveModelTrait, Set};

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn platform_administrator_can_open_first_owner_invitation() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                use med_tracker::models::_entities::{
                    accounts, app_settings, household_memberships, households,
                };
                use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder};
                let now = chrono::Utc::now().naive_utc();
                let mut registration = app_settings::Entity::find()
                    .order_by_asc(app_settings::Column::Id)
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .map_or_else(
                        || app_settings::ActiveModel {
                            created_at: Set(now),
                            ..Default::default()
                        },
                        Into::into,
                    );
                registration.invite_only = Set(true);
                registration.updated_at = Set(now);
                registration.save(&journey.admin).await.unwrap();

                harness::sign_in(journey).await;
                let page = &journey.page;
                let invite_path = format!("{}/administration/users/invite-owner", journey.origin);
                let response = page.goto(&invite_path, None).await.unwrap().unwrap();
                assert_eq!(response.status(), 403);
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
                page.goto(&format!("{}/administration/users", journey.origin), None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Link, named("Invite new household owner"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Textbox, named("Household name")))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Textbox, named("Owner email")))
                    .to_be_visible()
                    .await
                    .unwrap();
                for (width, appearance) in [
                    (390, "light"),
                    (390, "dark"),
                    (1440, "light"),
                    (1440, "dark"),
                ] {
                    page.set_viewport_size(Viewport { width, height: 844 })
                        .await
                        .unwrap();
                    harness::device_appearance(page, appearance).await;
                    harness::capture(page, &format!("invite-owner-{width}-{appearance}")).await;
                }
                page.set_viewport_size(Viewport {
                    width: 390,
                    height: 844,
                })
                .await
                .unwrap();
                page.get_by_label("Household name", true)
                    .fill("Test household", None)
                    .await
                    .unwrap();
                page.get_by_label("Owner email", true)
                    .fill("first-owner@example.test", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Continue to confirmation"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("[role=alert]"))
                    .to_be_visible()
                    .await
                    .unwrap();

                page.goto(&format!("{}/account/security/totp", journey.origin), None)
                    .await
                    .unwrap();
                page.get_by_label("Current password", true)
                    .fill("password", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Continue"))
                    .click(None)
                    .await
                    .unwrap();
                let secret = page
                    .get_by_label("Setup key", true)
                    .input_value(None)
                    .await
                    .unwrap();
                let secret = String::from_utf8(
                    base32::decode(base32::Alphabet::Rfc4648 { padding: false }, &secret).unwrap(),
                )
                .unwrap();
                let authenticator = better_auth::plugins::TwoFactorPlugin::new();
                page.get_by_label("Authentication code", true)
                    .fill(&authenticator.generate_totp(&secret).unwrap(), None)
                    .await
                    .unwrap();
                page.get_by_label("I have saved my backup codes", true)
                    .check(None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Enable authenticator app"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("#security form[action^='/account/security/totp/disable']"))
                    .to_be_visible()
                    .await
                    .unwrap();

                for notice in [
                    "Household invitation queued.",
                    "An invitation already exists for this household and email address.",
                ] {
                    page.goto(&invite_path, None).await.unwrap();
                    page.get_by_label("Household name", true)
                        .fill("Test household", None)
                        .await
                        .unwrap();
                    page.get_by_label("Owner email", true)
                        .fill("first-owner@example.test", None)
                        .await
                        .unwrap();
                    page.get_by_role(AriaRole::Button, named("Continue to confirmation"))
                        .click(None)
                        .await
                        .unwrap();
                    page.get_by_label("Current password", true)
                        .fill("password", None)
                        .await
                        .unwrap();
                    page.get_by_label("Authentication code", true)
                        .fill(&authenticator.generate_totp(&secret).unwrap(), None)
                        .await
                        .unwrap();
                    page.get_by_role(AriaRole::Button, named("Confirm new household invitation"))
                        .click(None)
                        .await
                        .unwrap();
                    expect(page.locator("main").get_by_role(AriaRole::Status, None))
                        .to_contain_text(notice)
                        .await
                        .unwrap();
                }

                let homes = households::Entity::find()
                    .filter(households::Column::Name.eq("Test household"));
                assert_eq!(homes.clone().count(&journey.admin).await.unwrap(), 1);
                let home = homes.one(&journey.admin).await.unwrap().unwrap();
                let owners = household_memberships::Entity::find()
                    .filter(household_memberships::Column::HouseholdId.eq(home.id))
                    .filter(household_memberships::Column::Role.eq("owner"));
                assert_eq!(owners.clone().count(&journey.admin).await.unwrap(), 0);
                let link = super::native_auth_forms::mail_link(
                    journey,
                    concat!(env!("MEDTRACKER_WORDMARK"), " household owner invitation"),
                    "first-owner@example.test",
                )
                .await;
                page.goto(&format!("{}/account/security", journey.origin), None)
                    .await
                    .unwrap();
                page.locator("#security form[action='/logout'] button")
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Welcome back")))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.goto(&format!("{}/create-account", journey.origin), None)
                    .await
                    .unwrap();
                expect(page.locator("#signup-password"))
                    .to_have_count(0)
                    .await
                    .unwrap();
                super::native_auth_forms::visit_mail(page, &journey.origin, &link).await;
                expect(page.get_by_label("Email", true))
                    .to_have_value("first-owner@example.test")
                    .await
                    .unwrap();
                page.get_by_label("Name", true)
                    .fill("First Owner", None)
                    .await
                    .unwrap();
                page.get_by_label("Date of birth", true)
                    .fill("1990-01-01", None)
                    .await
                    .unwrap();
                page.locator("#signup-password")
                    .fill("Example-First-Owner-Password-42", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Create Account"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Verify Account")))
                    .to_be_visible()
                    .await
                    .unwrap();
                let recipient = accounts::Entity::find()
                    .filter(accounts::Column::Email.eq("first-owner@example.test"))
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                let memberships = household_memberships::Entity::find()
                    .filter(household_memberships::Column::HouseholdId.eq(home.id))
                    .all(&journey.admin)
                    .await
                    .unwrap();
                assert_eq!(memberships.len(), 1);
                assert_eq!(memberships[0].person_id, recipient.person_id);
                assert_eq!(memberships[0].role, "owner");
                let replay_url = format!(
                    "{}{}?{}",
                    journey.origin,
                    link.path(),
                    link.query().unwrap()
                );
                let replay = page.goto(&replay_url, None).await.unwrap().unwrap();
                assert_eq!(replay.status(), 404);
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn administration_tabs_system_controls_and_read_recovery() {
    harness::journey(Viewport { width: 1440, height: 1000 }, |journey| Box::pin(async move {
        let now = chrono::Utc::now().naive_utc();
        med_tracker::models::_entities::platform_admins::ActiveModel {
            account_id: Set(71001), status: Set("active".into()), created_at: Set(now), updated_at: Set(now), ..Default::default()
        }.insert(&journey.admin).await.unwrap();
        harness::sign_in(journey).await;
        let page = &journey.page;
        page.goto(&format!("{}/households/persistence-fixture/admin", journey.origin), None).await.unwrap();
        expect(page.locator("main[data-admin-ready]")).to_be_visible().await.unwrap();
        page.evaluate::<bool>("() => { window.adminDocument = document; window.realFetch = fetch; window.failAdminRead = true; window.fetch = (...args) => window.failAdminRead ? Promise.reject(Error('offline')) : window.realFetch(...args); return true; }", None::<()>).await.unwrap();
        page.locator(".admin-navigation a[href='/administration/settings']").click(None).await.unwrap();
        expect(page.get_by_role(AriaRole::Button, named("Retry"))).to_be_visible().await.unwrap();
        expect(page.locator(".admin-overview")).to_be_visible().await.unwrap();
        page.evaluate::<bool>("() => { window.failAdminRead = false; return true; }", None::<()>).await.unwrap();
        page.get_by_role(AriaRole::Button, named("Retry")).click(None).await.unwrap();
        expect(page.locator("[data-lookup-priority]")).to_be_visible().await.unwrap();
        assert!(page.evaluate::<bool>("() => window.adminDocument === document && document.querySelector('[data-lookup-priority]').children.length === 5", None::<()>).await.unwrap());
        page.locator(".admin-navigation a[href='/administration/nhs-dmd']").click(None).await.unwrap();
        expect(page.locator(".admin-navigation a[aria-current=page]")).to_contain_text("NHS dm+d").await.unwrap();
        page.locator(".admin-navigation a[href='/administration/settings']").click(None).await.unwrap();
        expect(page.locator("[data-lookup-priority]")).to_be_visible().await.unwrap();
        page.get_by_role(AriaRole::Button, named("Move Curated medicines up")).click(None).await.unwrap();
        expect(page.locator("#medicine-lookup-source-priority")).to_have_value("imported_catalog,local_nhs_dmd,curated_catalog,cached_open_products_facts,open_food_facts").await.unwrap();
        page.locator(".admin-navigation a[href='/administration/support']").click(None).await.unwrap();
        expect(page.locator(".admin-navigation a[aria-current=page]")).to_contain_text("Support access").await.unwrap();
        assert!(page.evaluate::<bool>("() => window.adminDocument === document", None::<()>).await.unwrap());
        let navigation = page.locator("nav[aria-label='Administration sections']");
        assert_eq!(navigation.get_by_role(AriaRole::Link, None).count().await.unwrap(), 8);
        for (width, appearance) in [(1440, "light"), (768, "dark"), (320, "dark")] {
            page.set_viewport_size(Viewport { width, height: 900 }).await.unwrap();
            harness::device_appearance(page, appearance).await;
            assert!(navigation.evaluate::<bool>(include_str!("section-selection.js"), None::<()>).await.unwrap(), "all route links must fit at {width}px");
            capture(page, &format!("sections-{width}")).await;
        }
        navigation.get_by_role(AriaRole::Link, named("NHS dm+d")).press("Enter", None).await.unwrap();
        let current = navigation.locator("a[aria-current=page]");
        expect(current.clone()).to_have_text("NHS dm+d").await.unwrap();
        expect(current.clone()).to_be_focused().await.unwrap();
        page.reload(None).await.unwrap();
        expect(current).to_have_attribute("href", "/administration/nhs-dmd").await.unwrap();
        capture(page, "mobile-dmd-selected").await;
    })).await;
}

async fn administration_module_requests(page: &Page) -> Vec<(String, u64)> {
    page.evaluate(
        r#"() => performance.getEntriesByType('resource')
            .map(entry => [new URL(entry.name).pathname, entry.decodedBodySize])
            .filter(([path]) => /^\/(static|assets\/[^/]+)\/js\/(administration|audit-detail|bulk-member-selection|lookup-priority|nhs-dmd)\.js$/.test(path))
            .sort()"#,
        None::<()>,
    )
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn administration_modules_only_load_on_administration_pages() {
    harness::journey(
        Viewport { width: 390, height: 844 },
        |journey| Box::pin(async move {
            let page = &journey.page;
            page.goto(&format!("{}/login", journey.origin), None).await.unwrap();
            expect(page.locator("form[action='/login']")).to_be_visible().await.unwrap();
            let login = administration_module_requests(page).await;
            harness::sign_in(journey).await;
            let medications = administration_module_requests(page).await;
            page.goto(&format!("{}/households/persistence-fixture/admin", journey.origin), None).await.unwrap();
            expect(page.locator("main[data-admin-ready]")).to_be_visible().await.unwrap();
            let administration = administration_module_requests(page).await;
            println!("Administration JavaScript requests and decoded bytes: login {login:?}, medications {medications:?}, administration {administration:?}");
            assert!(login.is_empty());
            assert!(medications.is_empty());
            assert_eq!(administration.len(), 5);
            assert!(administration.iter().all(|(path, bytes)| path.starts_with("/assets/") && *bytes > 0));
        }),
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn administration_tabs_retain_document_and_history() {
    harness::journey(Viewport { width: 390, height: 844 }, |journey| Box::pin(async move {
        harness::sign_in(journey).await;
        let page = &journey.page;
        page.goto(&format!("{}/households/persistence-fixture/admin", journey.origin), None).await.unwrap();
        expect(page.locator("main[data-admin-ready]")).to_be_visible().await.unwrap();
        page.evaluate::<bool>("() => { window.adminDocument = document; window.adminSidebar = document.querySelector('.app-sidebar'); return true; }", None::<()>).await.unwrap();
        let navigation = page.locator("nav[aria-label='Administration sections']");
        navigation.get_by_role(AriaRole::Link, named("Users")).press("Enter", None).await.unwrap();
        expect(page.locator("#member-search")).to_be_visible().await.unwrap();
        assert!(page.evaluate::<bool>("() => window.adminDocument === document && window.adminSidebar === document.querySelector('.app-sidebar')", None::<()>).await.unwrap());
        expect(navigation.locator("a[aria-current=page]")).to_have_text("Users").await.unwrap();
        expect(navigation.locator("a[aria-current=page]")).to_be_focused().await.unwrap();
        navigation.locator("a[href*='/admin/audit_logs']").click(None).await.unwrap();
        expect(page.locator("#audit-filter-form")).to_be_visible().await.unwrap();
        page.route("**/admin/users", |route| async move { route.abort(None).await }).await.unwrap();
        page.evaluate::<bool>("() => { history.back(); return true; }", None::<()>).await.unwrap();
        let retry = page.get_by_role(AriaRole::Button, named("Retry"));
        expect(retry.clone()).to_be_visible().await.unwrap();
        expect(page.locator("#audit-filter-form")).to_be_visible().await.unwrap();
        assert!(page.evaluate::<bool>("() => location.pathname.endsWith('/admin/users')", None::<()>).await.unwrap());
        page.unroute("**/admin/users").await.unwrap();
        retry.click(None).await.unwrap();
        expect(page.locator("#member-search")).to_be_visible().await.unwrap();
        assert!(page.evaluate::<bool>("() => window.adminDocument === document", None::<()>).await.unwrap());
        page.route("**/admin/audit_logs", |route| async move { route.abort(None).await }).await.unwrap();
        page.evaluate::<bool>("() => { history.forward(); return true; }", None::<()>).await.unwrap();
        expect(retry.clone()).to_be_visible().await.unwrap();
        expect(page.locator("#member-search")).to_be_visible().await.unwrap();
        assert!(page.evaluate::<bool>("() => location.pathname.endsWith('/admin/audit_logs')", None::<()>).await.unwrap());
        page.unroute("**/admin/audit_logs").await.unwrap();
        retry.click(None).await.unwrap();
        expect(page.locator("#audit-filter-form")).to_be_visible().await.unwrap();
        assert!(page.evaluate::<bool>("() => window.adminDocument === document", None::<()>).await.unwrap());
        capture(page, "tabs-no-reload-mobile").await;
        page.set_viewport_size(Viewport { width: 1440, height: 1000 }).await.unwrap();
        capture(page, "tabs-no-reload-desktop").await;
        page.set_viewport_size(Viewport { width: 320, height: 800 }).await.unwrap();
        page.goto(&format!("{}/households/persistence-fixture/admin?lang=es", journey.origin), None).await.unwrap();
        expect(navigation.get_by_role(AriaRole::Link, named("Relaciones de cuidado"))).to_be_visible().await.unwrap();
        assert!(navigation.evaluate::<bool>(include_str!("section-selection.js"), None::<()>).await.unwrap());
        capture(page, "sections-spanish-mobile").await;
    })).await;
}

async fn capture(page: &Page, name: &str) {
    if page.locator("body.app-household").count().await.unwrap() > 0 {
        expect(page.locator("body[data-navigation-ready]"))
            .to_be_visible()
            .await
            .unwrap();
    }
    let overflowing = page.evaluate::<serde_json::Value>("() => [...document.querySelectorAll('body *')].filter(e => e.getBoundingClientRect().right > innerWidth).map(e => ({tag:e.tagName,classes:e.className,text:e.textContent.slice(0,80),right:e.getBoundingClientRect().right}))",None::<()>).await.unwrap();
    assert!(
        !page
            .evaluate::<bool>(
                "() => document.documentElement.scrollWidth > innerWidth",
                None::<()>
            )
            .await
            .unwrap(),
        "overflow: {name}: {overflowing}"
    );
    assert!(page.evaluate::<bool>("() => { const ids = [...document.querySelectorAll('[id]')].map(e=>e.id); return ids.length === new Set(ids).size; }", None::<()>).await.unwrap(), "duplicate ids: {name}");
    let directory = std::path::Path::new("docs/screenshots/shared-layout");
    std::fs::create_dir_all(directory).unwrap();
    page.screenshot_to_file(
        &directory.join(format!("admin-{name}.png")),
        ScreenshotOptions::builder()
            .animations(Animations::Disabled)
            .full_page(
                name.starts_with("overview")
                    || name.contains("error")
                    || name.starts_with("platform-settings"),
            )
            .build(),
    )
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn administration_polish_overview_and_forms() {
    harness::journey(Viewport {width:1440,height:1000}, |journey| Box::pin(async move {
        let page=&journey.page;
        journey.admin.execute_unprepared("INSERT INTO household_invitations(id,household_id,email,membership_role,token_digest,invited_by_membership_id,expires_at,created_at,updated_at) VALUES(87801,72001,'synthetic-expired@example.test','member','polish-expired',74001,now()-interval '1 day',now(),now()); INSERT INTO security_audit_events(household_id,actor_account_id,actor_membership_id,event_type,metadata,audit_context,created_at,updated_at) VALUES(72001,71001,74001,'household_membership.role_updated','{\"secret\":\"private clinical sentinel\"}','{}',now(),now())").await.unwrap();
        harness::sign_in(journey).await;
        page.goto(&format!("{}/households/persistence-fixture/admin",journey.origin),None).await.unwrap();
        expect(page.locator("#expired-invitations")).to_contain_text("Expired invitations").await.unwrap();
        expect(page.locator("summary[aria-label^='Rename household:']")).to_be_visible().await.unwrap();
        assert!(!page.locator("main").text_content().await.unwrap().unwrap().contains("private clinical sentinel"));
        expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
        harness::device_appearance(page, "dark").await;
        assert!(page.locator("html").get_attribute("data-theme").await.unwrap().unwrap().ends_with("-dark"));
        capture(page,"overview-dark-desktop").await;
        harness::device_appearance(page, "light").await;
        page.locator("#expired-invitations a").click(None).await.unwrap();
        expect(page.locator("#invitation-form")).to_be_visible().await.unwrap();
        page.get_by_label("Email",true).fill("synthetic-invite@example.test",None).await.unwrap();
        page.get_by_role(AriaRole::Button,named("Send invitation")).click(None).await.unwrap();
        expect(page.locator("main")).to_contain_text("Invitation email queued for delivery.").await.unwrap();
        for (path,label) in [("","overview"),("/users","members"),("/users/invitations","invitations"),("/users/74001/edit","role"),("/carer_relationships/new","care-form"),("/carer_relationships","care")] {
            page.goto(&format!("{}/households/persistence-fixture/admin{path}",journey.origin),None).await.unwrap();
            expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
            if label == "overview" { assert_eq!(page.locator("#recent-activity-heading, .admin-activity").count().await.unwrap(), 0); }
            for width in [1440,390,320] {
                page.set_viewport_size(Viewport {width,height:if width==1440 {1000}else{844}}).await.unwrap();
                capture(page,&format!("{label}-{width}")).await;
            }
            if label == "invitations" {
                let trigger = page.locator("button[data-dialog-open='cancel-invitation-87801']");
                trigger.click(None).await.unwrap();
                expect(page.locator("dialog[open]")).to_be_visible().await.unwrap();
                capture(page,"invitation-dialog-320").await;
                page.keyboard().press("Escape",None).await.unwrap();
                expect(trigger).to_be_focused().await.unwrap();
            }
        }
        expect(page.locator("main[data-admin-ready]")).to_be_visible().await.unwrap();
        page.evaluate::<bool>("() => { window.auditDocument = document; return true; }", None::<()>).await.unwrap();
        page.locator(".admin-navigation a[href$='/admin/audit_logs']").click(None).await.unwrap();
        expect(page.locator("#audit-filter-form")).to_be_visible().await.unwrap();
        assert!(page.evaluate::<bool>("() => window.auditDocument === document", None::<()>).await.unwrap());
        for width in [1440,390,320] {
            page.set_viewport_size(Viewport {width,height:if width==1440 {1000}else{844}}).await.unwrap();
            capture(page,&format!("audit-{width}")).await;
        }
        page.set_viewport_size(Viewport { width: 1440, height: 1000 }).await.unwrap();
        let detail = page.locator("main table tbody tr:first-child a");
        detail.click(None).await.unwrap();
        expect(page.locator("dialog[open]")).to_be_visible().await.unwrap();
        assert!(!page.evaluate::<bool>("() => [...document.querySelectorAll('dialog[open] dt')].some(term => term.textContent.trim() === 'Event type')", None::<()>).await.unwrap());
        assert!(!page.evaluate::<bool>("() => [...document.querySelectorAll('dialog[open] dt')].some(term => ['When (UTC)', 'Actor'].includes(term.textContent.trim()))", None::<()>).await.unwrap());
        assert!(page.url().ends_with("/admin/audit_logs"));
        for width in [1440,390,320] {
            page.set_viewport_size(Viewport {width,height:if width==1440 {1000}else{844}}).await.unwrap();
            capture(page,&format!("audit-detail-{width}")).await;
        }
        page.set_viewport_size(Viewport { width: 1440, height: 1000 }).await.unwrap();
        page.keyboard().press("Escape", None).await.unwrap();
        expect(detail).to_be_focused().await.unwrap();
        page.goto(&format!("{}/households/persistence-fixture/admin",journey.origin),None).await.unwrap();
        page.locator("summary[aria-label^='Rename household:']").click(None).await.unwrap();
        page.get_by_label("Household name",true).fill("   ",None).await.unwrap();
        page.get_by_role(AriaRole::Button,named("Save household")).click(None).await.unwrap();
        expect(page.locator("[role=alert]")).to_be_visible().await.unwrap();
        capture(page,"settings-error-320").await;
        page.get_by_label("Household name",true).fill("Synthetic renamed household",None).await.unwrap();
        page.get_by_role(AriaRole::Button,named("Save household")).click(None).await.unwrap();
        expect(page.get_by_role(AriaRole::Heading, named("Synthetic renamed household"))).to_be_visible().await.unwrap();
        page.goto(&format!("{}/households/persistence-fixture/admin/audit_logs?event_type=nonexistent",journey.origin),None).await.unwrap();
        expect(page.locator("body[data-navigation-ready]")).to_be_visible().await.unwrap();
        expect(page.locator("[aria-label='Audit events'] li")).to_contain_text("No events match these filters.").await.unwrap();
        page.evaluate::<bool>("() => { document.querySelector('[aria-label=\"Audit events\"] li').scrollIntoView({block:'center'}); return true; }",None::<()>).await.unwrap();
        capture(page,"audit-empty-320").await;
    })).await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn administration_polish_platform_frames() {
    harness::journey(Viewport {width:1440,height:1000}, |journey| Box::pin(async move {
        let page=&journey.page;
        harness::sign_in(journey).await;
        journey.admin.execute_unprepared("INSERT INTO platform_admins(account_id,status,created_at,updated_at) VALUES(71001,'active',now(),now())").await.unwrap();
        for (path,label) in [("users","platform-users"),("settings","platform-settings"),("support","platform-support"),("owner-recovery","platform-recovery")] {
            page.goto(&format!("{}/administration/{path}",journey.origin),None).await.unwrap();
            expect(page.locator(".platform-page")).to_be_visible().await.unwrap();
            expect(page.locator(".admin-navigation")).to_be_visible().await.unwrap();
            for width in [1440,390,320] {
                page.set_viewport_size(Viewport {width,height:if width==1440 {1000}else{844}}).await.unwrap();
                capture(page,&format!("{label}-{width}")).await;
            }
            if path == "settings" {
                page.set_viewport_size(Viewport {width:1440,height:1000}).await.unwrap();
                assert_eq!(page.locator("[data-source]").count().await.unwrap(), 5);
                expect(page.locator("[data-source='open_food_facts']")).to_contain_text("Open Food Facts").await.unwrap();
                page.get_by_role(AriaRole::Button, named("Move Curated medicines up")).click(None).await.unwrap();
                expect(page.locator("#medicine-lookup-source-priority")).to_have_value("imported_catalog,local_nhs_dmd,curated_catalog,cached_open_products_facts,open_food_facts").await.unwrap();
                page.get_by_role(AriaRole::Button, named("Reorder Curated medicines")).focus().await.unwrap();
                page.keyboard().press("ArrowUp", None).await.unwrap();
                expect(page.locator("#medicine-lookup-source-priority")).to_have_value("imported_catalog,curated_catalog,local_nhs_dmd,cached_open_products_facts,open_food_facts").await.unwrap();
                page.locator("[data-source='curated_catalog'] .lookup-drag-handle").drag_to(&page.locator("[data-source='imported_catalog'] .lookup-drag-handle"), None).await.unwrap();
                expect(page.locator("#medicine-lookup-source-priority")).to_have_value("curated_catalog,imported_catalog,local_nhs_dmd,cached_open_products_facts,open_food_facts").await.unwrap();
            }
        }
    })).await;
}
