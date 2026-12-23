use super::medications::{
    authentication_error, begin, operation_error, rendering::appearance_context, request_id,
    unavailable,
};
use super::shell::{ReadShellView, ShellData, start_page};
use crate::controllers::shell::{ShellView as TeraView, ShellViewEngine as ViewEngine};
use crate::models::care::people::browser::{lock_report_actions, report_actions, report_identity};
use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    care::{
        follow_up_drafts, measurements::trends, person_selector, report_pdf, reports as report_data,
    },
    entities::person,
    errors::OperationError,
    ids::PersonId,
};
use axum::{
    Extension,
    extract::{
        Form, Query,
        rejection::{FormRejection, QueryRejection},
    },
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Redirect},
};
use axum_csrf::CsrfToken;
use axum_session::Session;
use axum_session_sqlx::SessionPgPool;
use chrono::{Datelike, Duration, Months, NaiveDate, Utc};
use loco_rs::{controller::middleware::request_id::LocoRequestId, prelude::*};
use sea_orm::{ColumnTrait, QueryFilter};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

mod appointments;
mod follow_up;
mod measurements;
mod plan_read;
pub(crate) mod weekly;

#[derive(Deserialize)]
struct ReportShell {}

impl super::shell::ReadQuery for ReportShell {
    const GET_LOOKUP: crate::models::access::MembershipLookup =
        crate::models::access::MembershipLookup::BrowserRead;
}

async fn commit_render(tenant: TenantTransaction, response: Response) -> Response {
    if !response.status().is_server_error() && tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}

#[derive(Default, Deserialize)]
struct Filters {
    person_id: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    include_medication_takes: Option<String>,
    status: Option<String>,
    report_zone: Option<ReportZone>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ReportZone {
    Household,
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/households")
        .add("/{slug}/reports", get(index))
        .add("/{slug}/reports/gp-appointment", get(appointments::index))
        .add(
            "/{slug}/reports/gp-appointment/publish",
            axum::routing::post(appointments::publish),
        )
        .add(
            "/{slug}/reports/gp-appointment/published/{person_id}/{id}",
            get(appointments::published),
        )
        .add(
            "/{slug}/reports/gp-appointment/save",
            axum::routing::post(appointments::save),
        )
        .add(
            "/{slug}/reports/measurements",
            get(measurements::index).post(measurements::submit),
        )
        .add(
            "/{slug}/reports/follow-up/{person_id}",
            get(follow_up::edit).post(follow_up::save),
        )
        .add(
            "/{slug}/reports/follow-up/{person_id}/{surface}",
            get(follow_up::plan),
        )
        .add(
            "/{slug}/reports/follow-up/{person_id}/plan.pdf",
            get(follow_up::pdf),
        )
        .add(
            "/{slug}/reports/shared-follow-up",
            get(follow_up::share::received),
        )
        .add(
            "/{slug}/reports/follow-up/{person_id}/shares/{task}",
            get(follow_up::share::picker).post(follow_up::share::change),
        )
        .add(
            "/{slug}/reports/follow-up/{person_id}/tasks/{task}",
            post(follow_up::change_task),
        )
        .add("/{slug}/reports/weekly/{week}", get(weekly::show))
        .add(
            "/{slug}/reports/health-history",
            get(gp_download).post(gp_download_post),
        )
        .add("/{slug}/medicine-reviews/report", get(review_download))
}

fn date(value: Option<&str>, fallback: NaiveDate) -> Option<NaiveDate> {
    value.map_or(Some(fallback), |value| {
        (value.len() == 10
            && value.bytes().enumerate().all(|(index, byte)| {
                if index == 4 || index == 7 {
                    byte == b'-'
                } else {
                    byte.is_ascii_digit()
                }
            }))
        .then(|| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
        .flatten()
    })
}

fn ordinary_dates(filters: &Filters, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let end = date(filters.end_date.as_deref(), today)?;
    let start = date(filters.start_date.as_deref(), end - Duration::days(6))?;
    (start <= end && (end - start).num_days() <= 180).then_some((start, end))
}

fn gp_dates(filters: &Filters, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let end = date(filters.end_date.as_deref(), today)?;
    let start = date(
        filters.start_date.as_deref(),
        end.checked_sub_months(Months::new(12))?,
    )?;
    (start <= end && (end - start).num_days() <= 366).then_some((start, end))
}

fn page(
    view: &TeraView,
    token: &CsrfToken,
    slug: &str,
    mut data: Value,
    status: StatusCode,
    language: &str,
) -> Response {
    let selected = report_pdf::locale(language);
    let Ok(labels) = report_pdf::translations(selected) else {
        return unavailable();
    };
    let Ok(authenticity_token) = token.authenticity_token() else {
        return unavailable();
    };
    if let Some(key) = data["error_key"].as_str() {
        data["error"] = labels["reports"][key].clone();
    }
    let mut context = appearance_context();
    context["slug"] = json!(slug);
    context["title"] = json!(labels["reports"]["index"]["title"]);
    context["lang"] = json!(selected);
    context["labels"] = labels;
    context["authenticity_token"] = json!(authenticity_token);
    context["report"] = data;
    match format::render().view(view, "reports/index.html", context) {
        Ok(response) => (
            status,
            token.clone(),
            [(header::CACHE_CONTROL, "no-store")],
            response,
        )
            .into_response(),
        Err(_) => unavailable(),
    }
}

fn selected_person<'a>(
    people: &'a [person::Model],
    person_id: Option<&str>,
) -> Result<Option<&'a person::Model>, OperationError> {
    match person_id.filter(|id| !id.is_empty()) {
        Some(id) => people
            .iter()
            .find(|person| person.id.to_string() == id)
            .map(Some)
            .ok_or(OperationError::NotFound),
        None => Ok(None),
    }
}

