use super::*;
use crate::models::{
    care::measurements::{self, Filters, History, HistoryQuery, Kind, Reading, store},
    entities::person,
    profile::personal_history::{AccessOutcome, record_scoped_access},
};
use axum::Json;
use sea_orm::{EntityTrait, QuerySelect};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
struct ResponseBody {
    #[serde(skip)]
    photos: Vec<uuid::Uuid>,
    #[serde(flatten)]
    history: History,
    #[serde(skip)]
    subject_name: String,
}

struct HistorySelection {
    filters: Filters,
    display: HistoryDisplay,
}

#[derive(Deserialize)]
pub(in crate::controllers::profile::account_profile) struct HistoryDisplay {
    #[serde(default)]
    overview: bool,
    #[serde(default)]
    measurement_catalogue: bool,
}

#[derive(Deserialize)]
pub(in crate::controllers::profile::account_profile) struct ExportSelection {
    note_id: Option<String>,
}

#[derive(Serialize)]
struct Export {
    version: u8,
    person_id: String,
    measurements: Vec<Reading>,
}

pub(in crate::controllers::profile::account_profile) async fn export(
    State(ctx): State<AppContext>,
    Path(person_id): Path<i64>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    selection: Result<Query<ExportSelection>, QueryRejection>,
) -> Response {
    let trace = request_id(request);
    let response = match export_subject(&ctx, &session, person_id, &trace, selection).await {
        Ok(document) => (
            [(
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"personal-measurements.json\"",
            )],
            Json(document),
        )
            .into_response(),
        Err(response) => response,
    };
    no_store(response, &trace)
}

async fn export_subject(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    person_id: i64,
    request_id: &str,
    selection: Result<Query<ExportSelection>, QueryRejection>,
) -> Result<Export, Response> {
    let subject = (person_id > 0).then(|| PersonId::from_database(person_id));
    let (principal, actor, transaction) = authenticate(ctx, session, request_id, subject).await?;
    let (Some(subject), Ok(Query(selection))) = (subject, selection) else {
        transaction
            .rollback()
            .await
            .map_err(|error| operation_error(error.into()))?;
        return Err(refused_care_history(
            ctx,
            Some(&actor),
            request_id,
            subject,
            StatusCode::BAD_REQUEST.into_response(),
        )
        .await);
    };
    for_subject(
        ctx,
        (
            transaction,
            Disclosure::Export(
                selection
                    .note_id
                    .as_deref()
                    .and_then(measurements::note_revision),
            ),
        ),
        &principal,
        &actor,
        request_id,
        subject,
        async |transaction| {
            let selected_note = selection
                .note_id
                .as_deref()
                .map(|value| measurements::note_revision(value).ok_or_else(measurements::invalid))
                .transpose()?;
            let mut data = Vec::new();
            for kind in Kind::ALL {
                let mut filter = HistoryQuery {
                    kind,
                    from: None,
                    until: None,
                    before: None,
                    limit: 100,
                };
                loop {
                    let mut rows =
                        store::personal_list(transaction, subject.get(), &filter).await?;
                    let more = rows.len() > filter.limit as usize;
                    rows.truncate(filter.limit as usize);
                    for row in rows {
                        let mut reading = Reading::try_from(row)?;
                        if selected_note != Some((reading.portable_id, reading.version)) {
                            reading.note.take();
                        }
                        data.push(reading);
                    }
                    if !more {
                        break;
                    }
                    filter.before = data
                        .last()
                        .map(|row| (row.observed_at.naive_utc(), row.portable_id));
                }
            }
            if selected_note.is_some() && !data.iter().any(|row| row.note.is_some()) {
                return Err(stale_note());
            }
            history::authorize_subject(transaction, &actor, subject).await?;
            let portable_id = person::Entity::find_by_id(subject.get())
                .select_only()
                .column(person::Column::PortableId)
                .into_tuple::<String>()
                .one(transaction)
                .await?
                .ok_or(OperationError::Forbidden)?;
            Ok(Export {
                version: 1,
                person_id: portable_id,
                measurements: data,
            })
        },
    )
    .await
}

