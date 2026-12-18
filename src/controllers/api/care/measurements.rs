use super::administration::request_id;
use super::*;
use crate::models::care::measurements::{
    self as weight, Attributes, Correction, Filters, Kind, Reading, store, trends as weight_trends,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize)]
pub(super) struct List {
    person_id: String,
    from: Option<chrono::NaiveDate>,
    until: Option<chrono::NaiveDate>,
    kind: Option<Kind>,
    limit: Option<u64>,
    cursor: Option<String>,
    #[serde(default)]
    measurement_catalogue: bool,
}
#[derive(Deserialize)]
pub(super) struct Projection {
    #[serde(default)]
    measurement_catalogue: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Envelope<T> {
    measurement: T,
}
#[derive(Deserialize)]
pub(super) struct Create {
    portable_id: Uuid,
    #[serde(flatten)]
    attributes: Attributes,
}
type Body<T> = std::result::Result<AxumJson<Envelope<T>>, JsonRejection>;
type RequestId = Option<Extension<LocoRequestId>>;

#[derive(Serialize)]
#[serde(untagged)]
enum ResultBody {
    Observation { data: Box<Reading> },
    History(weight::History),
    Trends(weight_trends::TrendResponse),
    Receipt { data: Identity },
    Empty,
}
#[derive(Serialize)]
struct Identity {
    portable_id: Uuid,
}

fn observation(
    status: StatusCode,
    row: store::measurement::Model,
    catalogue: bool,
) -> Reply<ResultBody> {
    let data = Box::new(Reading::from_row(row, catalogue).map_err(failure)?);
    let etag = data.etag.clone();
    Ok((status, ResultBody::Observation { data }, Some(etag)))
}

fn failure(error: OperationError) -> response::Failure {
    let stale = matches!(&error,OperationError::Conflict{code,..} if code=="stale_version");
    let mut failure = response::operation(error);
    if stale {
        failure.status = StatusCode::PRECONDITION_FAILED;
    }
    failure
}

enum Action {
    Index(
        std::result::Result<axum::extract::Query<List>, axum::extract::rejection::QueryRejection>,
    ),
    Trends(
        std::result::Result<
            axum::extract::Query<weight_trends::Filters>,
            axum::extract::rejection::QueryRejection,
        >,
    ),
    Show(
        Uuid,
        std::result::Result<
            axum::extract::Query<Projection>,
            axum::extract::rejection::QueryRejection,
        >,
    ),
    Create(Body<Create>),
    Update(Uuid, Body<Correction>),
    Delete(Uuid),
}
impl Action {
    fn audit(&self) -> audit::RequestAudit {
        let (method, action) = match self {
            Self::Index(_) => ("GET", "index"),
            Self::Trends(_) => return audit::RequestAudit::measurement_trends(),
            Self::Show(..) => ("GET", "show"),
            Self::Create(_) => ("POST", "create"),
            Self::Update(..) => ("PATCH", "update"),
            Self::Delete(_) => ("DELETE", "delete"),
        };
        audit::RequestAudit::measurement(method, action)
    }
    async fn execute(
        self,
        tenant: &TenantTransaction,
        principal: &ValidatedPrincipal,
        headers: &HeaderMap,
    ) -> Reply<ResultBody> {
        let provenance = principal.provenance();
        let version = |id| {
            let tag = headers
                .get("if-match")
                .and_then(|h| h.to_str().ok())
                .ok_or_else(|| {
                    response::Failure::precondition_required("Supply the current ETag")
                })?;
            weight::parse_etag(id, tag).map_err(failure)
        };
        match self {
            Self::Index(query) => {
                let axum::extract::Query(list) = query.map_err(|_| failure(weight::invalid()))?;
                let scope = weight::scope(tenant, &list.person_id);
                let query = Filters {
                    from: list.from,
                    until: list.until,
                    kind: list.kind,
                    limit: list.limit,
                    cursor: list.cursor,
                }
                .query(&scope)
                .map_err(failure)?;
                let rows = store::list(tenant, &list.person_id, &query)
                    .await
                    .map_err(failure)?;
                Ok((
                    StatusCode::OK,
                    ResultBody::History(
                        weight::history_projected(rows, &query, &scope, list.measurement_catalogue)
                            .map_err(failure)?,
                    ),
                    None,
                ))
            }
            Self::Trends(query) => {
                let axum::extract::Query(filters) =
                    query.map_err(|_| failure(weight_trends::invalid_range()))?;
                let today = chrono::Utc::now()
                    .with_timezone(&principal.time_zone())
                    .date_naive();
                let query = filters.validate(today).map_err(failure)?;
                let data = weight_trends::read(tenant, &query).await.map_err(failure)?;
                Ok((StatusCode::OK, ResultBody::Trends(data), None))
            }
            Self::Show(id, query) => {
                let axum::extract::Query(projection) =
                    query.map_err(|_| failure(weight::invalid()))?;
                observation(
                    StatusCode::OK,
                    store::read(tenant, id).await.map_err(failure)?,
                    projection.measurement_catalogue,
                )
            }
            Self::Create(body) => {
                let create = body.map_err(|_| failure(weight::invalid()))?.0.measurement;
                let (person, input) = create.attributes.validate().map_err(failure)?;
                let id = create.portable_id;
                match store::create(tenant, &person, id, &input, provenance)
                    .await
                    .map_err(failure)?
                {
                    Some(row) => observation(StatusCode::CREATED, row, true),
                    None => Ok((
                        StatusCode::OK,
                        ResultBody::Receipt {
                            data: Identity { portable_id: id },
                        },
                        None,
                    )),
                }
            }
            Self::Update(id, body) => {
                store::authorize_record_write(tenant, id)
                    .await
                    .map_err(failure)?;
                let expected = version(id)?;
                let input = body
                    .map_err(|_| failure(weight::invalid()))?
                    .0
                    .measurement
                    .validate()
                    .map_err(failure)?;
                let row = store::correct(tenant, id, expected, &input, provenance)
                    .await
                    .map_err(failure)?;
                observation(StatusCode::OK, row, true)
            }
            Self::Delete(id) => {
                store::authorize_record_write(tenant, id)
                    .await
                    .map_err(failure)?;
                store::delete(tenant, id, version(id)?, provenance)
                    .await
                    .map_err(failure)?;
                Ok((StatusCode::NO_CONTENT, ResultBody::Empty, None))
            }
        }
    }
}

async fn handle(
    ctx: AppContext,
    household: i64,
    headers: HeaderMap,
    request: RequestId,
    action: Action,
) -> Response {
    let id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &headers, household, &id).await {
        Ok(pair) => pair,
        Err(error) => return response::error(error, &id),
    };
    let audit = action.audit();
    let Ok(savepoint) = tenant.transaction().begin().await else {
        return response::error(response::unavailable(), &id);
    };
    let reply = action.execute(&tenant, &principal, &headers).await;
    let saved = if reply.is_ok() {
        savepoint.commit().await
    } else {
        savepoint.rollback().await
    };
    if saved.is_err() {
        return response::error(response::unavailable(), &id);
    }
    finish_typed(tenant, principal.provenance(), audit, reply, &id).await
}
pub(super) async fn index(
    State(ctx): State<AppContext>,
    ApiPath(household): ApiPath<i64>,
    headers: HeaderMap,
    request: RequestId,
    query: std::result::Result<
        axum::extract::Query<List>,
        axum::extract::rejection::QueryRejection,
    >,
) -> Response {
    handle(ctx, household, headers, request, Action::Index(query)).await
}
pub(super) async fn trends(
    State(ctx): State<AppContext>,
    ApiPath(household): ApiPath<i64>,
    headers: HeaderMap,
    request: RequestId,
    query: std::result::Result<
        axum::extract::Query<weight_trends::Filters>,
        axum::extract::rejection::QueryRejection,
    >,
) -> Response {
    handle(ctx, household, headers, request, Action::Trends(query)).await
}
pub(super) async fn show(
    State(ctx): State<AppContext>,
    ApiPath((household, id)): ApiPath<(i64, Uuid)>,
    headers: HeaderMap,
    request: RequestId,
    query: std::result::Result<
        axum::extract::Query<Projection>,
        axum::extract::rejection::QueryRejection,
    >,
) -> Response {
    handle(ctx, household, headers, request, Action::Show(id, query)).await
}
pub(super) async fn create(
    State(ctx): State<AppContext>,
    ApiPath(household): ApiPath<i64>,
    headers: HeaderMap,
    request: RequestId,
    body: Body<Create>,
) -> Response {
    handle(ctx, household, headers, request, Action::Create(body)).await
}
pub(super) async fn update(
    State(ctx): State<AppContext>,
    ApiPath((household, id)): ApiPath<(i64, Uuid)>,
    headers: HeaderMap,
    request: RequestId,
    body: Body<Correction>,
) -> Response {
    handle(ctx, household, headers, request, Action::Update(id, body)).await
}
pub(super) async fn delete(
    State(ctx): State<AppContext>,
    ApiPath((household, id)): ApiPath<(i64, Uuid)>,
    headers: HeaderMap,
    request: RequestId,
) -> Response {
    handle(ctx, household, headers, request, Action::Delete(id)).await
}