async fn selector(
    tenant: &TenantTransaction,
    people: &[person::Model],
    selected: Option<&person::Model>,
) -> Result<Value, OperationError> {
    let choices = person_selector::options(tenant, people).await?;
    Ok(selector_data(&choices, selected))
}

fn selector_data(
    choices: &[person_selector::PersonOption],
    selected: Option<&person::Model>,
) -> Value {
    let current =
        selected.and_then(|person| choices.iter().find(|choice| choice.id.get() == person.id));
    json!({
        "people": choices,
        "selected": current.map(|person| person.id),
        "selected_name": current.map(|person| &person.name),
        "selected_initials": current.map(|person| &person.initials),
        "selected_avatar_key": current.and_then(|person| person.avatar_key),
        "selected_avatar": current.is_some_and(|person| person.avatar),
        "selected_gravatar_url": current.and_then(|person| person.gravatar_url.as_deref()),
    })
}

fn view_people<'a>(
    rows: impl IntoIterator<Item = &'a person::Model>,
) -> Vec<report_data::ReportPerson> {
    rows.into_iter()
        .map(|row| report_data::ReportPerson {
            id: row.id,
            id_string: row.id.to_string(),
            name: row.name.clone(),
        })
        .collect()
}

struct InvalidReport<'a> {
    filters: &'a Filters,
    key: &'a str,
    gp_draft: Option<Value>,
}

