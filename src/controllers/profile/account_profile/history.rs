use super::*;
use crate::controllers::shell::{ShellView as TeraView, ShellViewEngine as ViewEngine};
use crate::models::identity::resource::{HistoryActor, deny_history, deny_personal_history};
use crate::models::{
    ids::PersonId,
    profile::{care_history as history, personal_history::ReadScope},
};
use axum::extract::{Query, rejection::QueryRejection};
use sea_orm::ActiveEnum;
use serde::Deserialize;

pub(super) mod measurements;
pub(super) mod referrals;
pub(super) mod timeline;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pagination {
    before_id: Option<i64>,
    before_taken_at: Option<chrono::NaiveDateTime>,
    #[serde(rename = "profile_flow")]
    _profile_flow: Option<String>,
    #[serde(rename = "profile_household")]
    _profile_household: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CarePagination {
    before_id: Option<i64>,
    before_time: Option<chrono::NaiveDateTime>,
    before_kind: Option<i32>,
}

pub(crate) async fn care_history(
    State(ctx): State<AppContext>,
    Path(person_id): Path<i64>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    (headers, request): (HeaderMap, Option<Extension<LocoRequestId>>),
    pagination: Result<Query<CarePagination>, QueryRejection>,
) -> Response {
    let request_id = request_id(request);
    let locale = report_pdf::locale(
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("en"),
    );
    let response = read_care_history(
        &ctx,
        &session,
        &view,
        person_id,
        &request_id,
        pagination,
        locale,
    )
    .await;
    let mut response = (token, response).into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    if let Ok(value) = axum::http::HeaderValue::from_str(&request_id) {
        response.headers_mut().insert("x-request-id", value);
    }
    response
}

async fn health_destination(
    ctx: &AppContext,
    principal: &browser::BrowserPrincipal,
    subject: PersonId,
    request_id: &str,
) -> std::result::Result<Option<String>, Response> {
    let slug = match principal
        .active_household(&ctx.db)
        .await
        .map_err(authentication_error)?
    {
        Some(active) => active.slug,
        None => {
            let households = principal
                .households(&ctx.db)
                .await
                .map_err(authentication_error)?;
            let [only] = households.as_slice() else {
                return Ok(None);
            };
            only.slug.clone()
        }
    };
    let tenant = match principal
        .begin_household_slug(
            &ctx.db,
            &slug,
            request_id.to_owned(),
            ctx.config.settings.as_ref(),
        )
        .await
    {
        Ok(tenant) => tenant,
        Err(AuthenticationError::Forbidden | AuthenticationError::NotFound) => return Ok(None),
        Err(error) => return Err(authentication_error(error)),
    };
    let person = subject.get();
    let allowed = access::can_access_person(&tenant, person, access::PersonAccess::View).await;
    tenant.rollback().await.map_err(operation_error)?;
    match allowed {
        Ok(true) => Ok(Some(format!("/households/{slug}/people/{person}/health"))),
        Ok(false) | Err(OperationError::Forbidden | OperationError::NotFound) => Ok(None),
        Err(error) => Err(operation_error(error)),
    }
}

async fn read_care_history(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    view: &TeraView,
    person_id: i64,
    request_id: &str,
    pagination: Result<Query<CarePagination>, QueryRejection>,
    locale: &str,
) -> Response {
    let subject = (person_id > 0).then(|| PersonId::from_database(person_id));
    let principal =
        match browser::authenticate(&ctx.db, session, ctx.config.settings.as_ref()).await {
            Ok(principal) => principal,
            Err(error) => {
                return refused_care_history(
                    ctx,
                    None,
                    request_id,
                    subject,
                    authentication_error(error),
                )
                .await;
            }
        };
    let actor = HistoryActor::browser(&principal);
    let parsed_cursor = pagination.ok().and_then(|Query(page)| {
        match (page.before_id, page.before_time, page.before_kind) {
            (None, None, None) => Some(None),
            (Some(id), Some(occurred_at), Some(kind)) if id > 0 => {
                let kind = history::record::Kind::try_from_value(&kind).ok()?;
                Some(Some(history::Cursor {
                    occurred_at,
                    id,
                    kind,
                }))
            }
            _ => None,
        }
    });
    let (Some(subject), Some(before)) = (subject, parsed_cursor) else {
        return refused_care_history(
            ctx,
            Some(&actor),
            request_id,
            subject,
            StatusCode::BAD_REQUEST.into_response(),
        )
        .await;
    };
    let transaction = match principal.account_transaction(&ctx.db, false).await {
        Ok(transaction) => transaction,
        Err(error) => {
            return refused_care_history(
                ctx,
                Some(&actor),
                request_id,
                Some(subject),
                authentication_error(error),
            )
            .await;
        }
    };
    let page = match history::page(&transaction, &actor, subject, before, request_id).await {
        Ok(page) => page,
        Err(error) => {
            if let Err(rollback) = transaction.rollback().await {
                return operation_error(rollback.into());
            }
            return refused_care_history(
                ctx,
                Some(&actor),
                request_id,
                Some(subject),
                operation_error(error),
            )
            .await;
        }
    };
    if let Err(error) = transaction.commit().await {
        return refused_care_history(
            ctx,
            Some(&actor),
            request_id,
            Some(subject),
            operation_error(error.into()),
        )
        .await;
    }
    let next = page.next.map(|cursor| {
        format!(
            "/profile/care-history/{person_id}?before_id={}&before_time={}&before_kind={}",
            cursor.id,
            cursor.occurred_at.format("%Y-%m-%dT%H:%M:%S%.f"),
            cursor.kind.to_value(),
        )
    });
    let labels = match report_pdf::translations(locale) {
        Ok(labels) => labels,
        Err(_) => return unavailable(),
    };
    let mut data = crate::controllers::medications::rendering::appearance_context();
    data["title"] = labels["profiles"]["personal"]["care_history"]["title"].clone();
    let destination = match health_destination(ctx, &principal, subject, request_id).await {
        Ok(url) => url,
        Err(response) => return response,
    };
    data["person_name"] = json!(page.person_name);
    data["breadcrumb"] = json!({
        "earlier": [],
        "parent": {"label": labels["breadcrumb"]["health"], "href": destination},
        "current": data["title"],
    });
    data["labels"] = labels;
    data["lang"] = json!(locale);
    data["records"] = json!(page.records);
    data["next_page"] = json!(next);
    let measurements_url = format!("/profile/care-history/{person_id}/measurements");
    data["measurement_catalogue_url"] = json!(format!("{measurements_url}?overview=true"));
    data["measurement_json_url"] = json!(format!("{measurements_url}/export"));
    data["weight_history_url"] = json!(measurements_url);
    data["timeline_url"] = json!(format!("/profile/care-history/{person_id}/timeline"));
    match format::render().view(view, "profile/care-history.html", data) {
        Ok(response) => response.into_response(),
        Err(_error) => {
            tracing::warn!(error.type = "render", "Care history rendering failed");
            unavailable()
        }
    }
}

async fn refused_care_history(
    ctx: &AppContext,
    actor: Option<&HistoryActor>,
    request_id: &str,
    subject: Option<PersonId>,
    response: Response,
) -> Response {
    match deny_history(&ctx.db, actor, request_id, ReadScope::CareHistory(subject)).await {
        Ok(()) => response,
        Err(error) => operation_error(error),
    }
}

pub(crate) async fn index(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    headers: HeaderMap,
    ViewEngine(view): ViewEngine<TeraView>,
    request: Option<Extension<LocoRequestId>>,
    page: Result<Query<Pagination>, QueryRejection>,
) -> Response {
    let request_id = request_id(request);
    let mut response = read(&ctx, &session, headers, &view, &request_id, page).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    if let Ok(value) = axum::http::HeaderValue::from_str(&request_id) {
        response.headers_mut().insert("x-request-id", value);
    }
    (token, response).into_response()
}

async fn read(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    headers: HeaderMap,
    view: &TeraView,
    request_id: &str,
    page: Result<Query<Pagination>, QueryRejection>,
) -> Response {
    let principal =
        match browser::authenticate(&ctx.db, session, ctx.config.settings.as_ref()).await {
            Ok(value) => value,
            Err(error) => return refused(ctx, None, request_id, authentication_error(error)).await,
        };
    let actor = HistoryActor::browser(&principal);
    let transaction = match principal.account_transaction(&ctx.db, false).await {
        Ok(value) => value,
        Err(error) => {
            return refused(ctx, Some(&actor), request_id, authentication_error(error)).await;
        }
    };
    let before = match page.map(|Query(page)| (page.before_id, page.before_taken_at)) {
        Ok((None, None)) => None,
        Ok((Some(id), Some(taken_at))) if id > 0 => {
            Some(crate::models::profile::personal_history::Cursor { taken_at, id })
        }
        _ => {
            if let Err(error) = transaction.rollback().await {
                return operation_error(error.into());
            }
            return refused(
                ctx,
                Some(&actor),
                request_id,
                StatusCode::BAD_REQUEST.into_response(),
            )
            .await;
        }
    };
    let page =
        crate::models::profile::personal_history::page(&transaction, &actor, before, request_id)
            .await;
    let page = match page {
        Ok(value) => value,
        Err(error) => {
            if let Err(error) = transaction.rollback().await {
                return operation_error(error.into());
            }
            return refused(ctx, Some(&actor), request_id, operation_error(error)).await;
        }
    };
    if let Err(error) = transaction.commit().await {
        return refused(ctx, Some(&actor), request_id, operation_error(error.into())).await;
    }
    let next = page.next.map(|cursor| {
        format!(
            "/profile/history?before_id={}&before_taken_at={}",
            cursor.id,
            cursor.taken_at.format("%Y-%m-%dT%H:%M:%S%.f")
        )
    });
    let locale = report_pdf::locale(
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("en"),
    );
    let labels = match report_pdf::translations(locale) {
        Ok(value) => value,
        Err(_) => return unavailable(),
    };
    let mut data = crate::controllers::medications::rendering::appearance_context();
    data["title"] = labels["profiles"]["personal"]["history"].clone();
    data["care_history_url"] = json!(format!("/profile/care-history/{}", page.subject.get()));
    data["labels"] = labels;
    data["lang"] = json!(locale);
    data["records"] = json!(page.records.into_iter().map(|record|json!({"medicine":record.medicine,"amount":record.dose_amount.map(|amount|amount.to_string()),"unit":record.dose_unit,"taken_at":record.taken_at.and_utc().with_timezone(&principal.time_zone()).format("%Y-%m-%d %H:%M %Z").to_string()})).collect::<Vec<_>>());
    data["next_page"] = json!(next);
    match format::render().view(view, "profile/history.html", data) {
        Ok(response) => ([(header::CACHE_CONTROL, "no-store")], response).into_response(),
        Err(_error) => {
            tracing::warn!(error.type = "render", "Personal history rendering failed");
            unavailable()
        }
    }
}

async fn refused(
    ctx: &AppContext,
    actor: Option<&HistoryActor>,
    request_id: &str,
    response: Response,
) -> Response {
    match deny_personal_history(&ctx.db, actor, request_id).await {
        Ok(()) => response,
        Err(error) => operation_error(error),
    }
}
