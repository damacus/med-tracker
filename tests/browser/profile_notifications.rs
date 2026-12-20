use crate::harness::{self, named};
use med_tracker::models::_entities::{household_memberships, notification_preferences};
use playwright_rs::{
    expect,
    protocol::{Animations, AriaRole, BrowserContextOptions, Page, ScreenshotOptions, Viewport},
};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, Set,
};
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

async fn seed_other_preferences(db: &DatabaseConnection) {
    let now = chrono::Utc::now().naive_utc();
    household_memberships::ActiveModel {
        id: Set(74002),
        household_id: Set(72002),
        person_id: Set(73005),
        role: Set("owner".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();
    for (household, person) in [(72001, 73002), (72002, 73005)] {
        notification_preferences::ActiveModel {
            household_id: Set(household),
            person_id: Set(person),
            enabled: Set(true),
            morning_time: Set(Some("06:45:00".parse().unwrap())),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(db)
        .await
        .unwrap();
    }
}

async fn preferences(db: &DatabaseConnection) -> Vec<notification_preferences::Model> {
    notification_preferences::Entity::find()
        .filter(notification_preferences::Column::HouseholdId.is_in([72001, 72002]))
        .order_by_asc(notification_preferences::Column::Id)
        .all(db)
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn profile_notifications_save_and_recover_from_invalid_reminder_times() {
    harness::journey(
        Viewport {
            width: 1440,
            height: 1000,
        },
        |journey| {
            Box::pin(async move {
                seed_other_preferences(&journey.admin).await;
                let original = preferences(&journey.admin).await;
                assert_eq!(original.len(), 2);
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
                let recap = form.locator("input[name=weekly_recap]");
                expect(recap.clone()).not().to_be_checked().await.unwrap();

                for (field, checked) in SWITCHES {
                    let control = form.locator(format!("input[name={field}]"));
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
                    form.locator(format!("input[name={field}]"))
                        .fill(time, None)
                        .await
                        .unwrap();
                }
                save.press("Enter", None).await.unwrap();
                expect(page.locator("[data-profile-status]:not(:empty)"))
                    .to_be_visible()
                    .await
                    .unwrap();
                expect(save.clone()).to_be_focused().await.unwrap();
                expect(recap.clone()).not().to_be_checked().await.unwrap();
                let mut persisted = preferences(&journey.admin).await;
                let own = persisted
                    .iter()
                    .find(|row| (row.household_id, row.person_id) == (72001, 73001))
                    .unwrap();
                assert!(!own.enabled && !own.dose_due_enabled && !own.missed_dose_enabled);
                assert!(!own.low_stock_enabled && own.private_text_enabled);
                assert_eq!(persisted.len(), 3);
                assert!(original.iter().all(|other| persisted.contains(other)));

                let mut times = TIMES;
                for (size, width, height, corrected) in [
                    ("desktop", 1440, 1000, "07:25"),
                    ("mobile", 390, 844, "07:35"),
                ] {
                    page.set_viewport_size(Viewport { width, height })
                        .await
                        .unwrap();
                    page.reload(None).await.unwrap();
                    expect(form.clone()).to_be_visible().await.unwrap();
                    expect(recap.clone()).not().to_be_checked().await.unwrap();
                    for (field, checked) in SWITCHES {
                        let control = expect(form.locator(format!("input[name={field}]")));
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
                    for (field, time) in times {
                        expect(form.locator(format!("input[name={field}]")))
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
                    assert!(
                        form.locator("#profile-reminder-times")
                            .evaluate::<bool>(
                                "async element => {
                                    await new Promise(requestAnimationFrame);
                                    await Promise.all(element.getAnimations({subtree: true}).map(a => a.finished));
                                    element.scrollIntoView({block: 'center', behavior: 'instant'});
                                    const rect = element.getBoundingClientRect();
                                    const night = element.querySelector('[name=night_time]').getBoundingClientRect();
                                    const dock = document.querySelector('[data-mobile-shortcuts]');
                                    const bottom = dock?.offsetHeight ? dock.getBoundingClientRect().top : innerHeight;
                                    return rect.top >= document.querySelector('.shell-header').getBoundingClientRect().bottom
                                        && night.bottom <= Math.min(rect.bottom, bottom);
                                }",
                                None::<()>,
                            )
                            .await
                            .unwrap(),
                        "reminder times are outside the {size} viewport"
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
                    assert!(
                        error.evaluate::<bool>(
                            "alert => alert.getBoundingClientRect().top >= document.querySelector('.shell-header').getBoundingClientRect().bottom",
                            None::<()>,
                        ).await.unwrap(),
                        "focused notification error is hidden behind the {size} header"
                    );
                    expect(enabled.clone()).to_be_checked().await.unwrap();
                    capture(page, "error", size).await;
                    error.press("Tab", None).await.unwrap();
                    expect(enabled.clone()).to_be_focused().await.unwrap();
                    assert_eq!(preferences(&journey.admin).await, persisted);
                    enabled.press("Space", None).await.unwrap();
                    let details = form.locator("#profile-reminder-times");
                    if details.get_attribute("open").await.unwrap().is_none() {
                        details
                            .locator("summary")
                            .press("Enter", None)
                            .await
                            .unwrap();
                    }
                    let morning = details.locator("input[name=morning_time]");
                    expect(morning.clone()).to_be_visible().await.unwrap();
                    morning.fill(corrected, None).await.unwrap();
                    save.press("Enter", None).await.unwrap();
                    expect(error).to_have_count(0).await.unwrap();
                    expect(save.clone()).to_be_focused().await.unwrap();
                    expect(recap.clone()).not().to_be_checked().await.unwrap();
                    persisted = preferences(&journey.admin).await;
                    let own = persisted
                        .iter()
                        .find(|row| (row.household_id, row.person_id) == (72001, 73001))
                        .unwrap();
                    assert_eq!(
                        own.morning_time,
                        Some(chrono::NaiveTime::parse_from_str(corrected, "%H:%M").unwrap())
                    );
                    assert_eq!(persisted.len(), 3);
                    assert!(original.iter().all(|other| persisted.contains(other)));
                    times[0].1 = corrected;
                }
            })
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn profile_notifications_reject_untrusted_and_stale_submissions() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                seed_other_preferences(&journey.admin).await;
                harness::sign_in(journey).await;
                let page = &journey.page;
                let profile = format!(
                    "{}/profile?household=persistence-fixture#notifications",
                    journey.origin
                );
                page.goto(&profile, None).await.unwrap();
                expect(page.locator(FORM)).to_be_visible().await.unwrap();
                let persisted = preferences(&journey.admin).await;
                assert_eq!(persisted.len(), 2);
                for (slug, field, value, status) in [
                    ("persistence-fixture", "authenticity_token", None, 403),
                    (
                        "persistence-fixture",
                        "authenticity_token",
                        Some("invalid"),
                        403,
                    ),
                    ("persistence-fixture", "person_id", Some("73002"), 422),
                    ("persistence-fixture", "managed_73005", Some("true"), 422),
                    ("foreign-fixture", "enabled", Some("true"), 403),
                ] {
                    assert_eq!(
                        post(page, slug, field, value).await,
                        status,
                        "{slug}: {field}"
                    );
                    assert_eq!(preferences(&journey.admin).await, persisted);
                }

                household_memberships::ActiveModel {
                    id: Set(74001),
                    status: Set("revoked".into()),
                    permissions_version: Set(2),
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
                assert_eq!(preferences(&journey.admin).await, persisted);
                page.locator(FORM)
                    .get_by_role(AriaRole::Button, named("Save"))
                    .press("Enter", None)
                    .await
                    .unwrap();
                page.get_by_text("Record not found", true)
                    .wait_for(None)
                    .await
                    .unwrap();
                expect(page.locator(FORM)).to_have_count(0).await.unwrap();
                assert_eq!(preferences(&journey.admin).await, persisted);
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
    for theme in ["light", "dark"] {
        harness::device_appearance(page, theme).await;
        page.screenshot_to_file(
            &directory.join(format!("{state}-{size}-{theme}.png")),
            ScreenshotOptions::builder()
                .animations(Animations::Disabled)
                .build(),
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
#[ignore = "browser journeys run through task test:browser"]
async fn profile_notifications_renders_five_locales() {
    harness::journey(
        Viewport {
            width: 390,
            height: 844,
        },
        |journey| {
            Box::pin(async move {
                harness::sign_in(journey).await;
                let signed_in = journey.page.context().unwrap();
                let cookies = signed_in.cookies(None).await.unwrap();
                let browser = signed_in.browser().unwrap();
                let profile = format!(
                    "{}/profile?household=persistence-fixture#notifications",
                    journey.origin
                );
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
                    let context = browser
                        .new_context_with_options(
                            BrowserContextOptions::builder()
                                .locale(locale.into())
                                .viewport(Viewport {
                                    width: 390,
                                    height: 844,
                                })
                                .build(),
                        )
                        .await
                        .unwrap();
                    context.add_cookies(&cookies).await.unwrap();
                    let page = context.new_page().await.unwrap();
                    page.goto(&profile, None).await.unwrap();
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
                    context.close().await.unwrap();
                }
            })
        },
    )
    .await;
}
