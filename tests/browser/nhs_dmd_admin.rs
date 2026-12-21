use crate::harness;
use med_tracker::models::_entities::{nhs_dmd_imports, platform_admins};
use playwright_rs::expect;
use playwright_rs::protocol::FilePayload;
use playwright_rs::protocol::{Animations, Page, ScreenshotOptions, Viewport};
use sea_orm::{ActiveModelTrait, EntityTrait, IntoActiveModel, Set};

async fn capture(page: &Page, name: &str) {
    if name.ends_with("mobile") || name.contains("-mobile-") {
        let height = page
            .evaluate::<u32>("() => document.documentElement.scrollHeight", None::<()>)
            .await
            .unwrap();
        page.set_viewport_size(Viewport { width: 390, height })
            .await
            .unwrap();
    }
    let directory = std::path::Path::new("docs/screenshots/browser-journeys");
    std::fs::create_dir_all(directory).unwrap();
    page.screenshot_to_file(
        &directory.join(format!("{name}.png")),
        ScreenshotOptions::builder()
            .animations(Animations::Disabled)
            .full_page(true)
            .build(),
    )
    .await
    .unwrap();
}

async fn enable_imports(journey: &harness::Journey) {
    let now = chrono::Utc::now().naive_utc();
    platform_admins::ActiveModel {
        account_id: Set(71001),
        status: Set("active".into()),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&journey.admin)
    .await
    .unwrap();
    harness::sign_in(journey).await;
}

