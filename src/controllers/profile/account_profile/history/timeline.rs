use super::*;
use crate::models::profile::{
    health_timeline::{self, Filters, Kind, Viewer},
    personal_history::{AccessOutcome, record_scoped_access},
};
use axum::{extract::rejection::FormRejection, response::Redirect};
use chrono::{Days, NaiveDate, Utc};
use sea_orm::DatabaseTransaction;
use uuid::Uuid;

enum Action {
    List,
    Source(String, String),
    Weights(Result<Form<Visibility>, FormRejection>),
    CheckAuthority,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::controllers::profile::account_profile) struct Visibility {
    authenticity_token: String,
    viewer: i64,
    subject: i64,
    revision: String,
    visible: bool,
}

pub(in crate::controllers::profile::account_profile) async fn index(
    State(ctx): State<AppContext>,
    Path(person_id): Path<i64>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    HistoryView(view, _): HistoryView,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
    filters: Result<Query<Filters>, QueryRejection>,
) -> Response {
    let page = AccountPage {
        ctx: &ctx,
        session: &session,
        headers: &headers,
        token: &token,
        view: &view,
        request_id: request_id(request),
        household: None,
    };
    let response = request_page(&page, person_id, filters, Action::List).await;
    (token, response).into_response()
}

pub(in crate::controllers::profile::account_profile) async fn source(
    State(ctx): State<AppContext>,
    Path((person_id, kind, id)): Path<(i64, String, String)>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    HistoryView(view, _): HistoryView,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
    filters: Result<Query<Filters>, QueryRejection>,
) -> Response {
    let page = AccountPage {
        ctx: &ctx,
        session: &session,
        headers: &headers,
        token: &token,
        view: &view,
        request_id: request_id(request),
        household: None,
    };
    let response = request_page(&page, person_id, filters, Action::Source(kind, id)).await;
    (token, response).into_response()
}

pub(in crate::controllers::profile::account_profile) async fn weights(
    State(ctx): State<AppContext>,
    Path(person_id): Path<i64>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    (ViewEngine(view), request, headers): (
        ViewEngine<TeraView>,
        Option<Extension<LocoRequestId>>,
        HeaderMap,
    ),
    filters: Result<Query<Filters>, QueryRejection>,
    form: Result<Form<Visibility>, FormRejection>,
) -> Response {
    let page = AccountPage {
        ctx: &ctx,
        session: &session,
        headers: &headers,
        token: &token,
        view: &view,
        request_id: request_id(request),
        household: None,
    };
    let response = request_page(&page, person_id, filters, Action::Weights(form)).await;
    (token, response).into_response()
}

pub(in crate::controllers::profile::account_profile) async fn authority(
    State(ctx): State<AppContext>,
    Path(person_id): Path<i64>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    HistoryView(view, _): HistoryView,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
) -> Response {
    let page = AccountPage {
        ctx: &ctx,
        session: &session,
        headers: &headers,
        token: &token,
        view: &view,
        request_id: request_id(request),
        household: None,
    };
    request_page(
        &page,
        person_id,
        Ok(Query(Filters::default())),
        Action::CheckAuthority,
    )
    .await
}

async fn request_page(
    page: &AccountPage<'_>,
    person_id: i64,
    filters: Result<Query<Filters>, QueryRejection>,
    action: Action,
) -> Response {
    let mut response = read(page, person_id, filters, action).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response.headers_mut().insert(
        header::REFERRER_POLICY,
        axum::http::HeaderValue::from_static("no-referrer"),
    );
    if let Ok(id) = axum::http::HeaderValue::from_str(&page.request_id) {
        response.headers_mut().insert("x-request-id", id);
    }
    response
}

