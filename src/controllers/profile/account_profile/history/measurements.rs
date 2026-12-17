use super::*;
use crate::models::{
    care::measurements::{self, Filters, History, Kind, store},
    entities::person,
    profile::personal_history::{AccessOutcome, record_scoped_access},
};
use axum::Json;
use sea_orm::{EntityTrait, QuerySelect};
use serde::Serialize;

#[derive(Serialize)]
struct ResponseBody {
    #[serde(flatten)]
    history: History,
    #[serde(skip)]
    subject_name: String,
}

pub(in crate::controllers::profile::account_profile) async fn index(
    State(ctx): State<AppContext>,
    Path(person_id): Path<i64>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
    filters: Result<Query<Filters>, QueryRejection>,
) -> Response {
    let request_id = request_id(request);
    let html = prefers_html(&headers);
    let response = match read(&ctx, &session, person_id, &request_id, filters, html).await {
        Ok((body, filters)) if html => render(&view, &headers, person_id, body, filters),
        Ok((body, _)) => Json(body).into_response(),
        Err(response) => response,
    };
    (token, no_store(response, &request_id)).into_response()
}

fn no_store(mut response: Response, request_id: &str) -> Response {
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    if let Ok(value) = axum::http::HeaderValue::from_str(request_id) {
        response.headers_mut().insert("x-request-id", value);
    }
    response
}

fn prefers_html(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.split(',').any(|mime| mime.trim() == "text/html"))
}

fn render(
    view: &TeraView,
    headers: &HeaderMap,
    person_id: i64,
    body: ResponseBody,
    filters: Filters,
) -> Response {
    let locale = report_pdf::locale(
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("en"),
    );
    let labels = match report_pdf::translations(locale) {
        Ok(labels) => labels,
        Err(_) => return unavailable(),
    };
    let history_url = format!("/profile/care-history/{person_id}");
    let next = body.history.next_cursor.as_ref().and_then(|cursor| {
        let mut params = vec![("cursor", cursor.clone())];
        params.extend(filters.from.map(|date| ("from", date.to_string())));
        params.extend(filters.until.map(|date| ("until", date.to_string())));
        params.extend(filters.limit.map(|limit| ("limit", limit.to_string())));
        params.extend(filters.kind.map(|kind| ("kind", kind.as_str().to_string())));
        serde_urlencoded::to_string(params)
            .ok()
            .map(|query| format!("{history_url}/measurements?{query}"))
    });
    let mut data = crate::controllers::medications::rendering::appearance_context();
    data["title"] = labels["profiles"]["personal"]["care_history"]["weight_title"].clone();
    data["lang"] = json!(locale);
    data["care_history_url"] = json!(history_url);
    data["subject_name"] = json!(body.subject_name);
    let records: Vec<_> = body
        .history
        .data
        .iter()
        .map(|reading| {
            json!({
                "reading": reading,
                "weight": crate::views::people::display_weight(&reading.components[0].value),
                "observed": format!(
                    "{} · {}",
                    crate::views::local_date(reading.local_date, &labels),
                    reading.observed_at.format("%H:%M %:z"),
                ),
            })
        })
        .collect();
    data["records"] = json!(records);
    data["labels"] = labels;
    data["next_page"] = json!(next);
    match format::render().view(view, "profile/weight-history.html", data) {
        Ok(response) => response.into_response(),
        Err(_) => {
            tracing::warn!(error.type = "render", "Personal weight history rendering failed");
            unavailable()
        }
    }
}

async fn read(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    person_id: i64,
    request_id: &str,
    filters: Result<Query<Filters>, QueryRejection>,
    html: bool,
) -> Result<(ResponseBody, Filters), Response> {
    let subject = (person_id > 0).then(|| PersonId::from_database(person_id));
    let principal =
        match browser::authenticate(&ctx.db, session, ctx.config.settings.as_ref()).await {
            Ok(principal) => principal,
            Err(error) => {
                return Err(refused_care_history(
                    ctx,
                    None,
                    request_id,
                    subject,
                    authentication_error(error),
                )
                .await);
            }
        };
    let actor = HistoryActor::browser(&principal);
    let (Some(subject), Ok(Query(filters))) = (subject, filters) else {
        return Err(refused_care_history(
            ctx,
            Some(&actor),
            request_id,
            subject,
            StatusCode::BAD_REQUEST.into_response(),
        )
        .await);
    };
    let scope = format!("personal:{}:{person_id}", principal.account_id());
    let query = match filters.query(&scope).and_then(|query| {
        if !html || query.kind == Kind::BodyWeight {
            Ok(query)
        } else {
            Err(measurements::invalid())
        }
    }) {
        Ok(query) => query,
        Err(error) => {
            return Err(refused_care_history(
                ctx,
                Some(&actor),
                request_id,
                Some(subject),
                operation_error(error),
            )
            .await);
        }
    };
    let transaction = match principal.account_transaction(&ctx.db, false).await {
        Ok(transaction) => transaction,
        Err(error) => {
            return Err(refused_care_history(
                ctx,
                Some(&actor),
                request_id,
                Some(subject),
                authentication_error(error),
            )
            .await);
        }
    };
    let result = async {
        history::authorize_subject(&transaction, &actor, subject).await?;
        let subject_name = person::Entity::find_by_id(subject.get())
            .select_only()
            .column(person::Column::Name)
            .into_tuple::<String>()
            .one(&transaction)
            .await?
            .ok_or(OperationError::Forbidden)?;
        let rows = store::personal_list(&transaction, person_id, &query).await?;
        record_scoped_access(
            &transaction,
            &actor,
            request_id,
            AccessOutcome::Read,
            ReadScope::CareHistory(Some(subject)),
        )
        .await?;
        Ok::<_, OperationError>(ResponseBody {
            history: measurements::history(rows, &query, &scope)?,
            subject_name,
        })
    }
    .await;
    let body = match result {
        Ok(body) => body,
        Err(error) => {
            if let Err(rollback) = transaction.rollback().await {
                return Err(operation_error(rollback.into()));
            }
            return Err(refused_care_history(
                ctx,
                Some(&actor),
                request_id,
                Some(subject),
                operation_error(error),
            )
            .await);
        }
    };
    match transaction.commit().await {
        Ok(()) => Ok((body, filters)),
        Err(error) => Err(refused_care_history(
            ctx,
            Some(&actor),
            request_id,
            Some(subject),
            operation_error(error.into()),
        )
        .await),
    }
}
