use super::*;
use crate::models::{
    care::referrals,
    identity::resource::{HistoryActor, deny_history},
    ids::PersonId,
    profile::{
        personal_history::{self, AccessOutcome, ReadScope},
        validation,
    },
};
use axum::extract::{Query, rejection::QueryRejection};
use uuid::Uuid;

enum Action {
    List(referrals::ListQuery),
    Read(Uuid),
    Create(referrals::CreateInput),
    Update(Uuid, referrals::UpdateInput),
}

pub(super) async fn index(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    request: Option<axum::Extension<LocoRequestId>>,
    query: std::result::Result<Query<referrals::ListQuery>, QueryRejection>,
) -> Response {
    let action = query
        .map(|Query(query)| Action::List(query))
        .map_err(|_| validation("query", "invalid referral filters"));
    run(&ctx, &headers, &request_id(request), None, action, false).await
}

pub(super) async fn show(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    request: Option<axum::Extension<LocoRequestId>>,
    id: std::result::Result<Path<Uuid>, PathRejection>,
) -> Response {
    let action = id
        .map(|Path(id)| Action::Read(id))
        .map_err(|_| OperationError::NotFound);
    run(&ctx, &headers, &request_id(request), None, action, false).await
}

pub(super) async fn create(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    request: Option<axum::Extension<LocoRequestId>>,
    body: std::result::Result<Json<referrals::CreateInput>, JsonRejection>,
) -> Response {
    let action = body
        .map(|Json(input)| Action::Create(input))
        .map_err(|_| validation("body", "invalid referral"));
    run(&ctx, &headers, &request_id(request), None, action, true).await
}

pub(super) async fn update(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    request: Option<axum::Extension<LocoRequestId>>,
    id: std::result::Result<Path<Uuid>, PathRejection>,
    body: std::result::Result<Json<referrals::UpdateInput>, JsonRejection>,
) -> Response {
    let action = id
        .map_err(|_| OperationError::NotFound)
        .and_then(|Path(id)| {
            body.map(|Json(input)| Action::Update(id, input))
                .map_err(|_| validation("body", "invalid referral evidence"))
        });
    run(&ctx, &headers, &request_id(request), None, action, true).await
}

pub(super) async fn person_index(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    request: Option<axum::Extension<LocoRequestId>>,
    path: std::result::Result<Path<i64>, PathRejection>,
    query: std::result::Result<Query<referrals::ListQuery>, QueryRejection>,
) -> Response {
    let Ok(Path(person_id)) = path else {
        return operation(OperationError::NotFound, &request_id(request));
    };
    let action = query
        .map(|Query(query)| Action::List(query))
        .map_err(|_| validation("query", "invalid referral filters"));
    run(
        &ctx,
        &headers,
        &request_id(request),
        Some(PersonId::from_database(person_id)),
        action,
        false,
    )
    .await
}

pub(super) async fn person_show(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    request: Option<axum::Extension<LocoRequestId>>,
    path: std::result::Result<Path<(i64, Uuid)>, PathRejection>,
) -> Response {
    let Ok(Path((person_id, id))) = path else {
        return operation(OperationError::NotFound, &request_id(request));
    };
    let action = Ok(Action::Read(id));
    run(
        &ctx,
        &headers,
        &request_id(request),
        Some(PersonId::from_database(person_id)),
        action,
        false,
    )
    .await
}

pub(super) async fn person_create(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    request: Option<axum::Extension<LocoRequestId>>,
    path: std::result::Result<Path<i64>, PathRejection>,
    body: std::result::Result<Json<referrals::CreateInput>, JsonRejection>,
) -> Response {
    let Ok(Path(person_id)) = path else {
        return operation(OperationError::NotFound, &request_id(request));
    };
    let action = body
        .map(|Json(input)| Action::Create(input))
        .map_err(|_| validation("body", "invalid referral"));
    run(
        &ctx,
        &headers,
        &request_id(request),
        Some(PersonId::from_database(person_id)),
        action,
        true,
    )
    .await
}

