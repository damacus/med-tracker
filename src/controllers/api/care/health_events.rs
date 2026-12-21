use super::*;
use crate::models::care::{
    doses,
    health_events::{self, HealthEventListFilter, ai_summary, entries, links},
    people::Pagination,
};
use crate::views::{
    DataResponse,
    health_events::{HealthEventRelationKind, HealthEventResponse},
};
use axum::body::Bytes;
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct HealthEventQuery {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    pub updated_since: Option<String>,
    pub person_id: Option<String>,
    pub status: Option<String>,
    pub event_kind: Option<String>,
    pub condition_id: Option<String>,
    pub q: Option<String>,
    #[serde(default)]
    include_care_actions: bool,
    #[serde(default)]
    include_entries: bool,
    #[serde(default)]
    include_details: bool,
}

#[derive(Deserialize)]
pub(super) struct ShowQuery {
    #[serde(default)]
    include_care_actions: bool,
    #[serde(default)]
    include_entries: bool,
    #[serde(default)]
    include_details: bool,
}

fn operation(error: OperationError) -> response::Failure {
    match error {
        OperationError::Validation { details } if details["status"] == 400 => {
            response::Failure::bad_request("Invalid request body")
        }
        error => response::operation(error),
    }
}

fn if_match(headers: &HeaderMap) -> Option<&str> {
    headers.get("if-match").and_then(|v| v.to_str().ok())
}

fn mutation_response(
    (mut body, etag): (HealthEventResponse, String),
) -> (StatusCode, HealthEventResponse, Option<String>) {
    for entry in &mut body.data.entries {
        entry.care_action = None;
    }
    (StatusCode::OK, body, Some(etag))
}

