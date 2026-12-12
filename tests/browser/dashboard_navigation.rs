use crate::{fixtures, harness, harness::named, review_prompt_editing};
use base64::Engine as _;
use playwright_rs::{
    expect, expect_page,
    protocol::{AriaRole, FilePayload, Page, Viewport},
};

const HOUSEHOLD: &str = "/households/persistence-fixture";

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn dashboard_navigation_reaches_authorised_results() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                review_prompt_editing::seed_review_pair(journey).await;
                fixtures::seed_barcode_metadata(&journey.admin).await;
                crate::polish_followups::prepare_avatar_storage().await;
                harness::sign_in(journey).await;

                let page = &journey.page;
                let origin = &journey.origin;
                upload_avatar(page, origin).await;
                let dashboard = format!("{origin}{HOUSEHOLD}/dashboard");
                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();

                    page.goto(&dashboard, None).await.unwrap();
                    check_launcher(page, origin, size).await;
                    page.goto(&dashboard, None).await.unwrap();
                    check_finder(page, size).await;
                    page.goto(&dashboard, None).await.unwrap();
                    check_reviews(page, size).await;
                    page.goto(&dashboard, None).await.unwrap();
                    check_search(page, origin, size).await;
                    page.goto(&dashboard, None).await.unwrap();
                    check_avatar(page, size).await;
                }
            })
        },
    )
    .await;
}

async fn check_launcher(page: &Page, origin: &str, size: &str) {
    let action = if size == "desktop" {
        "Add Medication"
    } else {
        harness::open_care_section(page, "Inventory").await;
        "Add medication for someone"
    };
    page.get_by_role(AriaRole::Link, named(action))
        .click(None)
        .await
        .unwrap();
    expect(page.get_by_role(AriaRole::Heading, named("Choose a person")))
        .to_be_visible()
        .await
        .unwrap();
    harness::capture(page, &format!("dashboard-navigation-launcher-{size}")).await;
    page.get_by_role(
        AriaRole::Link,
        named("Assign medication to Synthetic adult"),
    )
    .click(None)
    .await
    .unwrap();
    expect_page(page)
        .to_have_url(&format!(
            "{origin}{HOUSEHOLD}/people/73001/treatments/assignments/new?source=workflow"
        ))
        .await
        .unwrap();
    expect(page.locator("main form[action$='/people/73001/treatments/assignments']"))
        .to_contain_text("Medication and dose")
        .await
        .unwrap();
}

async fn check_finder(page: &Page, size: &str) {
    harness::open_care_section(page, "Medicine Finder").await;
    page.get_by_label("Barcode", true)
        .fill("1234567890123", None)
        .await
        .unwrap();
    page.get_by_role(AriaRole::Button, named("Find barcode"))
        .click(None)
        .await
        .unwrap();
    let results = page.locator("[data-lookup-results]");
    expect(results.clone())
        .to_contain_text("Aspirin tablets")
        .await
        .unwrap();
    let stock = results.locator("a[href$='/medications/80001?refill=true']");
    expect(stock.clone()).to_be_visible().await.unwrap();
    harness::capture(page, &format!("dashboard-navigation-finder-{size}")).await;
    stock.click(None).await.unwrap();
    expect(page.locator("#refill-inventory-dialog:modal #refill-medication"))
        .to_have_text("Aspirin tablets")
        .await
        .unwrap();
}

async fn check_reviews(page: &Page, size: &str) {
    harness::open_care_section(page, "Medicine reviews").await;
    let prompt = page.locator("[data-review-prompt-id]");
    for medicine in ["Aspirin tablets", "Warfarin tablets"] {
        expect(prompt.clone())
            .to_contain_text(medicine)
            .await
            .unwrap();
    }
    prompt.locator("summary").click(None).await.unwrap();
    expect(prompt.get_by_text("Synthetic aspirin and warfarin review evidence.", true))
        .to_be_visible()
        .await
        .unwrap();
    harness::capture(page, &format!("dashboard-navigation-reviews-{size}")).await;
}

async fn check_search(page: &Page, origin: &str, size: &str) {
    page.locator("[data-global-search-trigger]:visible")
        .click(None)
        .await
        .unwrap();
    page.locator("#global_search_query")
        .fill("Aspirin", None)
        .await
        .unwrap();
    let result = page.locator("[data-global-search-result][href$='/medications/80001']");
    expect(result.clone())
        .to_contain_text("Aspirin tablets")
        .await
        .unwrap();
    harness::capture(page, &format!("dashboard-navigation-search-{size}")).await;
    result.click(None).await.unwrap();
    expect_page(page)
        .to_have_url(&format!("{origin}{HOUSEHOLD}/medications/80001"))
        .await
        .unwrap();
    expect(page.get_by_role(AriaRole::Heading, named("Aspirin tablets")))
        .to_be_visible()
        .await
        .unwrap();
}

async fn upload_avatar(page: &Page, origin: &str) {
    page.goto(&format!("{origin}/profile"), None).await.unwrap();
    page.locator("#profile-avatar > summary")
        .click(None)
        .await
        .unwrap();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABAQMAAAAl21bKAAAAA1BMVEX/AAAZ4gk3AAAACklEQVQI12NgAAAAAgAB4iG8MwAAAABJRU5ErkJggg==")
        .unwrap();
    page.locator("#profile-avatar-file")
        .set_input_files_payload(FilePayload::new("synthetic.png", "image/png", bytes), None)
        .await
        .unwrap();
    page.locator("#profile-avatar form[action^='/profile/avatar'] button[type=submit]")
        .click(None)
        .await
        .unwrap();
    expect(page.locator("#profile-avatar form[action^='/profile/avatar/remove']"))
        .to_be_visible()
        .await
        .unwrap();
}

async fn check_avatar(page: &Page, size: &str) {
    let selector = page.locator("[data-testid='dashboard-person-selector-summary']");
    selector.click(None).await.unwrap();
    page.locator("[data-person-id='73001']")
        .click(None)
        .await
        .unwrap();
    expect(selector.clone())
        .to_contain_text("Synthetic adult")
        .await
        .unwrap();
    let image = selector.locator("img");
    expect(image.clone())
        .to_have_attribute("src", &format!("{HOUSEHOLD}/people/73001/avatar"))
        .await
        .unwrap();
    let authorised: bool = image
        .evaluate(
            r#"async image => {
                await image.decode();
                const response = await fetch(image.src, { cache: 'no-store' });
                const anonymous = await fetch(image.src, { credentials: 'omit', cache: 'no-store' });
                return image.naturalWidth > 0 && response.status === 200 &&
                    response.headers.get('content-type') === 'image/png' &&
                    response.headers.get('cache-control') === 'no-store' &&
                    anonymous.redirected && new URL(anonymous.url).pathname === '/login';
            }"#,
            None::<()>,
        )
        .await
        .unwrap();
    assert!(authorised, "dashboard avatar authorisation at {size}");
    harness::capture(page, &format!("dashboard-navigation-avatar-{size}")).await;
}
