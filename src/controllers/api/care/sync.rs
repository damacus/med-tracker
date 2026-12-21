use super::administration::{complete_typed, key, request_id, store};
use super::*;
use crate::models::care::{
    dose_occurrences,
    locations::{self as ledger, KeyedResponse, SavedResponse},
    sync,
};
use crate::views::{DataResponse, sync::AppliedBatch};
use axum::extract::{Query, rejection::QueryRejection};

type BatchMutation = response::MutationBody<DataResponse<AppliedBatch>>;

#[derive(serde::Deserialize)]
pub(super) struct ChangeQuery {
    cursor: Option<String>,
    #[serde(default)]
    measurements: bool,
    #[serde(default)]
    measurement_catalogue: bool,
    #[serde(default)]
    include_details: bool,
}

#[derive(serde::Deserialize)]
pub(super) struct SnapshotQuery {
    #[serde(default)]
    include_care_actions: bool,
    #[serde(default)]
    measurements: bool,
    #[serde(default)]
    measurement_catalogue: bool,
    #[serde(default)]
    include_details: bool,
}
pub(super) async fn changes(
    State(ctx): State<AppContext>,
    ApiPath(household_id): ApiPath<i64>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    query: std::result::Result<Query<ChangeQuery>, QueryRejection>,
) -> Response {
    let request_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &headers, household_id, &request_id).await {
        Ok(value) => value,
        Err(error) => return response::error(error, &request_id),
    };
    let result = match query {
        Ok(Query(ChangeQuery {
            cursor: Some(cursor),
            measurements,
            measurement_catalogue,
            include_details,
        })) => sync::changes(
            &tenant,
            &cursor,
            measurements,
            measurement_catalogue,
            include_details,
        )
        .await
        .map(|body| (StatusCode::OK, response::MutationBody::Resource(body), None))
        .or_else(|error| Ok(error_reply(error, &request_id))),
        Ok(Query(ChangeQuery { cursor: None, .. })) => Ok((
            StatusCode::BAD_REQUEST,
            error_body("bad_request", "cursor is required", &request_id),
            None,
        )),
        Err(_) => Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            error_body(
                "unprocessable_content",
                "cursor must be ISO8601",
                &request_id,
            ),
            None,
        )),
    };
    finish_typed(
        tenant,
        principal.provenance(),
        audit::RequestAudit::sync("GET", "changes"),
        result,
        &request_id,
    )
    .await
}
pub(super) async fn snapshot(
    State(ctx): State<AppContext>,
    ApiPath(household_id): ApiPath<i64>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    query: std::result::Result<Query<SnapshotQuery>, QueryRejection>,
) -> Response {
    let request_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &headers, household_id, &request_id).await {
        Ok(value) => value,
        Err(error) => return response::error(error, &request_id),
    };
    let (measurements, measurement_catalogue, include_details, include_care_actions) = match query {
        Ok(Query(query)) => (
            query.measurements,
            query.measurement_catalogue,
            query.include_details,
            query.include_care_actions,
        ),
        Err(_) => {
            return finish_typed(
                tenant,
                principal.provenance(),
                audit::RequestAudit::sync("GET", "snapshot"),
                Ok((
                    StatusCode::UNPROCESSABLE_ENTITY,
                    error_body::<DataResponse<Value>>(
                        "unprocessable_content",
                        "measurements must be a boolean",
                        &request_id,
                    ),
                    None,
                )),
                &request_id,
            )
            .await;
        }
    };
    let measurement_write = if measurements {
        match principal.can_submit_sync_batch(&tenant).await {
            Ok(write) => Some(write),
            Err(error) => return response::error(response::authentication(error), &request_id),
        }
    } else {
        None
    };
    let result = sync::snapshot(
        &tenant,
        principal.time_zone(),
        measurement_write,
        measurement_catalogue,
        include_details,
        include_care_actions,
    )
    .await
    .map(|mut snapshot| {
        let etags: std::collections::HashMap<_, _> = snapshot
            .takes
            .iter()
            .map(|take| (take.portable_id.as_str(), projection::take_etag(take)))
            .collect();
        for row in snapshot.body.data["records"]["medication_takes"]
            .as_array_mut()
            .into_iter()
            .flatten()
        {
            if let Some(etag) = row["portable_id"].as_str().and_then(|id| etags.get(id)) {
                row["etag"] = json!(etag);
            }
        }
        (
            StatusCode::OK,
            response::MutationBody::Resource(snapshot.body),
            None,
        )
    })
    .or_else(|error| Ok(error_reply(error, &request_id)));
    finish_typed(
        tenant,
        principal.provenance(),
        audit::RequestAudit::sync("GET", "snapshot"),
        result,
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
    let request_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &headers, household_id, &request_id).await {
        Ok(value) => value,
        Err(error) => return response::error(error, &request_id),
    };
    let result = process(&ctx, &tenant, &principal, &headers, body).await;
    complete_typed(
        tenant,
        &principal,
        audit::RequestAudit::sync("POST", "create"),
        result,
        &request_id,
    )
    .await
}
async fn process(
    ctx: &AppContext,
    tenant: &TenantTransaction,
    principal: &ValidatedPrincipal,
    headers: &HeaderMap,
    body: std::result::Result<AxumJson<Value>, JsonRejection>,
) -> std::result::Result<(StatusCode, BatchMutation, Option<String>, bool), response::Failure> {
    let AxumJson(body) =
        body.map_err(|_| response::Failure::bad_request("Invalid JSON request body"))?;
    if let Err(error) = sync::lock_batch(tenant, &body).await {
        let (status, reply, etag) = error_reply(error, &tenant.scope().request_id);
        return Ok((status, reply, etag, false));
    }
    let path = format!(
        "/api/v1/households/{}/sync/batches",
        tenant.scope().household_id
    );
    let key = key(headers);
    if let Some(key) = key {
        match ledger::lookup(tenant, key, "POST", &path, &body)
            .await
            .map_err(response::operation)?
        {
            KeyedResponse::New => {}
            KeyedResponse::Conflict => {
                return Err(response::operation(OperationError::Conflict {
                    code: "idempotency_key_reused".into(),
                    details: json!({"message":"Idempotency key has already been used for a different request"}),
                }));
            }
            KeyedResponse::Replay(saved) => {
                let status = StatusCode::from_u16(
                    u16::try_from(saved.response_status).map_err(|_| response::unavailable())?,
                )
                .map_err(|_| response::unavailable())?;
                if status.is_success() {
                    sync::authorize_replay(
                        tenant,
                        &body,
                        &saved.response_body,
                        saved.response_headers["x-request-id"].as_str(),
                        principal.provenance(),
                    )
                    .await
                    .map_err(response::operation)?;
                } else {
                    sync::authorize_error_replay(tenant, &body)
                        .await
                        .map_err(response::operation)?;
                }
                let mut reply = saved.response_body;
                if let Some(error) = reply.get_mut("error").and_then(Value::as_object_mut) {
                    error.insert("request_id".into(), json!(tenant.scope().request_id));
                }
                return Ok((status, BatchMutation::Replay(reply), None, true));
            }
        }
    }
    let secret = if body["batch"]["operations"]
        .as_array()
        .is_some_and(|operations| {
            operations
                .iter()
                .any(|operation| operation["resource_type"] == "medication_dose_occurrence")
        }) {
        Some(
            dose_occurrences::configured_signing_key(ctx.config.settings.as_ref())
                .map_err(response::operation)?,
        )
    } else {
        None
    };
    let savepoint = tenant
        .transaction()
        .begin()
        .await
        .map_err(|_| response::unavailable())?;
    let result = dose_occurrences::with_dashboard_timezone(
        principal.time_zone(),
        Box::pin(sync::apply(
            tenant,
            &body,
            principal.time_zone(),
            secret.as_ref(),
            principal.provenance(),
        )),
    )
    .await;
    let (status, reply, etag) = match result {
        Ok(mut applied) => {
            for operation in &mut applied.body.data.results {
                let result = &mut operation.result;
                if result.record_type == "MedicationTake"
                    && let Some(take) = applied.takes.iter().find(|take| {
                        result.record_id.as_deref() == Some(take.id.to_string().as_str())
                    })
                {
                    result.etag = Some(projection::take_etag(take));
                }
            }
            savepoint
                .commit()
                .await
                .map_err(|_| response::unavailable())?;
            (
                StatusCode::CREATED,
                BatchMutation::Resource(applied.body),
                None,
            )
        }
        Err(error) => {
            savepoint
                .rollback()
                .await
                .map_err(|_| response::unavailable())?;
            error_reply(error, &tenant.scope().request_id)
        }
    };
    if let Some(key) = key
        && status.as_u16() < 500
        && status != StatusCode::CONFLICT
    {
        store(
            tenant,
            principal,
            SavedResponse {
                key,
                method: "POST",
                path: &path,
                request: &body,
                status: status.as_u16(),
                body: serde_json::to_value(&reply).map_err(|_| response::unavailable())?,
                etag: etag.as_deref(),
            },
        )
        .await?;
    }
    Ok((status, reply, etag, false))
}
fn error_body<T>(code: &str, message: &str, request_id: &str) -> response::MutationBody<T> {
    response::MutationBody::Error(response::ErrorEnvelope::new(
        code, message, request_id, None,
    ))
}
fn error_reply<T>(
    error: OperationError,
    request_id: &str,
) -> (StatusCode, response::MutationBody<T>, Option<String>) {
    match error {
        OperationError::Validation { details } => {
            let status = details["status"]
                .as_u64()
                .and_then(|status| u16::try_from(status).ok())
                .and_then(|status| StatusCode::from_u16(status).ok())
                .unwrap_or(StatusCode::UNPROCESSABLE_ENTITY);
            (
                status,
                error_body(
                    details["code"].as_str().unwrap_or("unprocessable_content"),
                    details["message"]
                        .as_str()
                        .or_else(|| details["error"].as_str())
                        .unwrap_or("Attributes are invalid"),
                    request_id,
                ),
                None,
            )
        }
        OperationError::Conflict { code, details } => (
            match code.as_str() {
                "precondition_required" => StatusCode::PRECONDITION_REQUIRED,
                "stale_version" => StatusCode::PRECONDITION_FAILED,
                _ => StatusCode::CONFLICT,
            },
            error_body(
                &code,
                details["error"]
                    .as_str()
                    .or_else(|| details["message"].as_str())
                    .unwrap_or("Record has changed since it was last read"),
                request_id,
            ),
            None,
        ),
        OperationError::Forbidden => (
            StatusCode::FORBIDDEN,
            error_body(
                "forbidden",
                "You are not authorized to perform this action.",
                request_id,
            ),
            None,
        ),
        OperationError::NotFound => (
            StatusCode::NOT_FOUND,
            error_body("not_found", "Record not found", request_id),
            None,
        ),
        OperationError::Unauthenticated => (
            StatusCode::UNAUTHORIZED,
            error_body("unauthorized", "Authentication required", request_id),
            None,
        ),
        OperationError::Unavailable => (
            StatusCode::SERVICE_UNAVAILABLE,
            error_body(
                "service_unavailable",
                "Service is temporarily unavailable",
                request_id,
            ),
            None,
        ),
    }
}
