use super::*;
use crate::models::care::{health_events, people::Pagination};
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct ListQuery {
    page: Option<i64>,
    per_page: Option<i64>,
    updated_since: Option<String>,
    #[serde(default)]
    include_entries: bool,
}

#[derive(Deserialize)]
pub(super) struct ShowQuery {
    #[serde(default)]
    include_entries: bool,
}

fn operation(error: OperationError) -> response::Failure {
    match error {
        OperationError::Validation { details } if details["status"] == 400 => {
            response::Failure::bad_request("Invalid request body")
        }
        error => response::operation(error),
    }
}

pub(super) async fn index(
    State(ctx): State<AppContext>,
    ApiPath(household_id): ApiPath<i64>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    query: std::result::Result<
        axum::extract::Query<ListQuery>,
        axum::extract::rejection::QueryRejection,
    >,
) -> Response {
    let request_id = request.map_or_else(
        || uuid::Uuid::new_v4().to_string(),
        |Extension(id)| id.get().to_owned(),
    );
    let (principal, tenant) = match begin(&ctx, &headers, household_id, &request_id).await {
        Ok(value) => value,
        Err(error) => return response::error(error, &request_id),
    };
    let reply = match query {
        Ok(axum::extract::Query(query)) => health_events::list(
            &tenant,
            Pagination {
                page: query.page,
                per_page: query.per_page,
                updated_since: query.updated_since,
            },
        )
        .await
        .map(|mut body| {
            if !query.include_entries {
                for event in &mut body.data {
                    event.entries.clear();
                }
            }
            (StatusCode::OK, body, None)
        })
        .map_err(operation),
        Err(_) => Err(response::Failure::validation("Invalid pagination")),
    };
    finish_typed(
        tenant,
        principal.provenance(),
        audit::RequestAudit::health_event("GET", "index"),
        reply,
        &request_id,
    )
    .await
}

pub(super) async fn show(
    State(ctx): State<AppContext>,
    ApiPath((household_id, id)): ApiPath<(i64, String)>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    query: std::result::Result<
        axum::extract::Query<ShowQuery>,
        axum::extract::rejection::QueryRejection,
    >,
) -> Response {
    let request_id = request.map_or_else(
        || uuid::Uuid::new_v4().to_string(),
        |Extension(id)| id.get().to_owned(),
    );
    let (principal, tenant) = match begin(&ctx, &headers, household_id, &request_id).await {
        Ok(value) => value,
        Err(error) => return response::error(error, &request_id),
    };
    let reply = match query {
        Ok(axum::extract::Query(query)) => health_events::read(&tenant, &id)
            .await
            .map(|(mut body, etag)| {
                if !query.include_entries {
                    body.data.entries.clear();
                }
                (StatusCode::OK, body, Some(etag))
            })
            .map_err(operation),
        Err(_) => Err(response::Failure::validation(
            "include_entries must be a boolean",
        )),
    };
    finish_typed(
        tenant,
        principal.provenance(),
        audit::RequestAudit::health_event("GET", "show"),
        reply,
        &request_id,
    )
    .await
}

pub(super) async fn create(
    State(ctx): State<AppContext>,
    ApiPath(household_id): ApiPath<i64>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    body: std::result::Result<AxumJson<Value>, JsonRejection>,
) -> Response {
    mutate(ctx, household_id, None, headers, request, body, "POST").await
}

pub(super) async fn update(
    State(ctx): State<AppContext>,
    ApiPath((household_id, id)): ApiPath<(i64, String)>,
    method: axum::http::Method,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    body: std::result::Result<AxumJson<Value>, JsonRejection>,
) -> Response {
    mutate(
        ctx,
        household_id,
        Some(id),
        headers,
        request,
        body,
        if method == axum::http::Method::PUT {
            "PUT"
        } else {
            "PATCH"
        },
    )
    .await
}

async fn mutate(
    ctx: AppContext,
    household_id: i64,
    id: Option<String>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    body: std::result::Result<AxumJson<Value>, JsonRejection>,
    method: &'static str,
) -> Response {
    let request_id = request.map_or_else(
        || uuid::Uuid::new_v4().to_string(),
        |Extension(id)| id.get().to_owned(),
    );
    let (principal, tenant) = match begin(&ctx, &headers, household_id, &request_id).await {
        Ok(value) => value,
        Err(error) => return response::error(error, &request_id),
    };
    let savepoint = match tenant.transaction().begin().await {
        Ok(value) => value,
        Err(_) => return response::error(response::unavailable(), &request_id),
    };
    let result = match body {
        Ok(AxumJson(body)) => health_events::mutate(
            &tenant,
            id.as_deref(),
            health_events::HealthInput::from_api(
                &body,
                id.as_deref(),
                headers.get("if-match").and_then(|v| v.to_str().ok()),
            ),
            principal.provenance(),
        )
        .await
        .map(|(mut body, etag)| {
            body.data.entries.clear();
            (
                if id.is_some() {
                    StatusCode::OK
                } else {
                    StatusCode::CREATED
                },
                body,
                Some(etag),
            )
        })
        .map_err(operation),
        Err(_) => Err(response::Failure::bad_request("Invalid JSON request body")),
    };
    let saved = if result.is_ok() {
        savepoint.commit().await
    } else {
        savepoint.rollback().await
    };
    if saved.is_err() {
        return response::error(response::unavailable(), &request_id);
    }
    finish_typed(
        tenant,
        principal.provenance(),
        audit::RequestAudit::health_event(method, if id.is_some() { "update" } else { "create" }),
        result,
        &request_id,
    )
    .await
}