fn release(status: i32) -> nhs_dmd_imports::ActiveModel {
    let now = chrono::Utc::now().naive_utc();
    nhs_dmd_imports::ActiveModel {
        uploaded_filename: Set("nhsbsa_dmd_weekly_release.zip".into()),
        status: Set(status),
        created_at: Set(now),
        updated_at: Set(now),
        log: Set(Some(
            "Extracting release archive\nCounting release records\n".into(),
        )),
        total_records: Set(10000),
        processed_records: Set(6500),
        imported_count: Set(6500),
        created_count: Set(142),
        updated_count: Set(386),
        unchanged_count: Set(5972),
        skipped_count: Set(0),
        skipped_expired_count: Set(0),
        skipped_invalid_count: Set(0),
        skipped_missing_name_count: Set(0),
        ..Default::default()
    }
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn nhs_dmd_failed_import_shows_trace_reference() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                let page = &journey.page;
                enable_imports(journey).await;
                let mut failed = release(5);
                failed.error_message = Set(Some(
                    "The import stopped making progress. Upload the release again.".into(),
                ));
                failed.trace_id = Set(Some("0123456789abcdef0123456789abcdef".into()));
                failed.insert(&journey.admin).await.unwrap();
                page.goto(&format!("{}/administration/nhs-dmd", journey.origin), None)
                    .await
                    .unwrap();
                expect(page.get_by_role(
                    playwright_rs::protocol::AriaRole::Navigation,
                    harness::named("Administration sections"),
                ))
                .to_be_visible()
                .await
                .unwrap();
                let alert = page.locator(".dmd-history details .alert-error");
                expect(alert.clone())
                    .to_contain_text("The import stopped making progress.")
                    .await
                    .unwrap();
                expect(alert.clone())
                    .to_contain_text("Reference:")
                    .await
                    .unwrap();
                expect(alert)
                    .to_contain_text("0123456789abcdef0123456789abcdef")
                    .await
                    .unwrap();
                expect(page.locator(".dmd-history details[open] summary"))
                    .to_contain_text("release.zip")
                    .await
                    .unwrap();
                expect(page.locator(".dmd-history details[open]"))
                    .to_contain_text("Final log")
                    .await
                    .unwrap();
                capture(page, "nhs-dmd-failed-reference-desktop").await;
                assert!(
                    page.locator(".app-sidebar-brand-text")
                        .evaluate::<bool>(
                            "el => el.offsetHeight <= parseFloat(getComputedStyle(el).lineHeight)",
                            None::<()>
                        )
                        .await
                        .unwrap(),
                    "MedTracker must fit on one line"
                );
                page.set_viewport_size(Viewport {
                    width: 390,
                    height: 844,
                })
                .await
                .unwrap();
                capture(page, "nhs-dmd-failed-reference-mobile").await;
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn nhs_dmd_updates_active_release_and_expands_the_final_log() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                enable_imports(journey).await;
                let page = &journey.page;
                page.goto(&format!("{}/administration", journey.origin), None)
                    .await
                    .unwrap();
                expect(page.locator("main[data-admin-ready]"))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.evaluate::<bool>(
                    "() => {window.importDocument=document; return true}",
                    None::<()>,
                )
                .await
                .unwrap();
                page.locator(".admin-navigation a[href='/administration/nhs-dmd']")
                    .click(None)
                    .await
                    .unwrap();
                let file = FilePayload::new(
                    "nhsbsa_dmd_weekly_release.zip",
                    "application/zip",
                    vec![1, 2, 3],
                );
                page.locator("#archive")
                    .set_input_files_payload(file, None)
                    .await
                    .unwrap();
                page.locator(".dmd-actions button[type=submit]")
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator("[data-dmd-active]"))
                    .to_contain_text("Queued")
                    .await
                    .unwrap();
                let queued = nhs_dmd_imports::Entity::find()
                    .one(&journey.admin)
                    .await
                    .unwrap()
                    .unwrap();
                let mut active = release(3);
                active.id = Set(queued.id);
                let run = active.update(&journey.admin).await.unwrap();
                expect(page.locator("[data-dmd-active]"))
                    .to_contain_text("6,500 of 10,000")
                    .await
                    .unwrap();
                assert_eq!(page.locator("#archive").count().await.unwrap(), 0);
                let mut completed = run.into_active_model();
                completed.status = Set(4);
                completed.processed_records = Set(10000);
                completed.imported_count = Set(10000);
                completed.unchanged_count = Set(9472);
                completed.completed_at = Set(Some(chrono::Utc::now().naive_utc()));
                completed.update(&journey.admin).await.unwrap();
                expect(page.locator(".dmd-history details[open] .dmd-log"))
                    .to_contain_text("Counting release records")
                    .await
                    .unwrap();
                expect(page.locator("[data-dmd-success]"))
                    .to_contain_text("9,472")
                    .await
                    .unwrap();
                assert!(
                    page.evaluate::<bool>("() => window.importDocument === document", None::<()>)
                        .await
                        .unwrap()
                );
                for (width, device) in [(1440, "desktop"), (390, "mobile")] {
                    page.set_viewport_size(Viewport { width, height: 950 })
                        .await
                        .unwrap();
                    for theme in ["light", "dark"] {
                        harness::device_appearance(page, theme).await;
                        assert!(
                            page.evaluate::<bool>(
                                "() => document.documentElement.scrollWidth <= innerWidth",
                                None::<()>
                            )
                            .await
                            .unwrap()
                        );
                        capture(page, &format!("nhs-dmd-{device}-{theme}")).await;
                    }
                }
                page.locator(".dmd-history details summary")
                    .press("Enter", None)
                    .await
                    .unwrap();
                assert_eq!(
                    page.locator(".dmd-history details[open]")
                        .count()
                        .await
                        .unwrap(),
                    0
                );
                let file =
                    FilePayload::new("another-release.zip", "application/zip", vec![1, 2, 3]);
                page.locator("#archive")
                    .set_input_files_payload(file, None)
                    .await
                    .unwrap();
                expect(page.locator(".dmd-actions"))
                    .to_be_visible()
                    .await
                    .unwrap();
                page.locator(".dmd-actions button[type=reset]")
                    .click(None)
                    .await
                    .unwrap();
                expect(page.locator(".dmd-actions"))
                    .to_be_hidden()
                    .await
                    .unwrap();
            })
        },
    )
    .await;
}
