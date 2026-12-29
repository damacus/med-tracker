use crate::controllers::shell::{
    ReadShellView, ShellView as TeraView, ShellViewEngine as ViewEngine,
};
mod carer_relationships;
mod conditions;
mod health_events;
mod input;
mod managed_avatar;
mod measurements;
mod page;
mod rendering;

use super::medications::{
    authentication_error, begin, forms, operation_error, request_id, unavailable,
};
use crate::models::{
    access::TenantTransaction,
    care::{administration, browser_treatments, people},
    errors::OperationError,
};
use axum::{
    Extension,
    extract::{Form as AxumForm, RawQuery},
    http::{HeaderMap, StatusCode, header},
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
        .add("/{slug}/people", get(index::<false>).post(create))
        .add("/{slug}/health", get(index::<true>))
        .add("/{slug}/health/choose", get(choose_health))
        .add("/{slug}/people/new", get(form))
        .add("/{slug}/people/{id}", get(show).post(update))
        .add("/{slug}/people/{id}/edit", get(form))
        .add(
            "/{slug}/people/{id}/measurements",
            get(measurements::index).post(measurements::submit),
        )
        .add(
            "/{slug}/people/{id}/measurements/{reading}/photo/{version}",
            get(measurements::photo::show).layer(axum::middleware::map_response(
                measurements::trend::no_store,
            )),
        )
        .add(
            "/{slug}/people/{id}/measurements/trend",
            get(measurements::trend::index)
                .post(measurements::trend::save)
                .layer(axum::middleware::map_response(
                    measurements::trend::no_store,
                )),
        )
        .add(
            "/{slug}/people/{id}/measurements/new",
            get(measurements::entry::index)
                .post(measurements::entry::submit)
                .layer(axum::middleware::map_response(
                    measurements::trend::no_store,
                )),
        )
        .add(
            "/{slug}/people/{id}/avatar/choice",
            post(managed_avatar::save),
        )
        .add(
            "/{slug}/people/{id}/carer_relationships",
            get(carer_relationships::index).post(carer_relationships::create),
        )
        .add(
            "/{slug}/people/{id}/carer_relationships/new",
            get(carer_relationships::index),
        )
        .add(
            "/{slug}/people/{id}/carer_relationships/{relationship_id}/remove",
            post(carer_relationships::remove),
        )
        .add(
            "/{slug}/people/{id}/carer_relationships/{relationship_id}/restore",
            post(carer_relationships::restore),
        )
        .add(
            "/{slug}/people/{id}/health",
            get(health_events::index::<true>),
        )
        .add(
            "/{slug}/people/{id}/health_events",
            get(health_events::index::<false>).post(health_events::create),
        )
        .add(
            "/{slug}/people/{id}/health_events/new",
            get(health_events::new),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/edit",
            get(health_events::edit),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}",
            get(health_events::show).post(health_events::update),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/end",
            post(health_events::close),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/delete",
            post(health_events::delete),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/close",
            post(health_events::close),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/entries",
            post(health_events::create_entry),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/entries/{entry_id}/edit",
            get(health_events::edit_entry),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/entries/{entry_id}",
            post(health_events::update_entry),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/entries/{entry_id}/delete",
            post(health_events::delete_entry),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/dose_links",
            post(health_events::link_dose),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/dose_links/{link_id}/delete",
            post(health_events::unlink_dose),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/conditions",
            post(health_events::link_condition),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/conditions/{condition_id}/delete",
            post(health_events::unlink_condition),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/relations",
            post(health_events::link_relation),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/relations/{related_id}/delete",
            post(health_events::unlink_relation),
        )
        .add(
            "/{slug}/people/{id}/health_events/{event_id}/ai_summary",
            post(health_events::refresh_ai_summary),
        )
        .add(
            "/{slug}/people/{id}/conditions",
            get(conditions::index).post(conditions::create),
        )
        .add("/{slug}/people/{id}/conditions/new", get(conditions::new))
        .add(
            "/{slug}/people/{id}/conditions/{condition_id}/edit",
            get(conditions::edit),
        )
        .add(
            "/{slug}/people/{id}/conditions/{condition_id}",
            get(conditions::show).post(conditions::update),
        )
        .add(
            "/{slug}/people/{id}/conditions/{condition_id}/delete",
            post(conditions::delete),
        )
}

impl super::shell::ReadQuery for people::Pagination {
    const GET_LOOKUP: crate::models::access::MembershipLookup =
        crate::models::access::MembershipLookup::Standard;

    fn can_defer(query: Option<&str>) -> bool {
        let mut languages = url::form_urlencoded::parse(query.unwrap_or_default().as_bytes())
            .filter(|(key, _)| key == "lang");
        languages
            .next()
            .is_none_or(|(_, value)| super::administration::supported_language(&value).is_some())
            && languages.next().is_none()
    }
}

async fn choose_health(
    ctx: State<AppContext>,
    slug: Path<String>,
    session: Session<SessionPgPool>,
    request: (Option<Extension<LocoRequestId>>, HeaderMap, RawQuery),
    token: CsrfToken,
    mut shell: ReadShellView<people::Pagination>,
) -> Response {
    shell.filters.page.get_or_insert(1);
    index::<true>(ctx, slug, session, request, token, shell).await
}

