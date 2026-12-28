mod chart;

use super::*;
use crate::models::care::measurements::trends::{
    Display, Period,
    preferences::{self, Choices},
};
use axum::Json;
use chrono::NaiveDate;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Part {
    Chart,
    State,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(in crate::controllers::people) struct Location {
    locale: String,
    point: Option<NaiveDate>,
    part: Option<Part>,
    personal: Option<u8>,
    weekly: Option<u8>,
    stamp: Option<String>,
    confirm_history: Option<u8>,
    updated: Option<u8>,
}

impl shell::ReadQuery for Location {
    const GET_LOOKUP: access::MembershipLookup = access::MembershipLookup::Standard;
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::controllers::people) struct PreferenceForm {
    authenticity_token: String,
    viewer_id: i64,
    person_id: String,
    #[serde(default)]
    locale: String,
    point: Option<NaiveDate>,
    weekly: Option<u8>,
    saved_display: Display,
    saved_period: Period,
    display: Option<Display>,
    period: Option<Period>,
    open_history: Option<u8>,
}

pub(in crate::controllers::people) async fn no_store(mut response: Response) -> Response {
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

fn history_path(page: &Page) -> String {
    format!(
        "/households/{}/people/{}/measurements",
        page.slug, page.person.id
    )
}

fn trend_url(page: &Page, point: Option<NaiveDate>) -> String {
    let mut url = format!("{}/trend?locale={}", history_path(page), page.lang);
    if let Some(point) = point {
        url.push_str(&format!("&point={point}"));
    }
    url
}

pub(in crate::controllers::people) async fn index(
    State(ctx): State<AppContext>,
    Path(path): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    headers: HeaderMap,
    token: CsrfToken,
    ReadShellView {
        view,
        deferred,
        filters: location,
        ..
    }: ReadShellView<Location>,
) -> Response {
    let page = match Page::read(
        &ctx,
        &session,
        path,
        request,
        token,
        (view, deferred),
        &location.locale,
    )
    .await
    {
        Ok(page) => page,
        Err(response) => return response,
    };
    let fragment = matches!(location.part, Some(Part::Chart));
    let direction = headers
        .get("x-weight-direction")
        .and_then(|value| value.to_str().ok());
    match open(&page, location, direction).await {
        Ok((status, body)) => {
            let (tenant, view, token) = match page.finish(None).await {
                Ok(parts) => parts,
                Err(response) if fragment && response.status() == StatusCode::CONFLICT => {
                    return (StatusCode::CONFLICT, Json(json!({}))).into_response();
                }
                Err(response) => return response,
            };
            let response = match body {
                Open::State(value) => (status, Json(value)).into_response(),
                Open::Go(url) => (status, [(header::LOCATION, url)]).into_response(),
                Open::Template(template, data) => {
                    rendering::render(&view, &token, template, data, None)
                }
            };
            if response.status().is_server_error() {
                return response;
            }
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            response
        }
        Err(error) => operation_error(error),
    }
}

enum Open {
    State(Value),
    Go(String),
    Template(&'static str, Value),
}

async fn open(
    page: &Page,
    location: Location,
    direction: Option<&str>,
) -> DomainResult<(StatusCode, Open), OperationError> {
    let Admission::Read(read, _) = &page.admission else {
        return Err(OperationError::Unavailable);
    };
    let choices = read.choices;
    let stamp = choices.stamp(page.tenant(), &page.person.portable_id);
    let hidden = choices.display == Display::DirectionOnly;
    let state = matches!(location.part, Some(Part::State));
    if state
        && (!hidden || direction.is_none() || location.stamp.as_deref() != Some(stamp.as_str()))
    {
        return Ok((StatusCode::OK, Open::State(json!({ "stamp": stamp }))));
    }
    let fragment = matches!(location.part, Some(Part::Chart));
    if fragment && location.stamp.as_deref() != Some(stamp.as_str()) {
        return Ok((StatusCode::CONFLICT, Open::State(json!({}))));
    }

    let confirm_history = location.confirm_history == Some(1) && !state;
    let needs_confirmation = choices.display != Display::ReadingsAndAverage;
    let history_url = format!("{}?locale={}", history_path(page), page.lang);
    if confirm_history && !needs_confirmation && !fragment {
        return Ok((StatusCode::SEE_OTHER, Open::Go(history_url)));
    }

    let labels = report_pdf::translations(page.lang).map_err(|_| OperationError::Unavailable)?;
    let mut data = super::super::super::medications::rendering::appearance_context();
    let personal = !hidden
        && location.weekly.is_none()
        && location.point.is_none()
        && (!fragment || location.personal == Some(1));
    let mut trend = trend_url(page, location.point);
    if personal {
        trend.push_str("&personal=1");
    }
    data["weekly"] = json!(location.weekly == Some(1));
    data["personal"] = json!(personal);
    let today = Utc::now()
        .with_timezone(&page.principal().time_zone())
        .date_naive();
    data["title"] = labels["weight"]["trends"]["title"].clone();
    data["labels"] = labels;
    data["lang"] = json!(page.lang);
    data["slug"] = json!(page.slug);
    data["person"] = json!(page.person);
    data["viewer_id"] = json!(page.tenant().scope().actor.account_id);
    data["choices"] = json!(choices);
    data["hidden_figures"] = json!(hidden);
    data["needs_confirmation"] = json!(needs_confirmation);
    data["point"] = json!(location.point);
    data["confirm_history"] = json!(confirm_history);
    data["updated"] = json!(location.updated == Some(1));
    data["stamp"] = json!(stamp);
    data["trend_url"] = json!(trend_url(page, None));
    data["confirm_url"] = json!(format!("{trend}&confirm_history=1"));
    data["fragment_url"] = json!(format!("{trend}&part=chart&stamp={stamp}"));
    data["state_url"] = json!(format!("{trend}&part=state&stamp={stamp}"));
    data["current_url"] = json!(trend);
    data["health_url"] = json!(format!(
        "/households/{}/people/{}/health?locale={}",
        page.slug, page.person.id, page.lang
    ));
    data["history_url"] = json!(history_url);
    if !state && !fragment && !confirm_history {
        data["can_record"] = json!(page.can_record().await?);
        data["entry_url"] = json!(format!("{}/new?locale={}", history_path(page), page.lang));
    }

    if fragment || (hidden && !confirm_history) {
        if personal {
            let history = weight::trends::personal::load(read, &page.person.portable_id).await?;
            crate::controllers::api::care::record_browser_measurement_trends(
                page.tenant(),
                page.principal().provenance(),
            )
            .await?;
            data["history"] = json!(history);
            return Ok((
                StatusCode::OK,
                Open::Template("people/weight-personal.html", data),
            ));
        }
        let chart = chart::load(page, choices, today, location.point, &data["labels"]).await?;
        crate::controllers::api::care::record_browser_measurement_trends(
            page.tenant(),
            page.principal().provenance(),
        )
        .await?;
        if hidden && !fragment {
            let bytes =
                serde_json::to_vec(&(&stamp, today, page.principal().time_zone().name(), &chart))
                    .map_err(|_| OperationError::Unavailable)?;
            let token = hex::encode(Sha256::digest(bytes));
            if state {
                return Ok((
                    StatusCode::OK,
                    Open::State(json!({
                        "stamp": stamp, "matches": direction == Some(token.as_str())
                    })),
                ));
            }
            data["direction_token"] = json!(token);
        }
        data["chart"] = json!(chart);
    }
    let template = if fragment {
        "people/weight-trend-chart.html"
    } else {
        "people/weight-trend.html"
    };
    Ok((StatusCode::OK, Open::Template(template, data)))
}

pub(in crate::controllers::people) async fn save(
    State(ctx): State<AppContext>,
    Path(path): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(form): AxumForm<PreferenceForm>,
) -> Response {
    if token.verify(&form.authenticity_token).is_err() {
        return operation_error(OperationError::Forbidden);
    }
    let page = match Page::open(&ctx, &session, path, request, token, view, &form.locale).await {
        Ok(page) => page,
        Err(response) => return response,
    };
    let location = match apply(&page, form).await {
        Ok(url) => url,
        Err(error) => return operation_error(error),
    };
    if page.admission.into_tenant().commit().await.is_err() {
        return unavailable();
    }
    (StatusCode::SEE_OTHER, [(header::LOCATION, location)]).into_response()
}

async fn apply(page: &Page, form: PreferenceForm) -> DomainResult<String, OperationError> {
    if page.tenant().scope().actor.account_id != form.viewer_id
        || form.person_id != page.person.portable_id
    {
        return Err(OperationError::Forbidden);
    }

    let expected = Choices {
        display: form.saved_display,
        period: form.saved_period,
    };
    let change = match (form.display, form.period, form.open_history) {
        (Some(display), None, None) => preferences::Change::Display(display),
        (None, Some(period), None) => preferences::Change::Period(period),
        (None, None, Some(1)) => {
            preferences::read(page.tenant(), &form.person_id).await?;
            return Ok(format!("{}?locale={}", history_path(page), page.lang));
        }
        _ => return Err(crate::models::care::measurements::trends::invalid_range()),
    };
    preferences::write(page.tenant(), &form.person_id, expected, change).await?;
    let weekly = if form.period.is_some() || form.weekly == Some(1) {
        "&weekly=1"
    } else {
        ""
    };
    Ok(format!("{}&updated=1{weekly}", trend_url(page, form.point)))
}
