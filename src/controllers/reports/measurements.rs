use std::collections::HashMap;

use crate::models::care::{
    measurements::{Kind, bmi, trends},
    reports::measurement::{self, Range, Report, Units, WeightAverage},
    weekly_recap::household_zone,
};
use chrono::Days;
use uuid::Uuid;

use super::*;

#[derive(Default, Deserialize)]
pub(super) struct Selection {
    person_id: Option<i64>,
    kind: Option<Kind>,
    history: Option<bool>,
    from: Option<NaiveDate>,
    through: Option<NaiveDate>,
    locale: Option<String>,
}

pub(super) async fn index(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
    token: CsrfToken,
    ReadShellView {
        mut view, deferred, ..
    }: ReadShellView<ReportShell>,
    selection: std::result::Result<Query<Selection>, QueryRejection>,
) -> Response {
    let Ok(Query(selection)) = selection else {
        return no_store(operation_error(measurement::invalid()));
    };
    let page = match start_page(&ctx, &session, &slug, request_id(request)).await {
        Ok(value) => value,
        Err(response) => return no_store(*response),
    };
    let (people, today) = match people_and_today(&page.tenant).await {
        Ok(value) => value,
        Err(error) => return no_store(operation_error(error)),
    };
    if selection
        .person_id
        .is_some_and(|id| !people.iter().any(|person| person.id == id))
    {
        return no_store(operation_error(OperationError::Forbidden));
    }
    let id = selection
        .person_id
        .or_else(|| people.first().map(|person| person.id));
    let history = selection
        .kind
        .filter(|_| selection.history == Some(true) && selection.person_id.is_some())
        .map(|kind| HistoryOrigin {
            kind,
            dates: selection
                .from
                .zip(selection.through)
                .filter(|(start, end)| start <= end && *end <= today),
        });
    let kinds: Vec<_> = selection.kind.into_iter().collect();
    let identity = match report_identity(&page, &people, today).await {
        Ok(identity) => identity,
        Err(error) => return no_store(operation_error(error)),
    };
    let viewer = page.principal.account_id();
    let (tenant, layout) = ShellData::from_page(page, identity);
    if let Some(shell) = deferred
        && let Err(response) = shell.attach(&mut view, &slug, &token, layout)
    {
        return *response;
    }
    let response = render_page(
        &view,
        &token,
        Page {
            slug: &slug,
            language: language(selection.locale.as_deref(), &headers),
            viewer,
            people,
            person: id,
            history,
            kinds,
            report: None,
            range: Range {
                start: today - Days::new(6),
                end: today,
            },
            has_photos: false,
        },
    );
    commit_render(tenant, response).await
}

#[derive(Clone, Copy)]
enum Output {
    Preview,
    Csv,
    Pdf,
}

struct HistoryOrigin {
    kind: Kind,
    dates: Option<(NaiveDate, NaiveDate)>,
}

struct Request {
    history: Option<HistoryOrigin>,
    csrf: String,
    viewer: i64,
    person: i64,
    range: Range,
    kinds: Vec<Kind>,
    notes: HashMap<Uuid, i64>,
    output: Output,
    readings: bool,
    summary: bool,
    charts: bool,
    units: Units,
    bmi: bool,
    weight_average: Option<trends::Period>,
    reveal_weight: bool,
    include_photos: bool,
    locale: Option<String>,
}

