use crate::harness::{self, named};
use med_tracker::models::_entities::{household_memberships, notification_preferences};
use playwright_rs::{
    expect,
    protocol::{AriaRole, Page, ScreenshotOptions, Viewport},
};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, QueryOrder, Set};
use std::path::Path;

const FORM: &str = "#profile-notification-form";
const SWITCHES: [(&str, bool); 5] = [
    ("enabled", false),
    ("dose_due_enabled", false),
    ("missed_dose_enabled", false),
    ("low_stock_enabled", false),
    ("private_text_enabled", true),
];
const TIMES: [(&str, &str); 4] = [
    ("morning_time", "07:15"),
    ("afternoon_time", "13:20"),
    ("evening_time", "19:30"),
    ("night_time", ""),
];

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn profile_notifications_save_and_reject_invalid_or_unauthorised_changes() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let profile = format!(
                    "{}/profile?household=persistence-fixture#notifications",
                    journey.origin
                );
                page.goto(&profile, None).await.unwrap();
                let form = page.locator(FORM);
                let save = form.get_by_role(AriaRole::Button, named("Save"));
                expect(form.clone()).to_be_visible().await.unwrap();
                let preference_rows = notification_preferences::Entity::find()
                    .filter(notification_preferences::Column::HouseholdId.is_in([72001, 72002]))
                    .order_by_asc(notification_preferences::Column::Id);
                let original = preference_rows.clone().all(&journey.admin).await.unwrap();

                for (field, checked) in SWITCHES {
                    let control = form.locator(&format!("input[name={field}]"));
                    if checked {
                        expect(control.clone()).not().to_be_checked().await.unwrap();
                    } else {
                        expect(control.clone()).to_be_checked().await.unwrap();
                    }
                    control.press("Space", None).await.unwrap();
                    expect(control).to_be_focused().await.unwrap();
                }
                form.locator("#profile-reminder-times summary")
                    .press("Enter", None)
                    .await
                    .unwrap();
                for (field, time) in TIMES {
                    form.locator(&format!("input[name={field}]"))
                        .fill(time, None)
                        .await
                        .unwrap();
                }
                save.press("Enter", None).await.unwrap();
                expect(page.locator("[data-profile-status]:not(:empty)"))
                    .to_be_visible()
                    .await
                    .unwrap();
                let persisted = preference_rows.clone().all(&journey.admin).await.unwrap();
                let own = persisted.iter().find(|row| row.person_id == 73001).unwrap();
                assert_eq!(own.household_id, 72001);
                assert!(!own.enabled && !own.dose_due_enabled && !own.missed_dose_enabled);
                assert!(!own.low_stock_enabled && own.private_text_enabled);
                assert!(
                    original
                        .iter()
                        .filter(|row| row.person_id != 73001)
                        .eq(persisted.iter().filter(|row| row.person_id != 73001))
                );

                for (size, width, height) in [("desktop", 1440, 1000), ("mobile", 390, 844)] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    page.reload(None).await.unwrap();
                    expect(form.clone()).to_be_visible().await.unwrap();
                    for (field, checked) in SWITCHES {
                        let control = expect(form.locator(&format!("input[name={field}]")));
                        if checked {
                            control.to_be_checked().await.unwrap();
                        } else {
                            control.not().to_be_checked().await.unwrap();
                        }
                    }
                    form.locator("#profile-reminder-times summary")
                        .press("Enter", None)
                        .await
                        .unwrap();
                    for (field, time) in TIMES {
                        expect(form.locator(&format!("input[name={field}]")))
                            .to_have_value(time)
                            .await
                            .unwrap();
                    }
                    assert!(
                        page.evaluate::<bool>(
                            "() => document.documentElement.scrollWidth <= innerWidth",
                            None::<()>,
                        )
                        .await
                        .unwrap(),
                        "notification settings overflow at {size} width"
                    );
                    capture(page, "saved", size).await;

                    let enabled = form.locator("input[name=enabled]");
                    enabled.press("Space", None).await.unwrap();
                    form.evaluate::<()>(
                        "(form) => form.addEventListener('formdata', event => {
                        event.formData.set('morning_time', '24:00');
                    }, {once: true})",
                        None::<()>,
                    )
                    .await
                    .unwrap();
                    save.press("Enter", None).await.unwrap();
                    let error = page.locator("#profile-notification-controls [role=alert]");
                    expect(error.clone()).to_be_visible().await.unwrap();
                    expect(error.clone()).to_be_focused().await.unwrap();
                    expect(enabled.clone()).to_be_checked().await.unwrap();
                    capture(page, "error", size).await;
                    error.press("Tab", None).await.unwrap();
                    expect(enabled).to_be_focused().await.unwrap();
                    assert_eq!(
                        preference_rows.clone().all(&journey.admin).await.unwrap(),
                        persisted
                    );
                }

                page.reload(None).await.unwrap();
                expect(form).to_be_visible().await.unwrap();
                assert_eq!(
                    post(page, "persistence-fixture", "authenticity_token", None).await,
                    403
                );
                assert_eq!(
                    post(
                        page,
                        "persistence-fixture",
                        "authenticity_token",
                        Some("invalid")
                    )
                    .await,
                    403
                );
                assert_eq!(
                    post(page, "persistence-fixture", "person_id", Some("73002")).await,
                    422
                );
                assert_eq!(
                    post(page, "persistence-fixture", "managed_73005", Some("true")).await,
                    422
                );
                assert_eq!(
                    post(page, "foreign-fixture", "enabled", Some("true")).await,
                    403
                );

                household_memberships::ActiveModel {
                    id: Set(74001),
                    status: Set("revoked".into()),
                    revoked_at: Set(Some(chrono::Utc::now().naive_utc())),
                    ..Default::default()
                }
                .update(&journey.admin)
                .await
                .unwrap();
                assert_eq!(
                    post(page, "persistence-fixture", "enabled", Some("true")).await,
                    403
                );
                assert_eq!(
                    preference_rows.all(&journey.admin).await.unwrap(),
                    persisted
                );
            })
        },
    )
    .await;
}