pub(in crate::controllers::profile::account_profile) async fn index(
    State(ctx): State<AppContext>,
    Path(person_id): Path<i64>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    HistoryView(view, _): HistoryView,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
    (filters, display): (
        Result<Query<Filters>, QueryRejection>,
        Result<Query<HistoryDisplay>, QueryRejection>,
    ),
) -> Response {
    let request_id = request_id(request);
    let html = prefers_html(&headers);
    let selection = filters.and_then(|Query(filters)| {
        display.map(|Query(display)| HistorySelection { filters, display })
    });
    let response = match read(
        &ctx,
        &session,
        person_id,
        &request_id,
        selection,
        html,
        &view,
    )
    .await
    {
        Ok((body, selection)) if html => {
            if selection.display.overview
                || selection
                    .filters
                    .kind
                    .is_some_and(|kind| kind != Kind::BodyWeight)
            {
                render_catalogue(&view, &headers, person_id, body, selection)
            } else {
                render(&view, &headers, person_id, body, selection.filters)
            }
        }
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

fn catalogue_label(labels: &Value, kind: Kind, history: bool) -> &Value {
    if kind == Kind::BodyWeight {
        return &labels["weight"][if history { "history" } else { "weight" }];
    }
    let key = if history {
        format!("{}_history", kind.as_str())
    } else {
        kind.as_str().to_owned()
    };
    &labels["measurements"][key]
}

fn render_catalogue(
    view: &TeraView,
    headers: &HeaderMap,
    person_id: i64,
    body: ResponseBody,
    selection: HistorySelection,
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
    let base = format!("{history_url}/measurements");
    let filters = selection.filters;
    let next = next_page(&base, body.history.next_cursor.as_deref(), &filters);
    let mut data = crate::controllers::medications::rendering::appearance_context();
    data["title"] = if let Some(kind) = filters.kind {
        catalogue_label(&labels, kind, true).clone()
    } else {
        labels["measurements"]["title"].clone()
    };
    data["lang"] = json!(locale);
    data["care_history_url"] = json!(history_url);
    data["catalogue_url"] = json!(format!("{base}?overview=true"));
    data["measurement_json_url"] = json!(format!("{base}/export"));
    data["subject_name"] = json!(body.subject_name);
    data["overview"] = json!(selection.display.overview);
    data["catalogue"] = json!(Kind::ALL.map(|kind| {
        let url = if kind == Kind::BodyWeight {
            base.clone()
        } else {
            format!("{base}?kind={}", kind.as_str())
        };
        json!({"label": catalogue_label(&labels, kind, false), "url": url})
    }));
    let records: Vec<_> = body
        .history
        .data
        .iter()
        .map(|reading| {
            json!({
                "reading": reading,
                "photo": body.photos.contains(&reading.portable_id),
                "observed": observed(reading, &labels),
            })
        })
        .collect();
    data["records"] = json!(records);
    data["next_page"] = json!(next);
    data["labels"] = labels;
    match format::render().view(view, "profile/personal-measurements.html", data) {
        Ok(response) => response.into_response(),
        Err(_) => unavailable(),
    }
}

fn next_page(base: &str, cursor: Option<&str>, filters: &Filters) -> Option<String> {
    let mut params = vec![("cursor", cursor?.to_owned())];
    params.extend(filters.from.map(|date| ("from", date.to_string())));
    params.extend(filters.until.map(|date| ("until", date.to_string())));
    params.extend(filters.limit.map(|limit| ("limit", limit.to_string())));
    params.extend(filters.kind.map(|kind| ("kind", kind.as_str().to_string())));
    serde_urlencoded::to_string(params)
        .ok()
        .map(|query| format!("{base}?{query}"))
}

fn observed(reading: &Reading, labels: &Value) -> String {
    format!(
        "{} · {}",
        crate::views::local_date(reading.local_date, labels),
        reading.observed_at.format("%H:%M %:z"),
    )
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
    let next = next_page(
        &format!("{history_url}/measurements"),
        body.history.next_cursor.as_deref(),
        &filters,
    );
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
                "observed": observed(reading, &labels),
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
    selection: Result<HistorySelection, QueryRejection>,
    html: bool,
    view: &TeraView,
) -> Result<(ResponseBody, HistorySelection), Response> {
    let subject = (person_id > 0).then(|| PersonId::from_database(person_id));
    let (principal, actor, transaction) = authenticate(ctx, session, request_id, subject).await?;
    let (Some(subject), Ok(selection)) = (subject, selection) else {
        transaction
            .rollback()
            .await
            .map_err(|error| operation_error(error.into()))?;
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
    let query = match selection.filters.query(&scope) {
        Ok(query) => query,
        Err(error) => {
            transaction
                .rollback()
                .await
                .map_err(|error| operation_error(error.into()))?;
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
    let body = for_subject(
        ctx,
        (transaction, Disclosure::View(view)),
        &principal,
        &actor,
        request_id,
        subject,
        async |transaction| {
            let subject_name = person::Entity::find_by_id(subject.get())
                .select_only()
                .column(person::Column::Name)
                .into_tuple::<String>()
                .one(transaction)
                .await?
                .ok_or(OperationError::Forbidden)?;
            let rows = if html && selection.display.overview {
                Vec::new()
            } else {
                store::personal_list(transaction, person_id, &query).await?
            };
            let history = measurements::history_projected(
                rows,
                &query,
                &scope,
                query.kind != Kind::BodyWeight
                    || (!html && selection.display.measurement_catalogue),
            )?;
            let photos = if html && query.kind == Kind::BloodPressure && !history.data.is_empty() {
                let ids: Vec<_> = history.data.iter().map(|row| row.portable_id).collect();
                store::photo::personal_available(transaction, person_id, &ids).await?
            } else {
                Vec::new()
            };
            Ok(ResponseBody {
                photos,
                history,
                subject_name,
            })
        },
    )
    .await?;
    Ok((body, selection))
}

async fn authenticate(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    request_id: &str,
    subject: Option<PersonId>,
) -> Result<(browser::BrowserPrincipal, HistoryActor, DatabaseTransaction), Response> {
    match browser::begin_account_read(&ctx.db, session, ctx.config.settings.as_ref()).await {
        Ok((principal, transaction)) => {
            let actor = HistoryActor::browser(&principal);
            Ok((principal, actor, transaction))
        }
        Err(error) => {
            Err(
                refused_care_history(ctx, None, request_id, subject, authentication_error(error))
                    .await,
            )
        }
    }
}

fn stale_note() -> OperationError {
    OperationError::Conflict {
        code: "measurement_stale_note".into(),
        details: json!({"measurements":["The selected note changed."]}),
    }
}

enum Disclosure<'a> {
    Photo(uuid::Uuid, i64),
    View(&'a TeraView),
    Export(Option<(uuid::Uuid, i64)>),
}

async fn for_subject<T>(
    ctx: &AppContext,
    (transaction, disclosure): (DatabaseTransaction, Disclosure<'_>),
    principal: &browser::BrowserPrincipal,
    actor: &HistoryActor,
    request_id: &str,
    subject: PersonId,
    load: impl AsyncFnOnce(&sea_orm::DatabaseTransaction) -> Result<T, OperationError>,
) -> Result<T, Response> {
    let result = async {
        history::authorize_subject(&transaction, actor, subject).await?;
        let body = load(&transaction).await?;
        record_scoped_access(
            &transaction,
            actor,
            request_id,
            AccessOutcome::Read,
            ReadScope::CareHistory(Some(subject)),
        )
        .await?;
        match disclosure {
            Disclosure::View(view) => view.check_history(principal, &transaction).await?,
            Disclosure::Export(_) | Disclosure::Photo(..) => {
                principal.check_history_session(&transaction).await?
            }
        }
        history::authorize_subject(&transaction, actor, subject).await?;
        if let Disclosure::Photo(id, version) = disclosure {
            store::photo::personal_verify(&transaction, subject.get(), id, version).await?;
        }
        if let Disclosure::Export(Some((id, version))) = disclosure {
            store::verify_personal_note(&transaction, subject.get(), id, version)
                .await?
                .then_some(())
                .ok_or_else(stale_note)?;
        }
        Ok::<_, OperationError>(body)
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
                Some(actor),
                request_id,
                Some(subject),
                operation_error(error),
            )
            .await);
        }
    };
    match transaction.commit().await {
        Ok(()) => Ok(body),
        Err(error) => Err(refused_care_history(
            ctx,
            Some(actor),
            request_id,
            Some(subject),
            operation_error(error.into()),
        )
        .await),
    }
}

pub(in crate::controllers::profile::account_profile) async fn photo(
    State(ctx): State<AppContext>,
    Path((person, id, version)): Path<(i64, uuid::Uuid, i64)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
) -> Response {
    let trace = request_id(request);
    let response = async {
        if person <= 0 {
            return Err(StatusCode::BAD_REQUEST.into_response());
        }
        let subject = PersonId::from_database(person);
        let (principal, actor, transaction) =
            authenticate(&ctx, &session, &trace, Some(subject)).await?;
        for_subject(
            &ctx,
            (transaction, Disclosure::Photo(id, version)),
            &principal,
            &actor,
            &trace,
            subject,
            async |db| store::photo::personal_load(db, person, id, version).await,
        )
        .await
    }
    .await;
    no_store(
        match response {
            Ok(jpeg) => (
                [
                    (header::CONTENT_TYPE, "image/jpeg"),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                ],
                jpeg,
            )
                .into_response(),
            Err(response) => response,
        },
        &trace,
    )
}