impl Request {
    fn parse(fields: Vec<(String, String)>) -> std::result::Result<Self, OperationError> {
        let mut values = HashMap::new();
        let mut notes = HashMap::new();
        for (name, value) in fields {
            if name == "note_id" {
                let (id, version) = crate::models::care::measurements::note_revision(&value)
                    .ok_or_else(measurement::invalid)?;
                if notes.insert(id, version).is_some() {
                    return Err(measurement::invalid());
                }
            } else if values.insert(name, value).is_some() {
                return Err(measurement::invalid());
            }
        }
        let get = |key: &str| {
            values
                .get(key)
                .map(String::as_str)
                .ok_or_else(measurement::invalid)
        };
        let required_date = |key| {
            get(key)?
                .parse::<NaiveDate>()
                .map_err(|_| measurement::invalid())
        };
        let number = |key| get(key)?.parse::<i64>().map_err(|_| measurement::invalid());
        let choice = |key| values.get(key).is_some_and(|value| value == "1");
        let range = Range {
            start: required_date("start_date")?,
            end: required_date("end_date")?,
        };
        let kinds: Vec<_> = Kind::ALL
            .into_iter()
            .filter(|kind| choice(kind.as_str()))
            .collect();
        if range.start > range.end || kinds.is_empty() {
            return Err(measurement::invalid());
        }
        let output = match get("output")? {
            "preview" => Output::Preview,
            "csv" => Output::Csv,
            "pdf" => Output::Pdf,
            _ => return Err(measurement::invalid()),
        };
        let units = match values.get("units").map(String::as_str) {
            None | Some("entered") => Units::Entered,
            Some("metric") => Units::Metric,
            Some("imperial") => Units::Imperial,
            _ => return Err(measurement::invalid()),
        };
        let weight_average = match values.get("weight_average").map(String::as_str) {
            None | Some("") => None,
            Some("rolling_7d") => Some(trends::Period::Rolling),
            Some("calendar_week") => Some(trends::Period::CalendarWeek),
            _ => return Err(measurement::invalid()),
        };
        let person = number("person_id")?;
        let include_photos = matches!(output, Output::Pdf) && choice("include_photos");
        if include_photos
            && (!choice("readings")
                || !kinds.contains(&Kind::BloodPressure)
                || number("photo_person_id").ok() != Some(person))
        {
            return Err(OperationError::Validation {
                details: json!({"report": ["Preview the individual blood pressure readings to include their photos."]}),
            });
        }
        let history = Kind::ALL
            .into_iter()
            .find(|kind| {
                number("history_person").ok() == Some(person)
                    && get("history_kind").ok() == Some(kind.as_str())
            })
            .map(|kind| HistoryOrigin {
                kind,
                dates: required_date("history_from")
                    .ok()
                    .zip(required_date("history_through").ok()),
            });
        Ok(Self {
            history,
            csrf: get("authenticity_token")?.into(),
            viewer: number("viewer_id")?,
            person,
            range,
            kinds,
            notes,
            output,
            readings: choice("readings") || matches!(output, Output::Csv),
            summary: choice("summary"),
            charts: choice("charts"),
            units,
            bmi: choice("bmi"),
            weight_average,
            reveal_weight: choice("reveal_weight")
                && number("reveal_weight_person").ok() == Some(person),
            include_photos,
            locale: values.get("locale").cloned(),
        })
    }
}

async fn people_and_today(
    tenant: &TenantTransaction,
) -> std::result::Result<(Vec<person::Model>, NaiveDate), OperationError> {
    let today = Utc::now()
        .with_timezone(&household_zone(tenant).await?)
        .date_naive();
    report_data::require_ordinary_report_access(tenant, today).await?;
    Ok((
        report_data::accessible_people(tenant, PersonAccess::View).await?,
        today,
    ))
}

