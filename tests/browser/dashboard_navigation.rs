use crate::{
    fixtures,
    harness::{self, Journey, named},
};
use base64::Engine as _;
use playwright_rs::{
    expect, expect_page,
    protocol::{AriaRole, FilePayload, Viewport},
};

const DESKTOP: Viewport = Viewport {
    width: 1440,
    height: 1000,
};
const MOBILE: Viewport = Viewport {
    width: 390,
    height: 844,
};

async fn dashboard(journey: &Journey) {
    let page = &journey.page;
    harness::open_care_section(page, "Dashboard").await;
    expect(page.locator("#dashboard"))
        .to_be_visible()
        .await
        .unwrap();
    expect(page.locator("body[data-navigation-ready]"))
        .to_be_visible()
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_opens_authorised_medication_tools_and_person_search() {
    harness::journey(DESKTOP, |journey| {
        Box::pin(async move {
            fixtures::seed_barcode_metadata(&journey.admin).await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            let household = format!("{}/households/persistence-fixture", journey.origin);
            for viewport in [DESKTOP, MOBILE] {
                let desktop = viewport.width == DESKTOP.width;
                page.set_viewport_size(viewport).await.unwrap();
                dashboard(journey).await;
                if desktop {
                    page.get_by_role(AriaRole::Link, named("Add Medication"))
                        .click(None)
                        .await
                        .unwrap();
                    expect_page(page)
                        .to_have_url(&format!("{household}/medications/workflow"))
                        .await
                        .unwrap();
                } else {
                    harness::open_care_section(page, "Inventory").await;
                    page.get_by_role(AriaRole::Link, named("Add medication for someone"))
                        .click(None)
                        .await
                        .unwrap();
                    expect_page(page)
                        .to_have_url(&format!(
                            "{household}/add-medication?return_to=/households/persistence-fixture/medications"
                        ))
                        .await
                        .unwrap();
                }
                expect(page.get_by_role(AriaRole::Heading, named("Choose a person")))
                    .to_be_visible()
                    .await
                    .unwrap();
                let assign = page.get_by_role(AriaRole::Link, named("Assign medication to Synthetic adult"));
                expect(assign.clone()).to_be_visible().await.unwrap();
                expect(assign)
                    .to_have_attribute("href", "/households/persistence-fixture/people/73001/treatments/assignments/new?source=workflow")
                    .await
                    .unwrap();
                expect(page.locator("main a[href*='/people/73005/']"))
                    .to_have_count(0)
                    .await
                    .unwrap();

                dashboard(journey).await;
                harness::open_care_section(page, "Medication Finder").await;
                page.get_by_label("Barcode", true)
                    .fill("1234567890123", None)
                    .await
                    .unwrap();
                page.get_by_role(AriaRole::Button, named("Find barcode"))
                    .click(None)
                    .await
                    .unwrap();
                expect(page.get_by_role(
                    AriaRole::Link,
                    named("Add stock · Synthetic tablets · Synthetic cabinet"),
                ))
                .to_be_visible()
                .await
                .unwrap();

                dashboard(journey).await;
                harness::open_care_section(page, "Medicine reviews").await;
                expect_page(page)
                    .to_have_url(&format!("{household}/medicine-reviews"))
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("No medicine reviews to show")))
                    .to_be_visible()
                    .await
                    .unwrap();

                dashboard(journey).await;
                page.locator("[data-global-search-trigger][aria-keyshortcuts]:visible")
                    .click(None)
                    .await
                    .unwrap();
                page.locator("#global_search_panel[open] #global_search_query")
                    .fill("Synthetic", None)
                    .await
                    .unwrap();
                let person = page.locator("[data-global-search-result][href$='/people/73001']");
                expect(person.clone()).to_contain_text("Synthetic adult").await.unwrap();
                expect(page.locator("[data-global-search-result][href$='/people/73005']"))
                    .to_have_count(0)
                    .await
                    .unwrap();
                person.click(None).await.unwrap();
                expect_page(page)
                    .to_have_url(&format!("{household}/people/73001"))
                    .await
                    .unwrap();
                expect(page.get_by_role(AriaRole::Heading, named("Synthetic adult")))
                    .to_be_visible()
                    .await
                    .unwrap();
            }
        })
    })
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_decodes_the_signed_in_persons_protected_avatar() {
    harness::journey(DESKTOP, |journey| {
        Box::pin(async move {
            crate::avatar_storage::ensure_owned_bucket().await;
            harness::sign_in(journey).await;
            let page = &journey.page;
            page.goto(&format!("{}/profile", journey.origin), None).await.unwrap();
            page.locator("#profile-avatar > summary").click(None).await.unwrap();
            let bytes = base64::engine::general_purpose::STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABAQMAAAAl21bKAAAAA1BMVEX/AAAZ4gk3AAAACklEQVQI12NgAAAAAgAB4iG8MwAAAABJRU5ErkJggg==").unwrap();
            page.locator("#profile-avatar-file")
                .set_input_files_payload(FilePayload::new("synthetic.png", "image/png", bytes), None)
                .await
                .unwrap();
            page.locator("#profile-avatar-upload-form button[type=submit]").click(None).await.unwrap();
            expect(page.locator("main [data-profile-avatar] img").first())
                .to_be_visible()
                .await
                .unwrap();
            for viewport in [DESKTOP, MOBILE] {
                page.set_viewport_size(viewport).await.unwrap();
                dashboard(journey).await;
                page.locator("[data-dashboard-selector] summary").click(None).await.unwrap();
                let photo = page.locator("[data-person-id='73001'] img");
                expect(photo.clone()).to_be_visible().await.unwrap();
                expect(photo.clone())
                    .to_have_attribute("src", "/households/persistence-fixture/people/73001/avatar")
                    .await
                    .unwrap();
                assert!(photo.evaluate::<bool>("async image => { await image.decode(); return image.naturalWidth > 0; }", None::<()>).await.unwrap());
                expect(page.locator("[data-person-id='73005']")).to_have_count(0).await.unwrap();
                page.locator("[data-dashboard-selector] summary").click(None).await.unwrap();
            }
        })
    })
    .await;
}
