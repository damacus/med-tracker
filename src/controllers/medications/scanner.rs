use super::*;
use crate::controllers::shell::{ReadQuery, ReadShellView, ShellData, start_page};
use crate::models::care::medication_lookup;
use serde_json::json;

#[derive(serde::Deserialize)]
pub(super) struct FinderQuery {}

impl ReadQuery for FinderQuery {
    const GET_LOOKUP: MembershipLookup = MembershipLookup::Standard;
}

pub(super) async fn finder(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ReadShellView {
        mut view, deferred, ..
    }: ReadShellView<FinderQuery>,
) -> Response {
    let (tenant, can_create) = if let Some(shell) = deferred {
        let page = match start_page(&ctx, &session, &slug, request_id(request)).await {
            Ok(value) => value,
            Err(response) => return *response,
        };
        let (people, identity) =
            match crate::models::care::people::browser::medication_chooser(&page).await {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            };
        let (tenant, layout) = ShellData::from_page(page, identity);
        if let Err(response) = shell.attach(&mut view, &slug, &token, layout) {
            return *response;
        }
        let create = access::can_manage_household(&tenant) || !people.is_empty();
        (tenant, create)
    } else {
        let (_, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
            Ok(value) => value,
            Err(error) => return authentication_error(error),
        };
        let found =
            match medication_lookup::search(&tenant, &medication_lookup::Search::default(), None)
                .await
            {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            };
        (tenant, found.body.permissions.can_create)
    };
    let can_adjust = forms::can_adjust(&tenant);
    let mut data = rendering::appearance_context();
    data["title"] = json!("Medication Finder");
    data["slug"] = json!(slug);
    data["can_create"] = json!(can_create);
    data["can_adjust"] = json!(can_adjust);
    let response = match format::render().view(&view, "medications/finder.html", data) {
        Ok(response) => (token, [(header::CACHE_CONTROL, "no-store")], response).into_response(),
        Err(_) => return unavailable(),
    };
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}

pub(super) async fn lookup(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    Query(input): Query<medication_lookup::Search>,
) -> Response {
    let page = match start_page(&ctx, &session, &slug, request_id(request)).await {
        Ok(value) => value,
        Err(response) => return *response,
    };
    let provider = ctx
        .shared_store
        .get::<medication_lookup::open_food_facts::ClientService>();
    let found = match medication_lookup::page_search(&page, &slug, &input, provider.as_ref()).await
    {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let body = match found.into_browser() {
        Ok(body) => body,
        Err(error) => return operation_error(error),
    };
    if page.tenant.commit().await.is_err() {
        return unavailable();
    }
    ([(header::CACHE_CONTROL, "no-store")], axum::Json(body)).into_response()
}