pub(super) async fn submit(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    (headers, request_id): (HeaderMap, Option<Extension<LocoRequestId>>),
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    form: std::result::Result<Form<Vec<(String, String)>>, FormRejection>,
) -> Response {
    let input = match form
        .map_err(|_| measurement::invalid())
        .and_then(|Form(fields)| Request::parse(fields))
    {
        Ok(input) => input,
        Err(error) => return no_store(operation_error(error)),
    };
    if token.verify(&input.csrf).is_err() {
        return no_store(operation_error(OperationError::Forbidden));
    }
    let trace = super::request_id(request_id);
    let (principal, tenant) = match begin(&ctx, &session, &slug, &trace).await {
        Ok(value) => value,
        Err(error) => return no_store(authentication_error(error)),
    };
    if principal.account_id() != input.viewer {
        return no_store(operation_error(OperationError::Forbidden));
    }
    let (people, today) = match people_and_today(&tenant).await {
        Ok(value) => value,
        Err(error) => return no_store(operation_error(error)),
    };
    let Some(person) = people.iter().find(|person| person.id == input.person) else {
        return no_store(operation_error(OperationError::Forbidden));
    };
    let has_weight = input.kinds.contains(&Kind::BodyWeight);
    let weight_display = if (has_weight || input.bmi) && !input.reveal_weight {
        match trends::preferences::read(&tenant, &person.portable_id).await {
            Ok(choices) => choices.display,
            Err(error) => return no_store(operation_error(error)),
        }
    } else {
        trends::Display::ReadingsAndAverage
    };
    let figures_hidden = weight_display != trends::Display::ReadingsAndAverage;
    if has_weight && figures_hidden && matches!(input.output, Output::Csv) {
        return no_store(operation_error(OperationError::Forbidden));
    }
    let mut series = Vec::with_capacity(input.kinds.len());
    for kind in &input.kinds {
        if *kind == Kind::BodyWeight && figures_hidden {
            continue;
        }
        match measurement::series(
            &tenant,
            &person.portable_id,
            *kind,
            input.range,
            &input.notes,
            input.units,
        )
        .await
        {
            Ok(rows) => series.push(rows),
            Err(error) => return no_store(operation_error(error)),
        }
    }
    let selected_notes = series
        .iter()
        .flat_map(|series| &series.readings)
        .filter(|row| row.reading.note.is_some())
        .count();
    if selected_notes != input.notes.len() {
        return no_store(operation_error(OperationError::Conflict {
            code: "measurement_report_stale_note".into(),
            details: json!({"report":["A selected note changed. Preview the report and select notes again."]}),
        }));
    }
    let mut adult_bmi = None;
    let mut weight_average = None;
    if !matches!(input.output, Output::Csv) {
        if input.bmi && !figures_hidden {
            let result = bmi::latest(&tenant, &person.portable_id, person.date_of_birth)
                .await
                .and_then(|result| {
                    result
                        .map(|value| measurement::Bmi::from_readings(value, input.units))
                        .transpose()
                });
            match result {
                Ok(result) => adult_bmi = result,
                Err(error) => return no_store(operation_error(error)),
            }
        }
        if let Some(period) = input
            .weight_average
            .filter(|_| has_weight && weight_display != trends::Display::DirectionOnly)
        {
            match weight_average_for(&tenant, person, input.range, today, period).await {
                Ok(result) => weight_average = Some(result),
                Err(error) => return no_store(operation_error(error)),
            }
        }
    }
    let mut report = Report {
        person: person.name.clone(),
        generated_at: Utc::now(),
        range: input.range,
        show_readings: input.readings,
        show_summary: input.summary,
        show_charts: input.charts,
        series,
        units: input.units,
        include_bmi: input.bmi,
        bmi: adult_bmi,
        weight_average,
        weight_hidden: figures_hidden && (has_weight || input.bmi),
        reveal_weight: input.reveal_weight,
        photos: Vec::new(),
    };
    match input.output {
        Output::Preview => {
            let has_photos = match report.has_photos(&tenant).await {
                Ok(available) => available,
                Err(error) => return no_store(operation_error(error)),
            };
            if let Err(error) =
                access::require_person_access(&tenant, input.person, PersonAccess::View).await
            {
                return no_store(operation_error(error));
            }
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            render_page(
                &view,
                &token,
                Page {
                    slug: &slug,
                    language: language(input.locale.as_deref(), &headers),
                    viewer: input.viewer,
                    people,
                    person: Some(input.person),
                    history: input.history,
                    kinds: input.kinds,
                    range: input.range,
                    report: Some(report),
                    has_photos,
                },
            )
        }
        Output::Csv => {
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            download_csv(
                DownloadContext {
                    ctx: &ctx,
                    session: &session,
                    slug: &slug,
                },
                &input,
                report,
                &trace,
            )
            .await
        }

        Output::Pdf => {
            if input.include_photos
                && let Err(error) = report.include_photos(&tenant).await
            {
                return no_store(operation_error(error));
            }
            let mut metadata = json!({"person_id": input.person});
            if !report.photos.is_empty() {
                metadata["includes_photos"] = json!(true);
            }
            let language = language(input.locale.as_deref(), &headers);
            download(
                DownloadContext {
                    ctx: &ctx,
                    session: &session,
                    slug: &slug,
                },
                tenant,
                &view,
                DownloadPayload {
                    data: report_pdf::Document::Measurements(report),
                    filename: "measurements.pdf",
                    event_type: "measurement_report.downloaded",
                    metadata,
                    account: input.viewer,
                    level: PersonAccess::View,
                    people: vec![input.person],
                },
                &trace,
                language,
            )
            .await
        }
    }
}

