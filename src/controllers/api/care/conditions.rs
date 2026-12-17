use super::*;
use crate::models::care::conditions::{self, ConditionListFilter};
use crate::models::care::people::Pagination;
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct ConditionQuery {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    pub updated_since: Option<String>,
    pub person_id: Option<String>,
    pub activity_status: Option<String>,
}

pub(super) async fn index(
    State(ctx): State<AppContext>,
    ApiPath(household_id): ApiPath<i64>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    query: std::result::Result<
        axum::extract::Query<ConditionQuery>,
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
        Ok(axum::extract::Query(q)) => conditions::list(
            &tenant,
            ConditionListFilter {
                person_id: q.person_id,
                activity_status: q.activity_status,
            },
            Pagination {
                page: q.page,
                per_page: q.per_page,
                updated_since: q.updated_since,
            },
        )
        .await
        .map(|body| (StatusCode::OK, body, None))
        .map_err(response::operation),
        Err(_) => Err(response::Failure::validation("Invalid query parameters")),
    };
    finish_typed(
        tenant,
        principal.provenance(),
        audit::RequestAudit::condition("GET", "index"),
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
) -> Response {
    let request_id = request.map_or_else(
        || uuid::Uuid::new_v4().to_string(),
        |Extension(id)| id.get().to_owned(),
    );
    let (principal, tenant) = match begin(&ctx, &headers, household_id, &request_id).await {
        Ok(value) => value,
        Err(error) => return response::error(error, &request_id),
    };
    let reply = conditions::read(&tenant, &id)
        .await
        .map(|(body, etag)| (StatusCode::OK, body, Some(etag)))
        .map_err(response::operation);
    finish_typed(
        tenant,
        principal.provenance(),
        audit::RequestAudit::condition("GET", "show"),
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
        Ok(AxumJson(body)) => match conditions::parse_api_body(&body, id.is_none()) {
            Ok(attrs) => {
                if let Some(id) = id.as_deref() {
                    conditions::update(
                        &tenant,
                        id,
                        headers.get("if-match").and_then(|v| v.to_str().ok()),
                        attrs,
                        principal.provenance(),
                    )
                    .await
                    .map(|(_, body, etag, _)| (StatusCode::OK, body, Some(etag)))
                    .map_err(response::operation)
                } else {
                    conditions::create(&tenant, attrs, principal.provenance())
                        .await
                        .map(|(_, body, etag)| (StatusCode::CREATED, body, Some(etag)))
                        .map_err(response::operation)
                }
            }
            Err(err) => Err(response::operation(err)),
        },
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
        audit::RequestAudit::condition(method, if id.is_some() { "update" } else { "create" }),
        result,
        &request_id,
    )
    .await
}

pub(super) async fn delete(
    State(ctx): State<AppContext>,
    ApiPath((household_id, id)): ApiPath<(i64, String)>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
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
    let result = conditions::delete(
        &tenant,
        &id,
        headers.get("if-match").and_then(|v| v.to_str().ok()),
        principal.provenance(),
    )
    .await
    .map(|_| (StatusCode::NO_CONTENT, json!({}), None))
    .map_err(response::operation);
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
        audit::RequestAudit::condition("DELETE", "destroy"),
        result,
        &request_id,
    )
    .await
}
