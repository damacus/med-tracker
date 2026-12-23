use super::*;
use crate::models::care::dose_slots;

pub(super) async fn edit(
    State(ctx): State<AppContext>,
    Path((slug, person)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ReadShellView {
        mut view, deferred, ..
    }: ReadShellView<read::Empty>,
) -> Response {
    let mut page = page::Page::new(&ctx, &session, &token, &mut view, &slug, &person, request);
    let mut read = match page.start().await {
        Ok(read) => read,
        Err(response) => return *response,
    };
    let settings = match read.slots().await {
        Ok(data) => data,
        Err(error) => return browser::operation_error(error),
    };
    let mut data = slot_data(&settings);
    data["slots"] = json!(settings.times.choices());
    page.complete(read, deferred, "treatments/slots.html", data)
        .await
}

fn slot_data(settings: &browser_treatments::SlotSettings) -> Value {
    let mut data = browser::rendering::appearance_context();
    data["person_name"] = json!(settings.person_name);
    data["revision"] = json!(settings.revision);
    data["title"] = json!("Dose slot times");
    data
}

pub(super) async fn save(
    State(ctx): State<AppContext>,
    Path((slug, person)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(mut view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    if token
        .verify(browser_forms::field(&draft, "authenticity_token"))
        .is_err()
    {
        return browser::operation_error(OperationError::Forbidden);
    }
    let page = page::Page::new(&ctx, &session, &token, &mut view, &slug, &person, request);
    show(&page, &person, draft).await
}

async fn show(page: &page::Page<'_>, person: &str, draft: HashMap<String, String>) -> Response {
    let (_, tenant) = match page.begin().await {
        Ok(v) => v,
        Err(e) => return browser::authentication_error(e),
    };
    let settings = match browser_treatments::slot_settings(&tenant, person).await {
        Ok(v) => v,
        Err(e) => return browser::operation_error(e),
    };
    let mut data = slot_data(&settings);
    let mut choices = settings.times.choices();

    let result = async {
        let expected = browser_forms::field(&draft, "revision")
            .parse::<i64>()
            .map_err(|_| {
                crate::models::profile::validation(
                    "revision",
                    "Reload dose slot times and try again",
                )
            })?;
        let mut next = dose_slots::Times::default();
        for (i, name) in dose_slots::NAMES.into_iter().enumerate() {
            let value = draft.get(name).ok_or_else(|| {
                crate::models::profile::validation("dose_slots", "Submit all four slot fields")
            })?;
            if !value.is_empty() {
                next.0[i] = Some(chrono::NaiveTime::parse_from_str(value, "%H:%M").map_err(
                    |_| crate::models::profile::validation("dose_slots", "Enter a valid time"),
                )?);
            }
        }
        dose_slots::update(&tenant, settings.person_id.get(), expected, next).await
    }
    .await;
    match result {
        Ok(()) => {
            if tenant.commit().await.is_err() {
                return browser::unavailable();
            }
            page.redirect()
        }
        Err(e @ (OperationError::Validation { .. } | OperationError::Conflict { .. })) => {
            data["error"] = json!(match &e {
                OperationError::Validation { details } => details["errors"]
                    .as_object()
                    .into_iter()
                    .flat_map(|m| m.values())
                    .find_map(|v| v[0].as_str())
                    .unwrap_or("Check the dose slot times."),
                _ => "Dose slot times changed. Review the current times and try again.",
            });
            if !matches!(e, OperationError::Conflict { .. }) {
                for slot in &mut choices {
                    if let Some(raw) = draft.get(slot.name) {
                        slot.time = Some(raw.clone());
                    }
                }
            }
            data["slots"] = json!(choices);
            page.render("treatments/slots.html", data, browser_forms::status(&e))
        }
        Err(e) => browser::operation_error(e),
    }
}