async fn download_csv(
    context: DownloadContext<'_>,
    input: &Request,
    report: Report,
    request_id: &str,
) -> Response {
    let weight_access = report.weight_access();
    let notes = report.selected_notes();
    let (mime, filename, bytes) =
        match tokio::task::spawn_blocking(move || measurement::export(&report)).await {
            Ok(Ok(payload)) => payload,
            Ok(Err(error)) => return no_store(operation_error(error)),
            Err(_) => return unavailable(),
        };
    let (principal, tenant) =
        match begin(context.ctx, context.session, context.slug, request_id).await {
            Ok(value) => value,
            Err(error) => return no_store(authentication_error(error)),
        };
    if principal.account_id() != input.viewer {
        return no_store(operation_error(OperationError::Forbidden));
    }
    let (people, _) = match people_and_today(&tenant).await {
        Ok(value) => value,
        Err(error) => return no_store(operation_error(error)),
    };
    let Some(person) = people.iter().find(|person| person.id == input.person) else {
        return no_store(operation_error(OperationError::Forbidden));
    };
    if let Err(error) =
        measurement::require_weight_access(&tenant, &person.portable_id, weight_access).await
    {
        return no_store(operation_error(error));
    }
    if let Err(error) =
        measurement::require_current_notes(&tenant, &person.portable_id, &notes).await
    {
        return no_store(operation_error(error));
    }
    let format = if mime == "application/zip" {
        "zip"
    } else {
        "csv"
    };
    let metadata = json!({"person_id": input.person, "format": format, "outcome": "success"});
    if report_data::record_download(&tenant, "measurement_report.downloaded", metadata)
        .await
        .is_err()
        || tenant.commit().await.is_err()
    {
        return unavailable();
    }
    let disposition = format!("attachment; filename=\"{filename}\"");
    no_store(
        (
            [
                (header::CONTENT_TYPE, HeaderValue::from_static(mime)),
                (
                    header::CONTENT_DISPOSITION,
                    HeaderValue::from_str(&disposition).expect("controlled filename"),
                ),
                (
                    header::HeaderName::from_static("x-request-id"),
                    HeaderValue::from_str(request_id).expect("request UUID"),
                ),
            ],
            bytes,
        )
            .into_response(),
    )
}

async fn weight_average_for(
    tenant: &TenantTransaction,
    person: &person::Model,
    range: Range,
    today: NaiveDate,
    period: trends::Period,
) -> std::result::Result<WeightAverage, OperationError> {
    let end = range
        .end
        .checked_add_days(Days::new(1))
        .ok_or_else(measurement::invalid)?;
    let filter = trends::Filters::weight(
        person.portable_id.clone(),
        range.start,
        end,
        period,
        trends::Display::AverageOnly,
    )
    .validate(today)?;
    let trends::Projection::AverageOnly { points, .. } =
        trends::read(tenant, &filter).await?.into_projection()
    else {
        return Err(OperationError::unavailable(
            "measurement_report_weight_average",
        ));
    };
    WeightAverage::new(period, points)
}

fn language(preference: Option<&str>, headers: &HeaderMap) -> &'static str {
    let accepted = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok());
    report_pdf::locale(preference.or(accepted).unwrap_or("en"))
}

struct Page<'a> {
    history: Option<HistoryOrigin>,
    slug: &'a str,
    language: &'static str,
    viewer: i64,
    people: Vec<person::Model>,
    person: Option<i64>,
    kinds: Vec<Kind>,
    range: Range,
    report: Option<Report>,
    has_photos: bool,
}

fn render_page(view: &TeraView, token: &CsrfToken, mut page: Page<'_>) -> Response {
    let Ok(authenticity_token) = token.authenticity_token() else {
        return unavailable();
    };
    let Ok(labels) = report_pdf::translations(page.language) else {
        return unavailable();
    };
    let mut context = appearance_context();
    context["slug"] = json!(page.slug);
    context["title"] = labels["measurements"]["measurement_report"].clone();
    context["lang"] = json!(page.language);
    if let Some(report) = &mut page.report {
        report.localize_groups(&labels);
    }
    if let (Some(history), Some(id)) = (page.history, page.person) {
        let kind = history.kind.as_str();
        let mut url = format!(
            "/households/{}/people/{id}/measurements?catalogue=true&kind={kind}&locale={}",
            page.slug, page.language
        );
        if let Some((from, through)) = history.dates {
            url = format!("{url}&range=custom&from={from}&through={through}");
            context["history_from"] = json!(from);
            context["history_through"] = json!(through);
        }
        context["history_url"] = json!(url);
        context["history_kind"] = json!(kind);
        context["history_label"] = if history.kind == Kind::BodyWeight {
            labels["weight"]["history"].clone()
        } else {
            labels["measurements"][format!("{kind}_history")].clone()
        };
    }
    context["labels"] = labels;
    context["authenticity_token"] = json!(authenticity_token);
    context["viewer_id"] = json!(page.viewer);
    context["people"] = json!(
        page.people
            .iter()
            .map(|person| json!({"id":person.id,"name":person.name}))
            .collect::<Vec<_>>()
    );
    context["person_id"] = json!(page.person);
    context["kinds"] = json!(Kind::ALL);
    context["chosen"] = json!(page.kinds);
    context["range"] = json!(page.range);
    context["has_photos"] = json!(page.has_photos);
    context["report"] = json!(page.report);
    match format::render().view(view, "reports/measurements.html", context) {
        Ok(response) => no_store((token.clone(), response).into_response()),
        Err(_) => unavailable(),
    }
}
