pub(super) mod entry;
pub(super) mod trend;

use super::*;
use crate::models::{
    access::{self, PersonAccess},
    care::{
        measurements::{self as weight, Component, Correction, Filters, Kind, Reading, store},
        report_pdf,
    },
    identity::browser::BrowserPrincipal,
};
use crate::views::people::{Person, display_weight};
use chrono::{DateTime, LocalResult, NaiveDateTime, Offset, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use std::result::Result as DomainResult;
use uuid::Uuid;

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct HistoryPage {
    locale: String,
    cursor: Option<String>,
}

#[derive(Deserialize, Serialize, Default)]
#[serde(default)]
struct Draft {
    id: String,
    local: String,
    zone: String,
    offset: String,
    value: String,
    unit: String,
    etag: String,
    note: String,
}

impl Draft {
    fn too_precise(&self) -> bool {
        self.value
            .trim()
            .split_once(['.', ','])
            .is_some_and(|(_, fraction)| fraction.len() > 2)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Create,
    Edit,
    Correct,
    Delete,
}

#[derive(Deserialize)]
pub(super) struct Submission {
    authenticity_token: String,
    person_id: String,
    #[serde(default)]
    locale: String,
    action: Action,
    #[serde(flatten)]
    draft: Draft,
}

#[derive(Serialize)]
struct HistoryRow {
    id: Uuid,
    etag: String,
    date: String,
    author: String,
    editor: String,
    edited: bool,
    value: String,
    unit: &'static str,
    note: Option<String>,
}

impl HistoryRow {
    fn project(row: Reading, labels: &Value) -> DomainResult<Self, OperationError> {
        let [mass]: [Component; 1] = row.components.try_into().map_err(|_| weight::invalid())?;
        Ok(Self {
            id: row.portable_id,
            etag: row.etag,
            date: format!(
                "{} · {}",
                crate::views::local_date(row.local_date, labels),
                row.observed_at.format("%H:%M %:z")
            ),
            author: row.created_by,
            editor: row.updated_by,
            edited: row.version > 1,
            value: display_weight(&mass.value),
            unit: if mass.unit == "kg" { "kg" } else { "lb" },
            note: row.note,
        })
    }
}

struct Page {
    slug: String,
    principal: BrowserPrincipal,
    tenant: TenantTransaction,
    person: Person,
    token: CsrfToken,
    view: TeraView,
    lang: &'static str,
}

fn local_time(fields: &Draft) -> DomainResult<LocalResult<chrono::DateTime<Tz>>, OperationError> {
    let local = &fields.local;
    let date = NaiveDateTime::parse_from_str(local, "%Y-%m-%dT%H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(local, "%Y-%m-%dT%H:%M"))
        .map_err(|_| weight::invalid())?;
    let zone = fields.zone.parse::<Tz>().map_err(|_| weight::invalid())?;
    Ok(zone.from_local_datetime(&date))
}

fn observation(
    fields: &Draft,
    current: Option<Reading>,
) -> DomainResult<weight::Input, OperationError> {
    let observed = match local_time(fields)? {
        LocalResult::Single(time) => time,
        LocalResult::Ambiguous(a, b) => [a, b]
            .into_iter()
            .find(|time| time.offset().fix().to_string() == fields.offset)
            .ok_or_else(weight::invalid)?,
        LocalResult::None => return Err(weight::invalid()),
    };
    let mut value = fields.value.trim().replace(',', ".");
    if fields.too_precise() {
        return Err(weight::invalid());
    }
    if let Some([mass]) = current
        .as_ref()
        .map(|reading| reading.components.as_slice())
        && mass.unit == fields.unit
        && display_weight(&mass.value) == value
    {
        value.clone_from(&mass.value);
    }
    let observed_at = observed.fixed_offset();
    let observed_at = current
        .filter(|reading| {
            reading.time_zone == fields.zone
                && reading.observed_at.offset() == observed_at.offset()
                && DateTime::from_timestamp_millis(reading.observed_at.timestamp_millis())
                    == Some(observed.to_utc())
        })
        .map_or(observed_at, |reading| reading.observed_at);
    Correction {
        kind: Kind::BodyWeight,
        observed_at: observed_at.to_rfc3339(),
        time_zone: observed.timezone().to_string(),
        components: vec![Component {
            code: "mass".into(),
            value,
            unit: fields.unit.clone(),
        }],
        context: None,
        note: (!fields.note.is_empty()).then(|| fields.note.clone()),
    }
    .validate()
}

impl Page {
    async fn open(
        ctx: &AppContext,
        session: &Session<SessionPgPool>,
        path: (String, String),
        request: Option<Extension<LocoRequestId>>,
        token: CsrfToken,
        view: TeraView,
        lang: &str,
    ) -> DomainResult<Self, Response> {
        let (slug, id) = path;
        let (principal, tenant) = begin(ctx, session, &slug, &request_id(request))
            .await
            .map_err(authentication_error)?;
        let (person, _) = people::read(&tenant, &id, principal.time_zone())
            .await
            .map_err(operation_error)?;
        Ok(Self {
            slug,
            principal,
            tenant,
            person: person.data,
            token,
            view,
            lang: report_pdf::locale(lang),
        })
    }

    fn draft(&self) -> Draft {
        let zone = self.principal.time_zone();
        let now = Utc::now().with_timezone(&zone);
        Draft {
            zone: zone.to_string(),
            local: now.format("%Y-%m-%dT%H:%M").to_string(),
            id: Uuid::new_v4().to_string(),
            unit: "kg".into(),
            offset: now.offset().fix().to_string(),
            ..Default::default()
        }
    }

    fn form_context(
        &self,
        draft: Draft,
        error: Option<&OperationError>,
    ) -> DomainResult<Value, OperationError> {
        let mut data = super::super::medications::rendering::appearance_context();
        let labels =
            report_pdf::translations(self.lang).map_err(|_| OperationError::Unavailable)?;
        data["title"] = labels["weight"]["history"].clone();
        data["slug"] = json!(self.slug);
        data["lang"] = json!(self.lang);
        data["person"] = json!(self.person);
        data["editing"] = json!(!draft.etag.is_empty());
        if let Ok(LocalResult::Ambiguous(first, second)) = local_time(&draft) {
            let offsets = [first, second].map(|time| time.offset().fix().to_string());
            data["offsets"] = json!(offsets);
        }
        data["draft"] = json!(draft);
        if let Some(problem) = error {
            let key = if matches!(problem, OperationError::Conflict { .. }) {
                "stale"
            } else if draft.too_precise() {
                "precision"
            } else {
                "invalid"
            };
            data["error"] = labels["weight"][key].clone();
        }
        data["labels"] = labels;
        Ok(data)
    }

    async fn context(
        &self,
        cursor: Option<String>,
        draft: Draft,
        error: Option<&OperationError>,
    ) -> DomainResult<Value, OperationError> {
        let mut data = self.form_context(draft, error)?;
        let scope = weight::scope(&self.tenant, &self.person.portable_id);
        let query = Filters {
            cursor,
            ..Default::default()
        }
        .query(&scope)?;
        let rows = store::list(&self.tenant, &self.person.portable_id, &query).await?;
        let history = weight::history(rows, &query, &scope)?;
        let records = history
            .data
            .into_iter()
            .map(|row| HistoryRow::project(row, &data["labels"]))
            .collect::<DomainResult<Vec<_>, _>>()?;
        data["rows"] = json!(records);
        data["next_cursor"] = json!(history.next_cursor);
        data["can_record"] = json!(
            access::can_access_person(&self.tenant, self.person.id, PersonAccess::Record).await?
        );
        Ok(data)
    }

    async fn render(
        self,
        cursor: Option<String>,
        draft: Draft,
        error: Option<OperationError>,
    ) -> Response {
        let data = self.context(cursor, draft, error.as_ref()).await;
        self.render_data("people/measurements.html", data, error)
            .await
    }

    async fn render_data(
        self,
        template: &'static str,
        data: DomainResult<Value, OperationError>,
        error: Option<OperationError>,
    ) -> Response {
        match data {
            Err(problem) => operation_error(problem),
            Ok(data) => {
                if self.tenant.commit().await.is_err() {
                    return unavailable();
                }
                rendering::render(&self.view, &self.token, template, data, error.as_ref())
            }
        }
    }

    async fn apply(&self, form: &Submission) -> DomainResult<Option<Draft>, OperationError> {
        if form.person_id != self.person.portable_id {
            return Err(OperationError::Forbidden);
        }
        access::require_person_access(&self.tenant, self.person.id, PersonAccess::Record).await?;
        let draft = &form.draft;
        let id = Uuid::parse_str(&draft.id).map_err(|_| weight::invalid())?;
        let source = self.principal.provenance();
        if matches!(form.action, Action::Create) {
            store::create(
                &self.tenant,
                &self.person.portable_id,
                id,
                &observation(draft, None)?,
                source,
            )
            .await?;
            return Ok(None);
        }
        let row = store::read(&self.tenant, id).await?;
        if row.person_id != self.person.id || row.kind != Kind::BodyWeight.as_str() {
            return Err(OperationError::NotFound);
        }
        let expected = weight::parse_etag(id, &draft.etag)?;
        match form.action {
            Action::Edit => {
                let reading = Reading::try_from(row)?;
                let [mass]: [Component; 1] = reading
                    .components
                    .try_into()
                    .map_err(|_| weight::invalid())?;
                return Ok(Some(Draft {
                    id: id.to_string(),
                    etag: reading.etag,
                    local: reading
                        .observed_at
                        .format("%Y-%m-%dT%H:%M:%S%.3f")
                        .to_string(),
                    zone: reading.time_zone,
                    offset: reading.observed_at.offset().to_string(),
                    value: display_weight(&mass.value),
                    unit: mass.unit,
                    note: reading.note.unwrap_or_default(),
                }));
            }
            Action::Correct => {
                let current = (row.version == expected)
                    .then(|| Reading::try_from(row))
                    .transpose()?;
                let input = observation(draft, current)?;
                store::correct(&self.tenant, id, expected, &input, source).await?;
            }
            Action::Delete => store::delete(&self.tenant, id, expected, source).await?,
            _ => return Err(weight::invalid()),
        }
        Ok(None)
    }
}

pub(super) async fn index(
    State(ctx): State<AppContext>,
    Path(path): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Query(query): Query<HistoryPage>,
) -> Response {
    let page = match Page::open(&ctx, &session, path, request, token, view, &query.locale).await {
        Ok(page) => page,
        Err(response) => return response,
    };
    let draft = page.draft();
    page.render(query.cursor, draft, None).await
}

pub(super) async fn submit(
    State(ctx): State<AppContext>,
    Path(path): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(fields): AxumForm<Submission>,
) -> Response {
    if token.verify(&fields.authenticity_token).is_err() {
        return operation_error(OperationError::Forbidden);
    }
    let page = match Page::open(&ctx, &session, path, request, token, view, &fields.locale).await {
        Ok(page) => page,
        Err(response) => return response,
    };
    save_submission(page, fields, false).await
}

async fn save_submission(page: Page, fields: Submission, entry_only: bool) -> Response {
    use sea_orm::TransactionTrait;
    let Ok(savepoint) = page.tenant.transaction().begin().await else {
        return unavailable();
    };
    match page.apply(&fields).await {
        Ok(draft) => {
            if savepoint.commit().await.is_err() {
                return unavailable();
            }
            if let Some(draft) = draft {
                return page.render(None, draft, None).await;
            }
            if page.tenant.commit().await.is_err() {
                return unavailable();
            }
            (
                StatusCode::SEE_OTHER,
                [
                    (
                        header::LOCATION,
                        format!(
                            "/households/{}/people/{}/measurements{}?locale={}",
                            page.slug,
                            page.person.id,
                            if entry_only { "/trend" } else { "" },
                            page.lang
                        ),
                    ),
                    (header::CACHE_CONTROL, "no-store".into()),
                ],
            )
                .into_response()
        }
        Err(error @ (OperationError::Validation { .. } | OperationError::Conflict { .. })) => {
            if savepoint.rollback().await.is_err() {
                return unavailable();
            }
            let draft = if matches!(error, OperationError::Validation { .. }) {
                fields.draft
            } else {
                page.draft()
            };
            if entry_only {
                entry::render(page, draft, Some(error)).await
            } else {
                page.render(None, draft, Some(error)).await
            }
        }
        Err(error) => operation_error(error),
    }
}