async fn index<const HEALTH: bool>(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    (request, headers, RawQuery(query)): (Option<Extension<LocoRequestId>>, HeaderMap, RawQuery),
    token: CsrfToken,
    ReadShellView {
        mut view,
        filters: pagination,
        deferred,
        lookup,
    }: ReadShellView<people::Pagination>,
) -> Response {
    let page = match page::Page::new(&ctx, &session, &token, &view, &slug, request.clone())
        .form_language(&headers, query.as_deref(), &[])
    {
        Ok(page) => page,
        Err(_) => return super::administration::presentation_invalid_link(&view, &headers),
    };
    if HEALTH
        && pagination.page.is_none()
        && pagination.per_page.is_none()
        && pagination.updated_since.is_none()
    {
        let filters = health_events::Filters::home(page.form_language);
        return health_events::index::<true>(
            State(ctx),
            Path(health_events::HealthPath { slug, id: None }),
            session,
            (request, headers),
            token,
            ReadShellView {
                view,
                filters,
                deferred,
                lookup,
            },
        )
        .await;
    }
    let template = if HEALTH {
        "health_events/choose.html"
    } else {
        "people/index.html"
    };
    let Some(shell) = deferred else {
        return page.index::<HEALTH>(pagination, template).await;
    };
    let (tenant, layout, data) = match page.read_index::<HEALTH>(pagination).await {
        Ok(result) => result,
        Err(response) => return *response,
    };
    if let Err(response) = shell.attach(&mut view, &slug, &token, layout) {
        return *response;
    }
    let response = rendering::render(&view, &token, template, data, None);
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}

#[derive(serde::Deserialize)]
struct DetailQuery {}

impl super::shell::ReadQuery for DetailQuery {
    const GET_LOOKUP: crate::models::access::MembershipLookup =
        crate::models::access::MembershipLookup::Standard;

    fn can_defer(query: Option<&str>) -> bool {
        <people::Pagination as super::shell::ReadQuery>::can_defer(query)
    }
}

async fn show(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    (request, headers, RawQuery(query)): (Option<Extension<LocoRequestId>>, HeaderMap, RawQuery),
    token: CsrfToken,
    ReadShellView {
        mut view, deferred, ..
    }: ReadShellView<DetailQuery>,
) -> Response {
    let page = match page::Page::new(&ctx, &session, &token, &view, &slug, request).form_language(
        &headers,
        query.as_deref(),
        &[],
    ) {
        Ok(page) => page,
        Err(_) => return super::administration::presentation_invalid_link(&view, &headers),
    };
    let Some(shell) = deferred else {
        return page.show(&id).await;
    };
    let (tenant, layout, data) = match page.read_show(&id).await {
        Ok(result) => result,
        Err(response) => return *response,
    };
    if let Err(response) = shell.attach(&mut view, &slug, &token, layout) {
        return *response;
    }
    let notice_key = data["care_notice_key"].as_str().map(str::to_owned);
    let response = rendering::render(&view, &token, "people/show.html", data, None);
    page::commit_response(&session, tenant, notice_key, response).await
}

#[derive(serde::Deserialize)]
struct FormPath {
    slug: String,
    id: Option<String>,
}

async fn form(
    State(ctx): State<AppContext>,
    Path(FormPath { slug, id }): Path<FormPath>,
    session: Session<SessionPgPool>,
    (request, headers, RawQuery(query)): (Option<Extension<LocoRequestId>>, HeaderMap, RawQuery),
    token: CsrfToken,
    ReadShellView {
        mut view, deferred, ..
    }: ReadShellView<DetailQuery>,
) -> Response {
    let page = match page::Page::new(&ctx, &session, &token, &view, &slug, request).form_language(
        &headers,
        query.as_deref(),
        &[],
    ) {
        Ok(page) => page,
        Err(_) => return super::administration::presentation_invalid_link(&view, &headers),
    };
    let (tenant, layout, data) = match page.form_data(id.as_deref(), None, None).await {
        Ok(result) => result,
        Err(response) => return *response,
    };
    if let Some(shell) = deferred
        && let Err(response) = shell.attach(&mut view, &slug, &token, layout)
    {
        return *response;
    }
    let response = rendering::render(&view, &token, "people/form.html", data, None);
    page::commit_response(&session, tenant, None, response).await
}

async fn create(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    (request, headers, RawQuery(query)): (Option<Extension<LocoRequestId>>, HeaderMap, RawQuery),
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<Vec<(String, String)>>,
) -> Response {
    let page = match page::Page::new(&ctx, &session, &token, &view, &slug, request).form_language(
        &headers,
        query.as_deref(),
        &draft,
    ) {
        Ok(page) => page,
        Err(_) => return super::administration::presentation_invalid_link(&view, &headers),
    };
    page.save(None, draft.into_iter().collect()).await
}

async fn update(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    (request, headers, RawQuery(query)): (Option<Extension<LocoRequestId>>, HeaderMap, RawQuery),
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<Vec<(String, String)>>,
) -> Response {
    let page = match page::Page::new(&ctx, &session, &token, &view, &slug, request).form_language(
        &headers,
        query.as_deref(),
        &draft,
    ) {
        Ok(page) => page,
        Err(_) => return super::administration::presentation_invalid_link(&view, &headers),
    };
    page.save(Some(&id), draft.into_iter().collect()).await
}