async fn invalid_page(
    view: &TeraView,
    token: &CsrfToken,
    slug: &str,
    language: &str,
    tenant: TenantTransaction,
    invalid: InvalidReport<'_>,
) -> Response {
    let InvalidReport {
        filters,
        key,
        gp_draft,
    } = invalid;
    let people = match report_data::accessible_people(&tenant, PersonAccess::View).await {
        Ok(people) => people,
        Err(error) => return operation_error(error),
    };
    let manageable = match report_data::accessible_people(&tenant, PersonAccess::Manage).await {
        Ok(people) => people,
        Err(error) => return operation_error(error),
    };
    let selected = match selected_person(&people, filters.person_id.as_deref()) {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let selector = match selector(&tenant, &people, selected).await {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let viewer_id = tenant.scope().actor.account_id;
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    page(
        view,
        token,
        slug,
        json!({
            "error_key": key,
            "selector": selector,
            "manageable_people": view_people(&manageable),
            "start_date": filters.start_date,
            "end_date": filters.end_date,
            "include_medication_takes": filters.include_medication_takes.as_deref() == Some("1"),
            "household_report_zone": filters.report_zone.is_some(),
            "viewer_id": viewer_id,
            "gp_draft": gp_draft,
        }),
        StatusCode::UNPROCESSABLE_ENTITY,
        language,
    )
}

fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn report_redirect(slug: &str) -> Response {
    no_store(Redirect::to(&format!("/households/{slug}/reports")).into_response())
}

async fn selection(
    tenant: &TenantTransaction,
    id: &str,
    level: PersonAccess,
) -> Result<person::Model, OperationError> {
    let Some(id) = id.parse::<i64>().ok().filter(|id| *id > 0) else {
        return Err(OperationError::NotFound);
    };
    let person = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.eq(id))
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    match access::require_person_access(tenant, person.id, level).await {
        Ok(()) => Ok(person),
        Err(OperationError::Forbidden) => Err(OperationError::NotFound),
        Err(error) => Err(error),
    }
}

#[allow(clippy::too_many_arguments)]
async fn index(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ReadShellView {
        mut view, deferred, ..
    }: ReadShellView<ReportShell>,
    query: std::result::Result<Query<Filters>, QueryRejection>,
) -> Response {
    let request_id = request_id(request);
    let browser = match start_page(&ctx, &session, &slug, request_id).await {
        Ok(value) => value,
        Err(response) => return *response,
    };
    let principal = &browser.principal;
    let tenant = &browser.tenant;
    let language = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("en");
    let Query(filters) = match query {
        Ok(value) => value,
        Err(_) => return report_redirect(&slug),
    };
    let now = Utc::now();
    let personal_zone = principal.time_zone();
    let today = now.with_timezone(&personal_zone).date_naive();
    let zone = match filters.report_zone {
        Some(ReportZone::Household) => {
            match crate::models::care::weekly_recap::household_zone(tenant).await {
                Ok(zone) => zone,
                Err(error) => return operation_error(error),
            }
        }
        None => personal_zone,
    };
    let report_today = now.with_timezone(&zone).date_naive();
    let mut portraits =
        match crate::models::profile::shell_identity::participant_portraits(tenant).await {
            Ok(rows) => rows,
            Err(error) => return operation_error(error),
        };
    let people = &mut portraits.people;
    people.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    portraits
        .options
        .sort_by(|a, b| a.name.cmp(&b.name).then(a.id.get().cmp(&b.id.get())));
    if !access::can_manage_household(tenant)
        && !people
            .iter()
            .any(|p| p.id == tenant.membership().person_id && report_data::is_adult(p, today))
    {
        return operation_error(OperationError::Forbidden);
    }
    let selected = match selected_person(people, filters.person_id.as_deref()) {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let locked = match lock_report_actions(&browser, people, today).await {
        Ok(locked) => locked,
        Err(error) => return operation_error(error),
    };
    let result = async {
        let (start, end) =
            ordinary_dates(&filters, report_today).ok_or(OperationError::Validation {
                details: json!({"error":"Report date range is invalid"}),
            })?;
        let selected_rows = selected.map_or(people.as_slice(), std::slice::from_ref);
        let mut data =
            report_data::ordinary_history(tenant, selected_rows, start, end, now, zone).await?;
        data.include_medication_takes =
            Some(filters.include_medication_takes.as_deref() == Some("1"));
        let membership = tenant.membership();
        let viewer = hex::encode(Sha256::digest(format!(
            "reports-view:{}:{}:{}:{}:{}:{}:{}",
            principal.provenance().reference,
            membership.household_id,
            membership.id,
            membership.person_id,
            membership.permissions_version,
            membership.role,
            zone
        )));

        let mut page = json!(data);
        page["viewer"] = json!(viewer);
        page["viewer_id"] = json!(principal.account_id());
        page["household_report_zone"] = json!(filters.report_zone.is_some());
        page["has_shared_follow_up"] = json!(follow_up_drafts::shares::has_received(tenant).await?);
        if follow_up_drafts::reminders::has_due(tenant, now).await? {
            page["due_follow_up_person"] = json!(membership.person_id);
        }
        if let Some(subject) = selected.map(|person| PersonId::from_database(person.id))
            && follow_up_drafts::can_edit(tenant, subject).await?
        {
            let state = follow_up_drafts::entry_state(tenant, subject).await?;
            page["follow_up"] = json!({
                "person_id": subject.get(),
                "has_draft": state.is_some(),
                "has_plan": state.unwrap_or(false),
            });
        }
        Ok::<_, OperationError>(page)
    }
    .await;
    let (mut data, status) = match result {
        Ok(data) => (data, StatusCode::OK),
        Err(error @ OperationError::Validation { .. }) => {
            let end = date(filters.end_date.as_deref(), report_today);
            let start =
                end.and_then(|end| date(filters.start_date.as_deref(), end - Duration::days(6)));
            let Some((start, end)) = start
                .zip(end)
                .filter(|(start, end)| (*end - *start).num_days() <= 180)
            else {
                return report_redirect(&slug);
            };
            let filters = Filters {
                start_date: Some(start.to_string()),
                end_date: Some(end.to_string()),
                ..filters
            };
            let key = if crate::models::care::dose_occurrences::is_capacity_error(&error) {
                "projection_capacity_exceeded"
            } else {
                "end_before_start"
            };
            (
                json!({
                    "error_key":key, "start_date":filters.start_date,"end_date":filters.end_date,
                    "include_medication_takes":filters.include_medication_takes.as_deref()==Some("1"),
                    "household_report_zone":filters.report_zone.is_some(),"viewer_id":principal.account_id(),
                    "gp_draft": null
                }),
                StatusCode::UNPROCESSABLE_ENTITY,
            )
        }
        Err(error) => return operation_error(error),
    };
    let (identity, managed) = match report_actions(
        &browser,
        locked,
        people,
        today,
        &mut portraits.options,
        portraits.current_gravatars,
    )
    .await
    {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    if data.get("follow_up").is_some() && selected.is_some_and(|row| !managed.contains(&row.id)) {
        return operation_error(OperationError::Forbidden);
    }
    data["selector"] = selector_data(&portraits.options, selected);
    data["manageable_people"] = json!(view_people(
        people.iter().filter(|row| managed.contains(&row.id))
    ));
    let (tenant, layout) = ShellData::from_page(browser, identity);
    if let Some(shell) = deferred
        && let Err(response) = shell.attach(&mut view, &slug, &token, layout)
    {
        return *response;
    }
    commit_render(tenant, page(&view, &token, &slug, data, status, language)).await
}

async fn gp_download(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    ReadShellView { view, .. }: ReadShellView<ReportShell>,
    query: std::result::Result<Query<Filters>, QueryRejection>,
) -> Response {
    let filters = query.ok().map(|Query(filters)| filters);
    gp_response(
        DownloadContext {
            ctx: &ctx,
            session: &session,
            slug: &slug,
        },
        &view,
        &headers,
        &request_id(request),
        filters,
        None,
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GpDownloadForm {
    authenticity_token: String,
    viewer_id: i64,
    person_id: String,
    start_date: String,
    end_date: String,
    include_medication_takes: Option<String>,
    weekly_weight: Option<String>,
}

#[derive(Clone, Copy)]
struct GpConsent<'a> {
    token: &'a CsrfToken,
    viewer_id: i64,
    weekly_weight: bool,
}

async fn gp_download_post(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    (headers, request): (HeaderMap, Option<Extension<LocoRequestId>>),
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    form: std::result::Result<Form<GpDownloadForm>, FormRejection>,
) -> Response {
    let Ok(Form(form)) = form else {
        return no_store(StatusCode::UNPROCESSABLE_ENTITY.into_response());
    };
    if token.verify(&form.authenticity_token).is_err() {
        return no_store(operation_error(OperationError::Forbidden));
    }
    for choice in [
        form.include_medication_takes.as_deref(),
        form.weekly_weight.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if choice != "1" {
            return no_store(StatusCode::UNPROCESSABLE_ENTITY.into_response());
        }
    }
    let consent = GpConsent {
        token: &token,
        viewer_id: form.viewer_id,
        weekly_weight: form.weekly_weight.is_some(),
    };
    let filters = Filters {
        person_id: Some(form.person_id),
        start_date: Some(form.start_date),
        end_date: Some(form.end_date),
        include_medication_takes: form.include_medication_takes,
        ..Filters::default()
    };
    no_store(
        gp_response(
            DownloadContext {
                ctx: &ctx,
                session: &session,
                slug: &slug,
            },
            &view,
            &headers,
            &request_id(request),
            Some(filters),
            Some(consent),
        )
        .await,
    )
}

async fn gp_response(
    context: DownloadContext<'_>,
    view: &TeraView,
    headers: &HeaderMap,
    request_id: &str,
    filters: Option<Filters>,
    consent: Option<GpConsent<'_>>,
) -> Response {
    let (principal, tenant) = if consent.is_none() {
        match start_page(
            context.ctx,
            context.session,
            context.slug,
            request_id.to_owned(),
        )
        .await
        {
            Ok(page) => (page.principal, page.tenant),
            Err(response) => return *response,
        }
    } else {
        match begin(context.ctx, context.session, context.slug, request_id).await {
            Ok(value) => value,
            Err(error) => return authentication_error(error),
        }
    };
    if consent.is_some_and(|consent| consent.viewer_id != principal.account_id()) {
        return operation_error(OperationError::Forbidden);
    }
    let Some(filters) = filters else {
        return report_redirect(context.slug);
    };
    let now = Utc::now();
    let viewer_today = now.with_timezone(&principal.time_zone()).date_naive();
    let include_weight = consent.is_some_and(|consent| consent.weekly_weight);
    let selected = async {
        if !access::can_manage_household(&tenant)
            && !report_data::actor_adult(&tenant, viewer_today).await?
        {
            return Err(OperationError::Forbidden);
        }
        let id = filters
            .person_id
            .as_deref()
            .filter(|id| id.parse::<i64>().is_ok_and(|value| value > 0))
            .ok_or(OperationError::Validation {
                details: json!({"error":"Select one person"}),
            })?;
        selection(&tenant, id, PersonAccess::Manage).await
    }
    .await;
    let person = match selected {
        Ok(person) => person,
        Err(OperationError::Validation { .. }) if consent.is_none() => {
            return report_redirect(context.slug);
        }
        Err(error) => return operation_error(error),
    };
    let care_zone = match crate::models::care::weekly_recap::household_zone(&tenant).await {
        Ok(zone) => zone,
        Err(error) => return operation_error(error),
    };
    let care_today = now.with_timezone(&care_zone).date_naive();
    let language = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("en");
    let include_takes = filters.include_medication_takes.as_deref() == Some("1");
    let valid_range = gp_dates(&filters, care_today)
        .filter(|(start, end)| consent.is_none() || (start.year() > 0 && end.year() > 0));
    let Some((start, end)) = valid_range else {
        let Some(consent) = consent else {
            return report_redirect(context.slug);
        };
        let selected_dates = date(filters.start_date.as_deref(), care_today)
            .zip(date(filters.end_date.as_deref(), care_today))
            .filter(|(start, end)| start.year() > 0 && end.year() > 0);
        let Some((start, end)) = selected_dates else {
            return operation_error(OperationError::Validation {
                details: json!({"error":"Report date range is invalid"}),
            });
        };
        let key = if start > end {
            "end_before_start"
        } else {
            "gp_date_range_too_large"
        };
        let main_filters = Filters {
            start_date: Some((viewer_today - Duration::days(6)).to_string()),
            end_date: Some(viewer_today.to_string()),
            ..Filters::default()
        };
        return invalid_page(
            view,
            consent.token,
            context.slug,
            language,
            tenant,
            InvalidReport {
                filters: &main_filters,
                key,
                gp_draft: Some(json!({
                    "person_id": person.id,
                    "start_date": start,
                    "end_date": end,
                    "include_medication_takes": include_takes,
                })),
            },
        )
        .await;
    };
    let result = async {
        let history =
            report_data::gp_history(&tenant, &person, start, end, include_takes, now, care_zone)
                .await?;
        let mut data = report_data::gp_history_pdf(history, care_zone, include_takes);
        if include_weight {
            data.weekly_weight =
                Some(trends::report_weeks(&tenant, &person.portable_id, start, end, care_today).await?);
        }
        Ok::<_, OperationError>((data, format!("medtracker-health-history-{start}-to-{end}.pdf"), json!({"person_id":person.id,"start_date":start.to_string(),"end_date":end.to_string(),"include_medication_takes":include_takes}), vec![person.id]))
    }.await;
    let (data, filename, metadata, people) = match result {
        Ok(value) => value,
        Err(OperationError::Validation { .. }) if consent.is_none() => {
            return report_redirect(context.slug);
        }
        Err(error) => return operation_error(error),
    };
    let payload = DownloadPayload {
        data: report_pdf::Document::Gp(data),
        filename: &filename,
        event_type: "health_history_report.downloaded",
        metadata,
        account: principal.account_id(),
        level: PersonAccess::Manage,
        people,
    };
    if consent.is_none() {
        health_download(context, tenant, view, payload, request_id, language).await
    } else {
        download(context, tenant, view, payload, request_id, language).await
    }
}

async fn review_download(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    super::shell::ReadShellView { view, .. }: super::shell::ReadShellView<
        super::review_prompts::ReviewShell,
    >,
    query: std::result::Result<Query<Filters>, QueryRejection>,
) -> Response {
    let request_id = request_id(request);
    let page = match super::shell::start_page(&ctx, &session, &slug, request_id.clone()).await {
        Ok(page) => page,
        Err(response) => return *response,
    };
    let principal = page.principal;
    let tenant = page.tenant;
    let Query(filters) = match query {
        Ok(value) => value,
        Err(_) => {
            return operation_error(OperationError::Validation {
                details: json!({"error":"Report parameters are invalid"}),
            });
        }
    };
    let today = Utc::now()
        .with_timezone(&principal.time_zone())
        .date_naive();
    let result = async {
        if !report_data::actor_adult(&tenant, today).await? {
            return Err(OperationError::Forbidden);
        }
        if filters.start_date.is_some()
            || filters.end_date.is_some()
            || filters.include_medication_takes.is_some()
        {
            return Err(OperationError::Validation {
                details: json!({"error":"Report parameters are invalid"}),
            });
        }
        let people = report_data::accessible_people(&tenant, PersonAccess::View).await?;
        let selected: Vec<person::Model> = match filters.person_id.as_deref() {
            Some(id) if !id.is_empty() => people
                .into_iter()
                .filter(|person| person.id.to_string() == id)
                .collect(),
            _ => people,
        };
        let people: Vec<i64> = selected.iter().map(|person| person.id).collect();
        let data = report_data::household_medication_reviews(
            &tenant,
            &selected,
            filters.status.as_deref(),
            Utc::now(),
            today,
        )
        .await?;
        Ok::<_, OperationError>((
            data,
            format!("medtracker-medication-review-{today}.pdf"),
            json!({"status":filters.status}),
            people,
        ))
    }
    .await;
    let (data, filename, metadata, people) = match result {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let language = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("en");
    download(
        DownloadContext {
            ctx: &ctx,
            session: &session,
            slug: &slug,
        },
        tenant,
        &view,
        DownloadPayload {
            data: report_pdf::Document::Review(data),
            filename: &filename,
            event_type: "medication_review_report.downloaded",
            metadata,
            account: principal.account_id(),
            level: PersonAccess::View,
            people,
        },
        &request_id,
        language,
    )
    .await
}

struct DownloadPayload<'a> {
    data: report_pdf::Document,
    filename: &'a str,
    event_type: &'a str,
    metadata: Value,
    account: i64,
    level: PersonAccess,
    people: Vec<i64>,
}

struct DownloadContext<'a> {
    ctx: &'a AppContext,
    session: &'a Session<SessionPgPool>,
    slug: &'a str,
}

async fn download(
    context: DownloadContext<'_>,
    tenant: TenantTransaction,
    view: &TeraView,
    payload: DownloadPayload<'_>,
    request_id: &str,
    language: &str,
) -> Response {
    let DownloadPayload {
        data,
        filename,
        event_type,
        metadata,
        account,
        level,
        people,
    } = payload;
    let kind = data.kind();
    let selection = match &data {
        report_pdf::Document::Review(report) => {
            Some(crate::models::care::review_prompts::page::ReportSelection::new(&tenant, report))
        }
        _ => None,
    };
    let (weight_access, selected_notes) = match &data {
        report_pdf::Document::Measurements(report) => {
            (report.weight_access(), report.selected_notes())
        }
        _ => (None, Vec::new()),
    };
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    let rendered = render_document(view, data, language).await;
    let bytes = match rendered {
        Some(bytes) => bytes,
        None => {
            return no_store(
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Report is temporarily unavailable",
                )
                    .into_response(),
            );
        }
    };
    let mut metadata = metadata;
    metadata["format"] = json!("pdf");
    metadata["outcome"] = json!("success");
    if let Some(selection) = selection {
        let page = match super::shell::start_page(
            context.ctx,
            context.session,
            context.slug,
            request_id.to_owned(),
        )
        .await
        {
            Ok(page) => page,
            Err(response) => return *response,
        };
        if page.principal.account_id() != account {
            return operation_error(OperationError::Forbidden);
        }
        if report_data::record_download(&page.tenant, event_type, metadata)
            .await
            .is_err()
        {
            return unavailable();
        }
        if let Err(error) = selection.verify(&page, &people).await {
            return operation_error(error);
        }
        if page.tenant.commit().await.is_err() {
            return unavailable();
        }
    } else {
        let (principal, tenant) =
            match begin(context.ctx, context.session, context.slug, request_id).await {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
        if principal.account_id() != account {
            return operation_error(OperationError::Forbidden);
        }
        let zone = if matches!(kind, report_pdf::Kind::Measurements) {
            match crate::models::care::weekly_recap::household_zone(&tenant).await {
                Ok(zone) => zone,
                Err(error) => return operation_error(error),
            }
        } else {
            principal.time_zone()
        };
        let today = Utc::now().with_timezone(&zone).date_naive();
        let permitted = match kind {
            report_pdf::Kind::GpHistory
            | report_pdf::Kind::OrdinaryHistory
            | report_pdf::Kind::Measurements => {
                if access::can_manage_household(&tenant) {
                    true
                } else {
                    match report_data::actor_adult(&tenant, today).await {
                        Ok(adult) => adult,
                        Err(error) => return operation_error(error),
                    }
                }
            }
            report_pdf::Kind::MedicationReview => return unavailable(),
        };
        if !permitted {
            return operation_error(OperationError::Forbidden);
        }
        let accessible = match report_data::accessible_people(&tenant, level).await {
            Ok(people) => people,
            Err(error) => return operation_error(error),
        };
        for person in accessible
            .iter()
            .filter(|person| people.contains(&person.id))
        {
            if let Err(error) = report_data::measurement::require_weight_access(
                &tenant,
                &person.portable_id,
                weight_access,
            )
            .await
            {
                return operation_error(error);
            }
            if let Err(error) = report_data::measurement::require_current_notes(
                &tenant,
                &person.portable_id,
                &selected_notes,
            )
            .await
            {
                return operation_error(error);
            }
        }
        let accessible: std::collections::HashSet<i64> =
            accessible.into_iter().map(|person| person.id).collect();
        if people.iter().any(|id| !accessible.contains(id)) {
            return operation_error(OperationError::Forbidden);
        }
        if report_data::record_download(&tenant, event_type, metadata)
            .await
            .is_err()
            || tenant.commit().await.is_err()
        {
            return unavailable();
        }
    }
    let disposition = format!("attachment; filename=\"{filename}\"");
    pdf_response(bytes, disposition, request_id)
}

async fn render_document(
    view: &TeraView,
    data: report_pdf::Document,
    language: &str,
) -> Option<Vec<u8>> {
    let view = view.document_engine();
    let language = language.to_owned();
    tokio::task::spawn_blocking(move || report_pdf::render(&view, data, &language))
        .await
        .ok()?
        .ok()
}

async fn health_download(
    context: DownloadContext<'_>,
    tenant: TenantTransaction,
    view: &TeraView,
    payload: DownloadPayload<'_>,
    request_id: &str,
    language: &str,
) -> Response {
    let member = tenant.membership();
    let expected = (
        tenant.scope().household_id,
        member.id,
        member.permissions_version,
    );
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    let Some(bytes) = render_document(view, payload.data, language).await else {
        return no_store(
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Report is temporarily unavailable",
            )
                .into_response(),
        );
    };
    let page = match start_page(
        context.ctx,
        context.session,
        context.slug,
        request_id.to_owned(),
    )
    .await
    {
        Ok(page) => page,
        Err(response) => return *response,
    };
    let tenant = &page.tenant;
    let member = tenant.membership();
    if page.principal.account_id() != payload.account
        || expected
            != (
                tenant.scope().household_id,
                member.id,
                member.permissions_version,
            )
    {
        return operation_error(OperationError::Forbidden);
    }
    let mut metadata = payload.metadata;
    metadata["format"] = json!("pdf");
    metadata["outcome"] = json!("success");
    if report_data::record_download(tenant, payload.event_type, metadata)
        .await
        .is_err()
    {
        return unavailable();
    }
    let today = Utc::now()
        .with_timezone(&page.principal.time_zone())
        .date_naive();
    if let Err(error) =
        crate::models::care::people::browser::verify_health_download(&page, &payload.people, today)
            .await
    {
        return operation_error(error);
    }
    if page.tenant.commit().await.is_err() {
        return unavailable();
    }
    let filename = payload.filename;
    let disposition = format!("attachment; filename=\"{filename}\"");
    pdf_response(bytes, disposition, request_id)
}

fn pdf_response(bytes: Vec<u8>, disposition: String, request_id: &str) -> Response {
    let mut response = (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/pdf"),
            ),
            (
                header::CONTENT_DISPOSITION,
                HeaderValue::from_str(&disposition).expect("controlled filename"),
            ),
        ],
        bytes,
    )
        .into_response();
    response.headers_mut().insert(
        "x-request-id",
        HeaderValue::from_str(request_id).expect("request UUID"),
    );
    no_store(response)
}
