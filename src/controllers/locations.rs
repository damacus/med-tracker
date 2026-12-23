use crate::controllers::shell::{ShellView as TeraView, ShellViewEngine as ViewEngine};
mod page;
mod rendering;

use super::medications::{
    authentication_error, begin, forms, operation_error, request_id, unavailable,
};
use super::shell::{ReadQuery, ReadShellView, ShellData, start_page};
use crate::models::{
    access::TenantTransaction,
    care::{browser_query, locations},
    entities::location,
    errors::OperationError,
    identity::browser::BrowserPrincipal,
};
use axum::{
    Extension,
    extract::Form as AxumForm,
    http::{StatusCode, header},
    response::IntoResponse,
};
use axum_csrf::CsrfToken;
use axum_session::Session;
use axum_session_sqlx::SessionPgPool;
use loco_rs::controller::middleware::request_id::LocoRequestId;
use loco_rs::prelude::*;
use serde_json::{Value, json};
use std::collections::HashMap;

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/households")
        .add("/{slug}/locations", get(index).post(create))
        .add("/{slug}/locations/new", get(new))
        .add("/{slug}/locations/{id}", get(show).post(update))
        .add("/{slug}/locations/{id}/edit", get(edit))
        .add("/{slug}/locations/{id}/destroy", post(destroy))
}

#[derive(serde::Deserialize)]
struct ListQuery {}

impl super::shell::ReadQuery for ListQuery {
    const GET_LOOKUP: crate::models::access::MembershipLookup =
        crate::models::access::MembershipLookup::Standard;
}

async fn index(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    super::shell::ReadShellView {
        mut view, deferred, ..
    }: super::shell::ReadShellView<ListQuery>,
) -> Response {
    let Some(shell) = deferred else {
        return page::Page::new(&ctx, &session, &token, &view, &slug, request)
            .index()
            .await;
    };
    let page = match super::shell::start_page(&ctx, &session, &slug, request_id(request)).await {
        Ok(page) => page,
        Err(response) => return *response,
    };
    let records = match locations::list(&page.tenant).await {
        Ok(records) => records,
        Err(error) => return operation_error(error),
    };
    let (tenant, layout) = match super::shell::ShellData::finish(page).await {
        Ok(value) => value,
        Err(response) => return *response,
    };
    let data = rendering::index(&slug, &records, layout.can_manage);
    if let Err(response) = shell.attach(&mut view, &slug, &token, layout) {
        return *response;
    }
    let response = rendering::render(&view, &token, "locations/index.html", data, None);
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}

#[derive(serde::Deserialize)]
#[serde(transparent)]
struct NewQuery(HashMap<String, String>);

impl ReadQuery for NewQuery {
    const GET_LOOKUP: crate::models::access::MembershipLookup =
        crate::models::access::MembershipLookup::Standard;
}

enum LocationRead<'a> {
    Detail(&'a str),
    Form(Option<&'a str>, Option<&'a str>),
}

async fn read_page<F>(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: &CsrfToken,
    slug: &str,
    read: ReadShellView<F>,
    target: LocationRead<'_>,
) -> Response {
    let ReadShellView {
        mut view, deferred, ..
    } = read;
    let Some(shell) = deferred else {
        let legacy = page::Page::new(ctx, session, token, &view, slug, request);
        return match target {
            LocationRead::Detail(id) => legacy.show(id, None).await,
            LocationRead::Form(id, return_to) => legacy.form(id, None, None, return_to).await,
        };
    };
    let page = match start_page(ctx, session, slug, request_id(request)).await {
        Ok(page) => page,
        Err(response) => return *response,
    };
    let result = async {
        match target {
            LocationRead::Detail(id) => {
                let (location, medications, identity) =
                    browser_query::location_page(&page, id).await?;
                let data = rendering::detail(
                    slug,
                    &location,
                    &medications,
                    crate::models::access::can_manage_household(&page.tenant),
                    None,
                );
                Ok::<_, OperationError>(("locations/show.html", data, identity))
            }
            LocationRead::Form(id, return_to) => {
                let (record, identity) = browser_query::location_form_page(&page, id).await?;
                let draft = rendering::draft(slug, record.as_ref(), return_to);
                let data = rendering::form(slug, record.as_ref(), &draft, None);
                Ok(("locations/form.html", data, identity))
            }
        }
    }
    .await;
    let (template, data, identity) = match result {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let (tenant, layout) = ShellData::from_page(page, identity);
    if let Err(response) = shell.attach(&mut view, slug, token, layout) {
        return *response;
    }
    let response = rendering::render(&view, token, template, data, None);
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}

async fn show(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    read: ReadShellView<ListQuery>,
) -> Response {
    read_page(
        &ctx,
        &session,
        request,
        &token,
        &slug,
        read,
        LocationRead::Detail(&id),
    )
    .await
}

async fn new(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    read: ReadShellView<NewQuery>,
) -> Response {
    let return_to = read.filters.0.get("return_to").cloned();
    read_page(
        &ctx,
        &session,
        request,
        &token,
        &slug,
        read,
        LocationRead::Form(None, return_to.as_deref()),
    )
    .await
}

async fn edit(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    read: ReadShellView<ListQuery>,
) -> Response {
    read_page(
        &ctx,
        &session,
        request,
        &token,
        &slug,
        read,
        LocationRead::Form(Some(&id), None),
    )
    .await
}

async fn create(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    page::Page::new(&ctx, &session, &token, &view, &slug, request)
        .save(None, draft, false)
        .await
}

async fn update(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    page::Page::new(&ctx, &session, &token, &view, &slug, request)
        .save(Some(&id), draft, false)
        .await
}

async fn destroy(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    page::Page::new(&ctx, &session, &token, &view, &slug, request)
        .save(Some(&id), draft, true)
        .await
}

fn redirect(slug: &str, id: Option<i64>) -> Response {
    let path = id.map_or_else(
        || format!("/households/{slug}/locations"),
        |id| format!("/households/{slug}/locations/{id}"),
    );
    (
        StatusCode::SEE_OTHER,
        [
            (header::LOCATION, path),
            (header::CACHE_CONTROL, "no-store".into()),
        ],
    )
        .into_response()
}
