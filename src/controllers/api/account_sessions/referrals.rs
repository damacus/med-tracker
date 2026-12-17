use super::*;
use crate::models::{
    care::referrals,
    identity::resource::{HistoryActor, deny_history},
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
    run(&ctx, &headers, &request_id(request), action, false).await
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
    run(&ctx, &headers, &request_id(request), action, false).await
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
    run(&ctx, &headers, &request_id(request), action, true).await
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
    run(&ctx, &headers, &request_id(request), action, true).await
}

async fn run(
    ctx: &AppContext,
    headers: &HeaderMap,
    request_id: &str,
    action: std::result::Result<Action, OperationError>,
    write: bool,
) -> Response {
    let principal =
        match resource::authenticate(&ctx.db, headers, ctx.config.settings.as_ref()).await {
            Ok(principal) => principal,
            Err(error) => {
                return refused(
                    ctx,
                    None,
                    request_id,
                    authentication(error, request_id),
                    write,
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
                write,
            )
            .await;
        }
    };
    let actor = AccountId::from_database(principal.account_id());
    let response = async {
        let response = match action? {
            Action::List(query) => Json(referrals::list(&db, actor, query).await?).into_response(),
            Action::Read(id) => Json(DataResponse {
                data: referrals::read(&db, actor, id).await?,
            })
            .into_response(),
            Action::Create(input) => (
                StatusCode::CREATED,
                Json(DataResponse {
                    data: referrals::create(&db, actor, input).await?,
                }),
            )
                .into_response(),
            Action::Update(id, input) => (
                StatusCode::CREATED,
                Json(DataResponse {
                    data: referrals::update(&db, actor, id, input).await?,
                }),
            )
                .into_response(),
        };
        if !write {
            personal_history::record_scoped_access(
                &db,
                &history_actor,
                request_id,
                AccessOutcome::Read,
                ReadScope::SelfReferrals,
            )
            .await?;
        }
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
        write,
    )
    .await
}

async fn refused(
    ctx: &AppContext,
    actor: Option<&HistoryActor>,
    request_id: &str,
    response: Response,
    write: bool,
) -> Response {
    if !write
        && let Err(error) = deny_history(&ctx.db, actor, request_id, ReadScope::SelfReferrals).await
    {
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
