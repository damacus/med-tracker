use super::*;
use crate::controllers::shell::{ReadQuery, ReadShellView, ShellData, start_page};
use crate::models::care::people;
use crate::models::{care::report_pdf, entities::account};
use axum::http::HeaderMap;
use sea_orm::EntityTrait;
use serde::Deserialize;
use serde_json::json;

#[derive(Default, Deserialize)]
pub(super) struct WorkflowQuery {
    person_id: Option<i64>,
    intent: Option<String>,
    medication_id: Option<i64>,
}

impl ReadQuery for WorkflowQuery {
    const GET_LOOKUP: MembershipLookup = MembershipLookup::Standard;
}

pub(super) async fn open(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    (headers, token): (HeaderMap, CsrfToken),
    ReadShellView {
        mut view,
        filters: query,
        deferred,
        ..
    }: ReadShellView<WorkflowQuery>,
) -> Response {
    let id = request_id(request);
    let (tenant, people, context_aware, can_create) = if let Some(shell) = deferred {
        let page = match start_page(&ctx, &session, &slug, id).await {
            Ok(value) => value,
            Err(response) => return *response,
        };
        let (people, identity) = match people::browser::medication_chooser(&page).await {
            Ok(value) => value,
            Err(error) => return operation_error(error),
        };
        let context_aware = identity.account.preferences["medication_launcher_variant"].as_str()
            == Some("context_aware");
        let (tenant, layout) = ShellData::from_page(page, identity);
        if let Err(response) = shell.attach(&mut view, &slug, &token, layout) {
            return *response;
        }
        let can_create = access::can_manage_household(&tenant) || !people.is_empty();
        (tenant, people, context_aware, can_create)
    } else {
        let (principal, tenant) = match begin(&ctx, &session, &slug, &id).await {
            Ok(value) => value,
            Err(error) => return authentication_error(error),
        };
        let people = match access::people_with_access(&tenant, PersonAccess::Manage).await {
            Ok(value) => value,
            Err(error) => return operation_error(error),
        };
        let account = match account::Entity::find_by_id(principal.account_id())
            .one(tenant.transaction())
            .await
        {
            Ok(Some(value)) => value,
            _ => return unavailable(),
        };
        let context_aware =
            account.preferences["medication_launcher_variant"].as_str() == Some("context_aware");
        let can_create = access::can_manage_household(&tenant) || !people.is_empty();
        (tenant, people, context_aware, can_create)
    };
    let schedule_intent = query.intent.as_deref() == Some("schedule");
    if context_aware
        && query
            .intent
            .as_deref()
            .is_none_or(|value| matches!(value, "assign_medication" | "schedule"))
        && let Some(person) = people
            .iter()
            .find(|person| Some(person.id) == query.person_id)
    {
        if tenant.commit().await.is_err() {
            return unavailable();
        }
        return (
            StatusCode::SEE_OTHER,
            [
                (
                    header::LOCATION,
                    format!(
                        "/households/{slug}/people/{}/treatments/{}/new?source=workflow{}",
                        person.id,
                        if schedule_intent {
                            "schedules"
                        } else {
                            "assignments"
                        },
                        query
                            .medication_id
                            .map(|id| format!("&medication_id={id}"))
                            .unwrap_or_default(),
                    ),
                ),
                (header::CACHE_CONTROL, "no-store".into()),
            ],
        )
            .into_response();
    }
    let locale = report_pdf::locale(
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("en"),
    );
    let labels = match report_pdf::translations(locale) {
        Ok(value) => value,
        Err(_) => return unavailable(),
    };
    let mut data = rendering::appearance_context();
    data["title"] = labels["medication_workflow"]["chooser"]["title"].clone();
    data["slug"] = json!(slug);
    data["can_create"] = json!(can_create);
    data["people"] = json!(
        people
            .iter()
            .map(|person| json!({"id":person.id,"name":person.name}))
            .collect::<Vec<_>>()
    );
    data["schedule_intent"] = json!(schedule_intent);
    data["medication_id"] = json!(query.medication_id);
    data["lang"] = json!(locale);
    data["labels"] = labels;
    let response = match format::render().view(&view, "medications/workflow.html", data) {
        Ok(response) => (token, [(header::CACHE_CONTROL, "no-store")], response).into_response(),
        Err(_) => return unavailable(),
    };
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}