pub(super) async fn index(
    State(ctx): State<AppContext>,
    ApiPath(household_id): ApiPath<i64>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    query: std::result::Result<
        axum::extract::Query<HealthEventQuery>,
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
        Ok(axum::extract::Query(q)) => health_events::list(
            &tenant,
            HealthEventListFilter {
                person_id: q.person_id,
                status: q.status,
                event_kind: q.event_kind,
                condition_id: q.condition_id,
                q: q.q,
            },
            Pagination {
                page: q.page,
                per_page: q.per_page,
                updated_since: q.updated_since,
            },
        )
        .await
        .map(|body| {
            let data = body
                .data
                .into_iter()
                .map(|event| {
                    event.for_api(q.include_entries, q.include_details, q.include_care_actions)
                })
                .collect();
            (
                StatusCode::OK,
                crate::views::PaginatedResponse {
                    data,
                    meta: body.meta,
                },
                None,
            )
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
            .map(|(body, etag)| {
                let data = body.data.for_api(
                    query.include_entries,
                    query.include_details,
                    query.include_care_actions,
                );
                (StatusCode::OK, DataResponse { data }, Some(etag))
            })
            .map_err(operation),
        Err(_) => Err(response::Failure::validation(
            "include_entries and include_details must be booleans",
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
            health_events::HealthInput::from_api(&body, id.as_deref(), if_match(&headers)),
            principal.provenance(),
        )
        .await
        .map(|(body, etag)| {
            let data = body.data.for_api(false, false, false);
            (
                if id.is_some() {
                    StatusCode::OK
                } else {
                    StatusCode::CREATED
                },
                DataResponse { data },
                Some(etag),
            )
        })
        .map_err(|err| {
            let mut failure = operation(err);
            if id.is_some() && failure.status == StatusCode::PRECONDITION_REQUIRED {
                failure.status = StatusCode::CONFLICT;
            }
            failure
        }),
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

pub(super) async fn close(
    State(ctx): State<AppContext>,
    ApiPath((household_id, id)): ApiPath<(i64, String)>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    body: Bytes,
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
    let parsed_body = if body.is_empty() {
        Ok(None)
    } else {
        serde_json::from_slice::<Value>(&body).map(Some)
    };
    let result = match parsed_body {
        Ok(val) => health_events::mutate(
            &tenant,
            Some(&id),
            health_events::HealthInput::close_from_api(val.as_ref(), &id, if_match(&headers)),
            principal.provenance(),
        )
        .await
        .map(mutation_response)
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
        audit::RequestAudit::health_event("POST", "update"),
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
    let expected = if_match(&headers)
        .filter(|val| !val.is_empty())
        .map(str::to_owned);
    let result = health_events::mutate(
        &tenant,
        Some(&id),
        Ok(health_events::HealthInput::delete(&id, expected)),
        principal.provenance(),
    )
    .await
    .map(|_| (StatusCode::NO_CONTENT, json!({}), None))
    .map_err(operation);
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
        audit::RequestAudit::health_event("DELETE", "destroy"),
        result,
        &request_id,
    )
    .await
}

pub(super) async fn entries_index(
    State(ctx): State<AppContext>,
    ApiPath((household_id, event_id)): ApiPath<(i64, String)>,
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
    let reply = entries::list(&tenant, &event_id)
        .await
        .map(|mut body| {
            for entry in &mut body.data {
                entry.care_action = None;
            }
            (StatusCode::OK, body, None)
        })
        .map_err(operation);
    finish_typed(
        tenant,
        principal.provenance(),
        audit::RequestAudit::health_event("GET", "show"),
        reply,
        &request_id,
    )
    .await
}

pub(super) async fn entries_create(
    State(ctx): State<AppContext>,
    ApiPath((household_id, event_id)): ApiPath<(i64, String)>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    body: std::result::Result<AxumJson<Value>, JsonRejection>,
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
        Ok(AxumJson(body)) => match entries::parse_api_body(&body, true) {
            Ok(attrs) => entries::create(&tenant, &event_id, None, attrs, principal.provenance())
                .await
                .map(|(_, body, etag)| (StatusCode::CREATED, body, Some(etag)))
                .map_err(operation),
            Err(err) => Err(operation(err)),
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
        audit::RequestAudit::health_event("POST", "create"),
        result,
        &request_id,
    )
    .await
}

pub(super) async fn entries_update(
    State(ctx): State<AppContext>,
    ApiPath((household_id, event_id, entry_id)): ApiPath<(i64, String, String)>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    body: std::result::Result<AxumJson<Value>, JsonRejection>,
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
        Ok(AxumJson(body)) => match entries::parse_api_body(&body, false) {
            Ok(attrs) => {
                let selected_action = attrs.care_action.is_some();
                entries::update(
                    &tenant,
                    &event_id,
                    &entry_id,
                    None,
                    if_match(&headers),
                    attrs,
                    principal.provenance(),
                )
                .await
                .map(|(_, mut body, etag, _)| {
                    if !selected_action {
                        body.data.care_action = None;
                    }
                    (StatusCode::OK, body, Some(etag))
                })
                .map_err(operation)
            }
            Err(err) => Err(operation(err)),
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
        audit::RequestAudit::health_event("PATCH", "update"),
        result,
        &request_id,
    )
    .await
}

pub(super) async fn entries_delete(
    State(ctx): State<AppContext>,
    ApiPath((household_id, event_id, entry_id)): ApiPath<(i64, String, String)>,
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
    let result = entries::delete(
        &tenant,
        &event_id,
        &entry_id,
        None,
        if_match(&headers),
        principal.provenance(),
    )
    .await
    .map(mutation_response)
    .map_err(operation);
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
        audit::RequestAudit::health_event("DELETE", "destroy"),
        result,
        &request_id,
    )
    .await
}

pub(super) async fn dose_links_create(
    State(ctx): State<AppContext>,
    ApiPath((household_id, event_id)): ApiPath<(i64, String)>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    body: std::result::Result<AxumJson<Value>, JsonRejection>,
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
        Ok(AxumJson(body)) => {
            let obj = body
                .as_object()
                .filter(|o| o.len() == 1)
                .and_then(|o| o.get("health_event_dose_link"))
                .and_then(Value::as_object);
            let Some(fields) = obj else {
                let _ = savepoint.rollback().await;
                return finish_typed::<Value>(
                    tenant,
                    principal.provenance(),
                    audit::RequestAudit::health_event("POST", "create"),
                    Err(response::Failure::bad_request("Invalid request body")),
                    &request_id,
                )
                .await;
            };
            if fields
                .keys()
                .any(|k| !matches!(k.as_str(), "medication_take_id" | "entry_id" | "reason"))
            {
                Err(response::Failure::fields(json!({
                    "health_event_dose_link": ["contains unsupported fields"]
                })))
            } else {
                match fields.get("medication_take_id").and_then(Value::as_str) {
                    Some(take_id) if doses::valid_identifier(take_id) => {
                        let entry_id = fields
                            .get("entry_id")
                            .and_then(Value::as_str)
                            .filter(|s| doses::valid_identifier(s));
                        let reason = fields
                            .get("reason")
                            .and_then(Value::as_str)
                            .map(str::to_owned);
                        links::create_dose_link(
                            &tenant,
                            &event_id,
                            None,
                            if_match(&headers),
                            links::DoseLinkInput {
                                medication_take_id: take_id,
                                entry_id,
                                reason,
                            },
                            principal.provenance(),
                        )
                        .await
                        .map(|(_, body, etag)| (StatusCode::CREATED, body, Some(etag)))
                        .map_err(operation)
                    }
                    _ => Err(response::Failure::fields(json!({
                        "medication_take_id": ["is invalid"]
                    }))),
                }
            }
        }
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
        audit::RequestAudit::health_event("POST", "create"),
        result,
        &request_id,
    )
    .await
}

pub(super) async fn dose_links_delete(
    State(ctx): State<AppContext>,
    ApiPath((household_id, event_id, link_id)): ApiPath<(i64, String, String)>,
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
    let result = links::delete_dose_link(
        &tenant,
        &event_id,
        &link_id,
        None,
        if_match(&headers),
        principal.provenance(),
    )
    .await
    .map(mutation_response)
    .map_err(operation);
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
        audit::RequestAudit::health_event("DELETE", "destroy"),
        result,
        &request_id,
    )
    .await
}

pub(super) async fn conditions_create(
    State(ctx): State<AppContext>,
    ApiPath((household_id, event_id)): ApiPath<(i64, String)>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    body: std::result::Result<AxumJson<Value>, JsonRejection>,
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
        Ok(AxumJson(body)) => {
            let fields = body
                .as_object()
                .filter(|o| o.len() == 1)
                .and_then(|o| o.get("health_event_condition"))
                .and_then(Value::as_object);
            match fields {
                None => Err(response::Failure::bad_request("Invalid request body")),
                Some(fields)
                    if fields
                        .keys()
                        .any(|k| !matches!(k.as_str(), "condition_id" | "notes")) =>
                {
                    Err(response::Failure::fields(json!({
                        "health_event_condition": ["contains unsupported fields"]
                    })))
                }
                Some(fields) => match fields.get("condition_id").and_then(Value::as_str) {
                    Some(cond_id) if doses::valid_identifier(cond_id) => {
                        let notes = fields
                            .get("notes")
                            .and_then(Value::as_str)
                            .map(str::to_owned);
                        links::link_condition(
                            &tenant,
                            &event_id,
                            None,
                            if_match(&headers),
                            cond_id,
                            notes,
                            principal.provenance(),
                        )
                        .await
                        .map(|(_, body, etag)| (StatusCode::CREATED, body, Some(etag)))
                        .map_err(operation)
                    }
                    _ => Err(response::Failure::fields(json!({
                        "condition_id": ["is invalid"]
                    }))),
                },
            }
        }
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
        audit::RequestAudit::health_event("POST", "create"),
        result,
        &request_id,
    )
    .await
}