async fn read(
    page: &AccountPage<'_>,
    person_id: i64,
    filters: Result<Query<Filters>, QueryRejection>,
    action: Action,
) -> Response {
    let requested = (person_id > 0).then(|| PersonId::from_database(person_id));
    let (principal, transaction) = match if matches!(action, Action::Weights(_)) {
        begin(page.ctx, page.session, true).await
    } else {
        browser::begin_account_read(
            &page.ctx.db,
            page.session,
            page.ctx.config.settings.as_ref(),
        )
        .await
    } {
        Ok(session) => session,
        Err(error) => {
            return refused_care_history(
                page.ctx,
                None,
                &page.request_id,
                requested,
                authentication_error(error),
            )
            .await;
        }
    };
    let actor = HistoryActor::browser(&principal);
    let result = async {
        let subject = requested.ok_or_else(bad_filters)?;
        let Query(filters) = filters.map_err(|_| bad_filters())?;
        let viewer = health_timeline::viewer(&transaction, &actor, subject).await?;
        let account_person = viewer.account_person;
        let read_only = !matches!(action, Action::Weights(_));
        let output = execute(&transaction, &actor, page, viewer, filters, action).await?;
        record_scoped_access(
            &transaction,
            &actor,
            &page.request_id,
            AccessOutcome::Read,
            ReadScope::CareHistory(Some(subject)),
        )
        .await?;
        principal
            .revalidate_account_person(&transaction, account_person)
            .await?;
        if read_only {
            page.view.check_history(&principal, &transaction).await?;
        }
        history::authorize_subject(&transaction, &actor, subject).await?;
        Ok::<_, OperationError>(output)
    }
    .await;
    match result {
        Ok(response) => match transaction.commit().await {
            Ok(()) => response,
            Err(error) => operation_error(error.into()),
        },
        Err(error) => {
            if let Err(rollback) = transaction.rollback().await {
                return operation_error(rollback.into());
            }
            refused_care_history(
                page.ctx,
                Some(&actor),
                &page.request_id,
                requested,
                operation_error(error),
            )
            .await
        }
    }
}

fn bad_filters() -> OperationError {
    OperationError::Validation {
        details: json!({"errors": {"dates": ["Enter a start and end date in order."]}}),
    }
}

fn page_url(base: &str, filters: &Filters) -> Result<String, OperationError> {
    let query = serde_urlencoded::to_string(filters).map_err(|_| OperationError::Unavailable)?;
    Ok(format!("{base}?{query}"))
}

async fn execute(
    transaction: &DatabaseTransaction,
    actor: &HistoryActor,
    page: &AccountPage<'_>,
    viewer: Viewer,
    mut filters: Filters,
    action: Action,
) -> Result<Response, OperationError> {
    let stamp = viewer.stamp(actor);
    if matches!(action, Action::CheckAuthority) {
        let current = page
            .headers
            .get("x-medtracker-timeline-state")
            .and_then(|state| state.to_str().ok())
            == Some(stamp.as_str());
        return Ok(if current {
            StatusCode::NO_CONTENT
        } else {
            StatusCode::CONFLICT
        }
        .into_response());
    }
    let today = Utc::now().with_timezone(&viewer.zone).date_naive();
    let (from, to) = filters.range(today).ok_or_else(bad_filters)?;
    filters.from = Some(from);
    filters.to = Some(to);
    let history_url = format!("/profile/care-history/{}", viewer.subject.get());
    let base = format!("{history_url}/timeline");
    let current_url = page_url(&base, &filters)?;
    if let Action::Weights(form) = action {
        let Form(form) = form.map_err(|_| bad_filters())?;
        if form.viewer != actor.account_id().get()
            || form.subject != viewer.subject.get()
            || page.token.verify(&form.authenticity_token).is_err()
        {
            return Err(OperationError::Forbidden);
        }
        let revision = if form.revision.is_empty() {
            None
        } else {
            Some(form.revision.parse::<Uuid>().map_err(|_| bad_filters())?)
        };
        health_timeline::set_visibility(transaction, actor, viewer.subject, revision, form.visible)
            .await?;
        return Ok(Redirect::to(&current_url).into_response());
    }
    let locale = report_pdf::locale(
        page.headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("en"),
    );
    let labels = report_pdf::translations(locale).map_err(|_| OperationError::Unavailable)?;
    let mut data = crate::controllers::medications::rendering::appearance_context();
    data["title"] = labels["profiles"]["personal"]["timeline"]["title"].clone();
    data["lang"] = json!(locale);
    data["person_name"] = json!(viewer.name);
    data["calendar_zone"] = json!(viewer.zone.name());
    data["care_history_url"] = json!(history_url);
    data["timeline_url"] = json!(base);
    data["timeline_check"] = json!(format!("{base}/authority"));
    data["timeline_state"] = json!(stamp);
    data["current_url"] = json!(current_url);
    data["from"] = json!(from);
    data["to"] = json!(to);
    data["from_label"] = json!(crate::views::local_date(from, &labels));
    data["to_label"] = json!(crate::views::local_date(to, &labels));
    data["filter"] = json!(filters.kind);
    let template = match action {
        Action::List => {
            data["timeline"] = list(
                transaction,
                &viewer,
                &filters,
                TimelineRange { from, to },
                today,
                &base,
                &labels,
            )
            .await?;
            data["authenticity_token"] = json!(
                page.token
                    .authenticity_token()
                    .map_err(|_| OperationError::Unavailable)?
            );
            data["weights_url"] = json!(page_url(&format!("{base}/weights"), &filters)?);
            data["weight_preference"] = json!(viewer.preference);
            data["viewer_id"] = json!(actor.account_id().get());
            data["subject_id"] = json!(viewer.subject.get());
            "profile/health-timeline.html"
        }
        Action::Source(kind, id) => {
            let kind = Kind::parse(&kind).ok_or(OperationError::NotFound)?;
            let detail = health_timeline::source(transaction, &viewer, kind, &id).await?;
            data["back_url"] = json!(format!("{current_url}#{}", detail.row.anchor()));
            data["detail"] = json!(detail);
            "profile/health-timeline-source.html"
        }
        Action::Weights(_) | Action::CheckAuthority => unreachable!(),
    };
    data["labels"] = labels;
    format::render()
        .view(page.view, template, data)
        .map(IntoResponse::into_response)
        .map_err(|_error| OperationError::unavailable("personal_timeline_render"))
}