pub(super) async fn person_update(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    request: Option<axum::Extension<LocoRequestId>>,
    path: std::result::Result<Path<(i64, Uuid)>, PathRejection>,
    body: std::result::Result<Json<referrals::UpdateInput>, JsonRejection>,
) -> Response {
    let Ok(Path((person_id, id))) = path else {
        return operation(OperationError::NotFound, &request_id(request));
    };
    let action = body
        .map(|Json(input)| Action::Update(id, input))
        .map_err(|_| validation("body", "invalid referral evidence"));
    run(
        &ctx,
        &headers,
        &request_id(request),
        Some(PersonId::from_database(person_id)),
        action,
        true,
    )
    .await
}

async fn run(
    ctx: &AppContext,
    headers: &HeaderMap,
    request_id: &str,
    subject: Option<PersonId>,
    action: std::result::Result<Action, OperationError>,
    write: bool,
) -> Response {
    let scope = ReadScope::Referrals { subject, write };
    let principal =
        match resource::authenticate(&ctx.db, headers, ctx.config.settings.as_ref()).await {
            Ok(principal) => principal,
            Err(error) => {
                return refused(
                    ctx,
                    None,
                    request_id,
                    authentication(error, request_id),
                    scope,
                )
                .await;
            }
        };
    let history_actor = HistoryActor::resource(&principal);
    let db = match principal
        .first_party_account_transaction(&ctx.db, ctx.config.settings.as_ref(), write)
        .await
    {
        Ok(db) => db,
        Err(error) => {
            return refused(
                ctx,
                Some(&history_actor),
                request_id,
                authentication(error, request_id),
                scope,
            )
            .await;
        }
    };
    let response = async {
        let access = referrals::Access::begin(&db, &history_actor, subject).await?;
        let response = match action? {
            Action::List(query) => {
                Json(referrals::list(&db, &access, query).await?).into_response()
            }
            Action::Read(id) => Json(DataResponse {
                data: referrals::read(&db, &access, id).await?,
            })
            .into_response(),
            Action::Create(input) => (
                StatusCode::CREATED,
                Json(DataResponse {
                    data: referrals::create(&db, &access, input).await?,
                }),
            )
                .into_response(),
            Action::Update(id, input) => (
                StatusCode::CREATED,
                Json(DataResponse {
                    data: referrals::update(&db, &access, id, input, None).await?,
                }),
            )
                .into_response(),
        };
        personal_history::record_scoped_access(
            &db,
            &history_actor,
            request_id,
            if write {
                AccessOutcome::Write
            } else {
                AccessOutcome::Read
            },
            ReadScope::Referrals { subject, write },
        )
        .await?;
        principal
            .revalidate_account(&db, ctx.config.settings.as_ref())
            .await
            .map_err(|error| match error {
                AuthenticationError::Unauthenticated => OperationError::Unauthenticated,
                AuthenticationError::Unavailable => OperationError::Unavailable,
                _ => OperationError::Forbidden,
            })?;
        access.recheck(&db).await?;
        Ok::<_, OperationError>(response)
    }
    .await;
    let error = match response {
        Ok(response) => match db.commit().await {
            Ok(()) => return response_headers(response, request_id),
            Err(error) => error.into(),
        },
        Err(error) => db.rollback().await.err().map_or(error, Into::into),
    };
    refused(
        ctx,
        Some(&history_actor),
        request_id,
        operation(error, request_id),
        scope,
    )
    .await
}

async fn refused(
    ctx: &AppContext,
    actor: Option<&HistoryActor>,
    request_id: &str,
    response: Response,
    scope: ReadScope,
) -> Response {
    if let Err(error) = deny_history(&ctx.db, actor, request_id, scope).await {
        return operation(error, request_id);
    }
    response
}

fn operation(error: OperationError, request_id: &str) -> Response {
    match error {
        OperationError::Validation { details } => reply(
            StatusCode::UNPROCESSABLE_ENTITY,
            Some(ErrorResponse {
                error: Error {
                    code: "validation_failed",
                    message: "Referral request is invalid",
                    request_id,
                    details: Some(details),
                },
            }),
            request_id,
        ),
        error => super::operation(error, request_id),
    }
}