pub(super) async fn conditions_delete(
    State(ctx): State<AppContext>,
    ApiPath((household_id, event_id, condition_id)): ApiPath<(i64, String, String)>,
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
    let result = links::unlink_condition(
        &tenant,
        &event_id,
        &condition_id,
        None,
        if_match(&headers),
        principal.provenance(),
    )
    .await
    .map(mutation_response)
    .map_err(operation);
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
        audit::RequestAudit::health_event("DELETE", "destroy"),
        result,
        &request_id,
    )
    .await
}

pub(super) async fn relations_create(
    State(ctx): State<AppContext>,
    ApiPath((household_id, event_id)): ApiPath<(i64, String)>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    body: std::result::Result<AxumJson<Value>, JsonRejection>,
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
        Ok(AxumJson(body)) => {
            let fields = body
                .as_object()
                .filter(|o| o.len() == 1)
                .and_then(|o| o.get("health_event_relation"))
                .and_then(Value::as_object);
            match fields {
                None => Err(response::Failure::bad_request("Invalid request body")),
                Some(fields)
                    if fields.keys().any(|k| {
                        !matches!(k.as_str(), "related_health_event_id" | "relation_kind")
                    }) =>
                {
                    Err(response::Failure::fields(json!({
                        "health_event_relation": ["contains unsupported fields"]
                    })))
                }
                Some(fields) => {
                    let rel_id = fields
                        .get("related_health_event_id")
                        .and_then(Value::as_str);
                    let kind = match fields.get("relation_kind") {
                        None => Some(HealthEventRelationKind::Related),
                        Some(Value::String(s)) => HealthEventRelationKind::parse(s),
                        Some(_) => None,
                    };
                    match (rel_id, kind) {
                        (Some(rid), Some(rk)) if doses::valid_identifier(rid) => {
                            links::link_relation(
                                &tenant,
                                &event_id,
                                None,
                                if_match(&headers),
                                rid,
                                rk,
                                principal.provenance(),
                            )
                            .await
                            .map(|(_, body, etag)| (StatusCode::CREATED, body, Some(etag)))
                            .map_err(operation)
                        }
                        _ => Err(response::Failure::fields(json!({
                            "health_event_relation": ["is invalid"]
                        }))),
                    }
                }
            }
        }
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
        audit::RequestAudit::health_event("POST", "create"),
        result,
        &request_id,
    )
    .await
}