async fn post(page: &Page, slug: &str, field: &str, value: Option<&str>) -> u16 {
    page.evaluate(
        "async ([slug, field, value]) => {
            const form = document.querySelector('#profile-notification-form');
            const body = new URLSearchParams(new FormData(form));
            body.set('enabled', 'true');
            if (value == null) body.delete(field);
            else body.set(field, value);
            const response = await fetch('/profile/households/' + slug + '/notifications', {
                method: 'POST',
                body,
            });
            return response.status;
        }",
        Some((slug, field, value)),
    )
    .await
    .unwrap()
}

async fn capture(page: &Page, state: &str, size: &str) {
    let directory = Path::new("docs/screenshots/browser-journeys/profile-notifications");
    std::fs::create_dir_all(directory).unwrap();
    page.screenshot_to_file(
        &directory.join(format!("{state}-{size}.png")),
        ScreenshotOptions::builder().full_page(true).build(),
    )
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn profile_notifications_renders_five_locales() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let page = &journey.page;
                let profile = format!("{}/profile?household=persistence-fixture", journey.origin);
                for (locale, reminders, privacy, save) in [
                    (
                        "en",
                        "Enable reminders",
                        "Private Notification Content",
                        "Save",
                    ),
                    (
                        "cy",
                        "Galluogi atgoffa",
                        "Cynnwys Hysbysiad Preifat",
                        "Cadw",
                    ),
                    (
                        "ga",
                        "Cumasaigh meabhrúcháin",
                        "Ábhar Fógra Príobháideach",
                        "Sábháil",
                    ),
                    (
                        "es",
                        "Activar recordatorios",
                        "Contenido privado en notificaciones",
                        "Guardar",
                    ),
                    (
                        "pt",
                        "Ativar lembretes",
                        "Conteúdo de Notificação Privado",
                        "Guardar",
                    ),
                ] {
                    page.set_extra_http_headers(
                        [("Accept-Language".to_owned(), locale.to_owned())].into(),
                    )
                    .await
                    .unwrap();
                    let url = format!("{profile}&locale={locale}#notifications");
                    page.goto(&url, None).await.unwrap();
                    expect(page.locator("html"))
                        .to_have_attribute("lang", locale)
                        .await
                        .unwrap();
                    let form = page.locator(FORM);
                    for (field, label) in
                        [("enabled", reminders), ("private_text_enabled", privacy)]
                    {
                        expect(form.get_by_role(AriaRole::Checkbox, named(label)))
                            .to_have_attribute("name", field)
                            .await
                            .unwrap();
                    }
                    expect(form.get_by_role(AriaRole::Button, named(save)))
                        .to_be_visible()
                        .await
                        .unwrap();
                }
            })
        },
    )
    .await;
}