struct TimelineRange {
    from: NaiveDate,
    to: NaiveDate,
}

impl TimelineRange {
    fn previous(&self) -> Option<Self> {
        Some(Self {
            from: self.from.checked_sub_days(Days::new(7))?,
            to: self.from.pred_opt()?,
        })
    }

    fn next(&self, today: NaiveDate) -> Option<Self> {
        (self.to < today).then_some(())?;
        Some(Self {
            from: self.to.succ_opt()?,
            to: self.to.checked_add_days(Days::new(7))?.min(today),
        })
    }

    fn url(&self, base: &str, filters: &Filters) -> Result<String, OperationError> {
        page_url(
            base,
            &Filters {
                from: Some(self.from),
                to: Some(self.to),
                kind: filters.kind,
                after: None,
            },
        )
    }
}

async fn list(
    transaction: &DatabaseTransaction,
    viewer: &Viewer,
    filters: &Filters,
    range: TimelineRange,
    today: NaiveDate,
    base: &str,
    labels: &serde_json::Value,
) -> Result<serde_json::Value, OperationError> {
    let page = health_timeline::page(transaction, viewer, filters, range.from, range.to).await?;
    let query = serde_urlencoded::to_string(filters).map_err(|_| OperationError::Unavailable)?;
    let mut days = Vec::<(NaiveDate, Vec<serde_json::Value>, Vec<serde_json::Value>)>::new();
    for (position, row) in page.rows.into_iter().enumerate() {
        let day = row.day();
        if days.last().is_none_or(|(date, _, _)| *date != day) {
            days.push((day, Vec::new(), Vec::new()));
        }
        let (_, timed, untimed) = days.last_mut().ok_or(OperationError::Unavailable)?;
        let path = row.path();
        let mut url = format!("{base}/source/{path}?{query}");
        if let Some(entry) = path.strip_prefix("note/") {
            url.push_str(&format!("#entry-{entry}"));
        }
        let group = if row.timed() { timed } else { untimed };
        group.push(json!({"row": row, "url":url, "anchor":row.anchor(), "position":position + 1}));
    }
    let days = days.into_iter().map(|(date, timed, untimed)| {
        json!({"date":date, "label": crate::views::local_date(date, labels), "timed":timed, "untimed":untimed})
    }).collect::<Vec<_>>();
    Ok(json!({
        "days":days,
        "previous_week": range.previous().map(|week| week.url(base, filters)).transpose()?,
        "next_week": range.next(today).map(|week| week.url(base, filters)).transpose()?,
        "next_page": page.next.map(|after| page_url(base, &Filters { after: Some(after), ..filters.clone() })).transpose()?,
    }))
}