pub(super) async fn relations_delete(
    State(ctx): State<AppContext>,
    ApiPath((household_id, event_id, related_id)): ApiPath<(i64, String, String)>,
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
    let result = links::unlink_relation(
        &tenant,
        &event_id,
        &related_id,
        None,
        if_match(&headers),
        principal.provenance(),
    )
    .await
    .map(mutation_response)
    .map_err(operation);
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
        audit::RequestAudit::health_event("DELETE", "destroy"),
        result,
        &request_id,
    )
    .await
}

pub(super) async fn ai_summary_show(
    State(ctx): State<AppContext>,
    ApiPath((household_id, event_id)): ApiPath<(i64, String)>,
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
    let reply = ai_summary::read(&tenant, ctx.config.settings.as_ref(), &event_id)
        .await
        .map(|body| (StatusCode::OK, body, None))
        .map_err(operation);
    finish_typed(
        tenant,
        principal.provenance(),
        audit::RequestAudit::ai_health_summary("GET", "show"),
        reply,
        &request_id,
    )
    .await
}

pub(super) async fn ai_summary_create(
    State(ctx): State<AppContext>,
    ApiPath((household_id, event_id)): ApiPath<(i64, String)>,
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
    let scope = tenant.scope().clone();
    if tenant.rollback().await.is_err() {
        return response::error(response::unavailable(), &request_id);
    }
    let generated = ai_summary::generate(
        &ctx.db,
        &scope,
        ctx.config.settings.as_ref(),
        &event_id,
        None,
        principal.provenance(),
    )
    .await;
    let (principal, tenant) = match begin(&ctx, &headers, household_id, &request_id).await {
        Ok(value) => value,
        Err(error) => return response::error(error, &request_id),
    };
    let reply = generated
        .map(|body| (StatusCode::OK, body, None))
        .map_err(operation);
    finish_typed(
        tenant,
        principal.provenance(),
        audit::RequestAudit::ai_health_summary("POST", "create"),
        reply,
        &request_id,
    )
    .await
}
