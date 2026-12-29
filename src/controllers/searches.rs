use crate::controllers::shell::{ReadQuery, ReadShellView, ShellData, start_page};
use crate::{
    controllers::medications::{
        authentication_error, begin, operation_error, request_id, unavailable,
    },
    models::care::{global_search, report_pdf},
};
use axum::{
    Extension,
    extract::Query,
    http::{HeaderMap, Method, header},
    response::IntoResponse,
};
use axum_csrf::CsrfToken;
use axum_session::Session;
use axum_session_sqlx::SessionPgPool;
use chrono::Utc;
use loco_rs::controller::middleware::request_id::LocoRequestId;
use loco_rs::prelude::*;
use serde::Deserialize;
use serde_json::json;

#[derive(Default, Deserialize)]
struct SearchQuery {
    q: Option<String>,
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/households")
        .add("/{slug}/search", get(show))
        .add("/{slug}/search.json", get(json_results))
        .add("/{slug}/search/labels.json", get(json_labels))
}

impl ReadQuery for SearchQuery {
    const GET_LOOKUP: crate::models::access::MembershipLookup =
        crate::models::access::MembershipLookup::Standard;
}

fn translations(headers: &HeaderMap) -> Option<(&'static str, &'static serde_json::Value)> {
    let locale = report_pdf::locale(
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("en"),
    );

    Some((locale, report_pdf::shared_translations(locale).ok()?))
}

async fn show(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    (headers, token): (HeaderMap, CsrfToken),
    ReadShellView {
        mut view,
        filters: input,
        deferred,
        ..
    }: ReadShellView<SearchQuery>,
) -> Response {
    let id = request_id(request);
    let Some((locale, labels)) = translations(&headers) else {
        return unavailable();
    };
    let query = input.q.unwrap_or_default().trim().to_owned();
    let (tenant, results) = if let Some(shell) = deferred {
        let page = match start_page(&ctx, &session, &slug, id).await {
            Ok(page) => page,
            Err(response) => return *response,
        };
        let today = Utc::now()
            .with_timezone(&page.principal.time_zone())
            .date_naive();
        let (results, identity) =
            match global_search::html_page(&page, &slug, &query, labels, locale, today).await {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            };
        let (tenant, layout) = ShellData::from_page(page, identity);
        if let Err(response) = shell.attach(&mut view, &slug, &token, layout) {
            return *response;
        }
        (tenant, results)
    } else {
        let (principal, tenant) = match begin(&ctx, &session, &slug, &id).await {
            Ok(value) => value,
            Err(error) => return authentication_error(error),
        };
        let today = Utc::now()
            .with_timezone(&principal.time_zone())
            .date_naive();
        let results = if query.is_empty() {
            Vec::new()
        } else {
            match global_search::query(&tenant, &slug, &query, labels, locale, today).await {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            }
        };
        (tenant, results)
    };
    let mut data = super::medications::rendering::appearance_context();
    data["title"] = labels["global_search"]["page_title"].clone();
    data["lang"] = json!(locale);
    data["labels"] = labels.clone();
    data["slug"] = json!(slug);
    data["query"] = json!(query);
    data["results"] = json!(results);
    let response = match format::render().view(&view, "searches/show.html", data) {
        Ok(response) => (token, [(header::CACHE_CONTROL, "no-store")], response).into_response(),
        Err(_) => unavailable(),
    };
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}

async fn json_results(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    (headers, method): (HeaderMap, Method),
    Query(input): Query<SearchQuery>,
) -> Response {
    let id = request_id(request);
    let Some((locale, labels)) = translations(&headers) else {
        return unavailable();
    };
    let query = input.q.unwrap_or_default();
    let (tenant, read) = if method == Method::GET {
        let page = match start_page(&ctx, &session, &slug, id).await {
            Ok(page) => page,
            Err(response) => return *response,
        };
        let today = Utc::now()
            .with_timezone(&page.principal.time_zone())
            .date_naive();
        let read = global_search::json_page(&page, &slug, &query, labels, locale, today).await;
        (page.tenant, read)
    } else {
        let (principal, tenant) = match begin(&ctx, &session, &slug, &id).await {
            Ok(value) => value,
            Err(error) => return authentication_error(error),
        };
        let today = Utc::now()
            .with_timezone(&principal.time_zone())
            .date_naive();
        let read = global_search::query(&tenant, &slug, &query, labels, locale, today).await;
        (tenant, read)
    };
    let results = match read {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    (
        [(header::CACHE_CONTROL, "no-store")],
        axum::Json(json!({"results": results})),
    )
        .into_response()
}

async fn json_labels(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    (headers, method): (HeaderMap, Method),
) -> Response {
    let id = request_id(request);
    let tenant = if method == Method::GET {
        let page = match start_page(&ctx, &session, &slug, id).await {
            Ok(page) => page,
            Err(response) => return *response,
        };
        if let Err(error) = page.recheck().await {
            return operation_error(error);
        }
        page.tenant
    } else {
        match begin(&ctx, &session, &slug, &id).await {
            Ok((_, tenant)) => tenant,
            Err(error) => return authentication_error(error),
        }
    };
    let Some((locale, labels)) = translations(&headers) else {
        return unavailable();
    };
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    (
        [(header::CACHE_CONTROL, "no-store")],
        axum::Json(json!({"locale": locale, "labels": labels["global_search"]})),
    )
        .into_response()
}
