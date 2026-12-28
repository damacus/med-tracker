mod catalogue;
pub(super) mod photo;
pub(super) use catalogue::health_tiles;
pub(super) mod entry;
pub(super) mod trend;

use super::*;
use crate::controllers::shell::{self, DeferredShell, ShellData};
use crate::models::{
    access::{self, PersonAccess},
    care::{
        measurements::{
            self as weight, Activity, Arm, Component, Context, Correction, Filters, Kind,
            MealContext, Posture, Reading, Site, store,
        },
        report_pdf,
        weekly_recap::household_zone,
    },
    identity::browser::BrowserPrincipal,
};
use crate::views::people::{Person, display_weight};
use chrono::{DateTime, LocalResult, NaiveDateTime, Offset, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{DeserializeOwned, value::StrDeserializer},
};
use std::result::Result as DomainResult;
use uuid::Uuid;

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct HistoryPage {
    locale: String,
    cursor: Option<String>,
    kind: Option<Kind>,
    overview: bool,
    record: bool,
    catalogue: bool,
    latest: bool,
    bmi: bool,
    range: Option<catalogue::Range>,
    from: Option<chrono::NaiveDate>,
    through: Option<chrono::NaiveDate>,
}

#[derive(Deserialize, Serialize, Default)]
#[serde(default)]
struct Draft {
    kind: Kind,
    #[serde(deserialize_with = "standalone_marker")]
    standalone: bool,
    id: String,
    local: String,
    zone: String,
    offset: String,
    value: String,
    unit: String,
    etag: String,
    note: String,
    temperature: String,
    temperature_unit: String,
    secondary: String,
    #[serde(deserialize_with = "optional_choice")]
    activity: Option<Activity>,
    #[serde(deserialize_with = "optional_choice")]
    meal_context: Option<MealContext>,
    body_location: String,
    #[serde(deserialize_with = "optional_choice")]
    side: Option<Arm>,
    systolic: String,
    diastolic: String,
    pulse: String,
    #[serde(deserialize_with = "optional_choice")]
    site: Option<Site>,
    #[serde(deserialize_with = "optional_choice")]
    arm: Option<Arm>,
    #[serde(deserialize_with = "optional_choice")]
    posture: Option<Posture>,
}

fn standalone_marker<'de, D: Deserializer<'de>>(deserializer: D) -> DomainResult<bool, D::Error> {
    String::deserialize(deserializer).map(|value| value == "true")
}

fn optional_choice<'de, D, T>(deserializer: D) -> DomainResult<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let raw = String::deserialize(deserializer)?;
    if raw.is_empty() {
        return Ok(None);
    }
    T::deserialize(StrDeserializer::new(&raw)).map(Some)
}

impl Draft {
    fn from_reading(reading: Reading, standalone: bool) -> DomainResult<Self, OperationError> {
        let mut draft = Self {
            id: reading.portable_id.to_string(),
            kind: reading.kind,
            standalone,
            etag: reading.etag,
            local: reading
                .observed_at
                .format("%Y-%m-%dT%H:%M:%S%.3f")
                .to_string(),
            zone: reading.time_zone,
            offset: reading.observed_at.offset().to_string(),
            note: reading.note.unwrap_or_default(),
            ..Self::default()
        };
        for component in reading.components {
            let Component { code, value, unit } = component;
            match code.as_str() {
                "mass" => {
                    draft.value = if standalone {
                        value
                    } else {
                        display_weight(&value)
                    };
                    draft.unit = unit;
                }
                "temperature" => {
                    draft.temperature = value;
                    draft.temperature_unit = unit;
                }
                "systolic" => draft.systolic = value,
                "diastolic" => draft.diastolic = value,
                "pulse" if draft.kind == Kind::BloodPressure => draft.pulse = value,
                "pounds" | "inches" => draft.secondary = value,
                "height" | "pulse" | "oxygen_saturation" | "blood_glucose" | "pain"
                | "circumference" => {
                    draft.value = value;
                    draft.unit = unit;
                }
                _ => return Err(weight::invalid()),
            }
        }
        if let Some(context) = reading.context {
            draft.site = context.site;
            draft.arm = context.arm;
            draft.posture = context.posture;
            draft.activity = context.activity;
            draft.meal_context = context.meal_context;
            draft.body_location = context.body_location.unwrap_or_default();
            draft.side = context.side;
        }
        Ok(draft)
    }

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
    CreateAnother,
    Edit,
    Correct,
    Delete,
}

#[derive(Deserialize)]
pub(super) struct Submission {
    photo_binding: Option<String>,
    reading_photo: Option<String>,
    #[serde(default, deserialize_with = "standalone_marker")]
    save_anyway: bool,
    authenticity_token: String,
    person_id: String,
    viewer_id: Option<String>,
    #[serde(default)]
    locale: String,
    action: Action,
    #[serde(flatten)]
    draft: Draft,
}

#[derive(Serialize)]
struct HistoryRow {
    photo_version: Option<i64>,
    id: Uuid,
    etag: String,
    date: String,
    author: String,
    editor: String,
    edited: bool,
    value: String,
    unit: &'static str,
    pulse: Option<String>,
    observation_zone: Option<String>,
    details: String,
    note: Option<String>,
}

impl HistoryRow {
    fn project(
        row: Reading,
        labels: &Value,
        full_catalogue: bool,
    ) -> DomainResult<Self, OperationError> {
        let (mut value, unit, pulse) = catalogue::display(&row)?;
        if !full_catalogue && row.kind == Kind::BodyWeight {
            value = display_weight(&value);
        }
        let details = catalogue::details(row.context.as_ref(), labels);
        Ok(Self {
            photo_version: None,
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
            value,
            unit,
            pulse,
            observation_zone: (row.kind != Kind::BodyWeight || full_catalogue)
                .then_some(row.time_zone),
            details,
            note: row.note,
        })
    }
}

impl shell::ReadQuery for HistoryPage {
    const GET_LOOKUP: access::MembershipLookup = access::MembershipLookup::Standard;
}

enum Admission {
    Read(Box<weight::browser::Read>, Option<Box<DeferredShell>>),
    Write(Box<(BrowserPrincipal, TenantTransaction)>),
}

impl Admission {
    fn into_tenant(self) -> TenantTransaction {
        match self {
            Self::Read(read, _) => read.page.tenant,
            Self::Write(write) => write.1,
        }
    }
}

struct Page {
    slug: String,
    admission: Admission,
    person: Person,
    avatar_key: Option<&'static str>,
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
    let mut value = decimal_input(&fields.value);
    if fields.kind == Kind::BodyWeight && !fields.standalone && fields.too_precise() {
        return Err(weight::invalid());
    }
    if fields.kind == Kind::BodyWeight
        && !fields.standalone
        && let Some([mass]) = current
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
    let component = |code: &str, value: String, unit: &str| Component {
        code: code.into(),
        value,
        unit: unit.into(),
    };
    let (components, context) = match fields.kind {
        Kind::BodyWeight => {
            let mut components = vec![component("mass", value, &fields.unit)];
            if fields.unit == "[stone_av]" {
                components.push(component(
                    "pounds",
                    decimal_input(&fields.secondary),
                    "[lb_av]",
                ));
            }
            (components, None)
        }
        Kind::Height => {
            let mut components = vec![component("height", value, &fields.unit)];
            if fields.unit == "[ft_i]" {
                components.push(component(
                    "inches",
                    decimal_input(&fields.secondary),
                    "[in_i]",
                ));
            }
            (components, None)
        }
        Kind::Temperature => (
            vec![component(
                "temperature",
                decimal_input(&fields.temperature),
                &fields.temperature_unit,
            )],
            Some(Context {
                site: fields.site,
                ..Context::default()
            }),
        ),
        Kind::BloodPressure => {
            let mut pair = vec![
                component("systolic", decimal_input(&fields.systolic), "mm[Hg]"),
                component("diastolic", decimal_input(&fields.diastolic), "mm[Hg]"),
            ];
            if !fields.pulse.trim().is_empty() {
                pair.push(component("pulse", decimal_input(&fields.pulse), "/min"));
            }
            (
                pair,
                Some(Context {
                    arm: fields.arm,
                    posture: fields.posture,
                    ..Context::default()
                }),
            )
        }
        kind => catalogue::scalar(kind, fields, value),
    };
    Correction {
        kind: fields.kind,
        observed_at: observed_at.to_rfc3339(),
        time_zone: observed.timezone().to_string(),
        components,
        context,
        note: (!fields.note.is_empty()).then(|| fields.note.clone()),
    }
    .validate()
}

fn decimal_input(value: &str) -> String {
    value.trim().replace(',', ".")
}

impl Page {
    fn tenant(&self) -> &TenantTransaction {
        match &self.admission {
            Admission::Read(read, _) => &read.page.tenant,
            Admission::Write(write) => &write.1,
        }
    }

    fn principal(&self) -> &BrowserPrincipal {
        match &self.admission {
            Admission::Read(read, _) => &read.page.principal,
            Admission::Write(write) => &write.0,
        }
    }

    async fn can_record(&self) -> DomainResult<bool, OperationError> {
        match &self.admission {
            Admission::Read(read, _) => Ok(read.can_record),
            Admission::Write(_) => {
                access::can_access_person(self.tenant(), self.person.id, PersonAccess::Record).await
            }
        }
    }

    async fn read(
        ctx: &AppContext,
        session: &Session<SessionPgPool>,
        (slug, id): (String, String),
        request: Option<Extension<LocoRequestId>>,
        token: CsrfToken,
        (view, deferred): (TeraView, Option<DeferredShell>),
        lang: &str,
    ) -> DomainResult<Self, Response> {
        let page = shell::start_page(ctx, session, &slug, request_id(request))
            .await
            .map_err(|response| *response)?;
        let (read, person) = weight::browser::Read::open(page, &id)
            .await
            .map_err(operation_error)?;
        Ok(Self {
            slug,
            admission: Admission::Read(Box::new(read), deferred.map(Box::new)),
            person,
            avatar_key: None,
            token,
            view,
            lang: report_pdf::locale(lang),
        })
    }

    async fn finish(
        mut self,
        data: Option<&mut Value>,
    ) -> DomainResult<(TenantTransaction, TeraView, CsrfToken), Response> {
        let tenant = match self.admission {
            Admission::Read(read, deferred) => {
                let presentation = read.finish().await.map_err(operation_error)?;
                if let Some(data) = data {
                    data["avatar_key"] = json!(presentation.key);
                    data["avatar_initials"] = json!(rendering::initials(&self.person.name));
                    data["avatar_attached"] = json!(presentation.attached);
                    data["gravatar_url"] = json!(presentation.gravatar_url);
                }
                let (tenant, layout) = ShellData::from_page(read.page, presentation.shell);
                if let Some(shell) = deferred {
                    shell
                        .attach(&mut self.view, &self.slug, &self.token, layout)
                        .map_err(|response| *response)?;
                }
                tenant
            }
            Admission::Write(write) => write.1,
        };
        Ok((tenant, self.view, self.token))
    }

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
        let (person, avatar_key) = people::browser::detail(&tenant, &id, principal.time_zone())
            .await
            .map_err(operation_error)?;
        Ok(Self {
            slug,
            admission: Admission::Write(Box::new((principal, tenant))),
            person,
            avatar_key,
            token,
            view,
            lang: report_pdf::locale(lang),
        })
    }

    fn draft(&self) -> Draft {
        self.draft_in(self.principal().time_zone())
    }

    fn draft_in(&self, zone: Tz) -> Draft {
        let now = Utc::now().with_timezone(&zone);
        Draft {
            zone: zone.to_string(),
            local: now.format("%Y-%m-%dT%H:%M").to_string(),
            id: Uuid::new_v4().to_string(),
            unit: "kg".into(),
            temperature_unit: "Cel".into(),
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
        data["title"] = catalogue::label(draft.kind, true, &labels).clone();
        data["kinds"] = json!(catalogue::kinds(&labels));
        data["catalogue"] = json!(draft.standalone);
        data["kind"] = json!(draft.kind);
        data["slug"] = json!(self.slug);
        data["lang"] = json!(self.lang);
        data["person"] = json!(self.person);
        data["viewer_id"] = json!(self.tenant().scope().actor.account_id);
        data["editing"] = json!(!draft.etag.is_empty());
        if draft.etag.is_empty() {
            data["photo_binding"] = json!(photo::binding(self, &draft.id)?);
        }
        if let Ok(LocalResult::Ambiguous(first, second)) = local_time(&draft) {
            let offsets = [first, second].map(|time| time.offset().fix().to_string());
            data["offsets"] = json!(offsets);
        }
        data["draft"] = json!(draft);
        if let Some(problem) = error {
            let key = if matches!(problem, OperationError::Conflict { .. }) {
                "stale"
            } else if draft.kind == Kind::BodyWeight && !draft.standalone && draft.too_precise() {
                "precision"
            } else {
                "invalid"
            };
            let group = if (draft.kind != Kind::BodyWeight || draft.standalone) && key == "invalid"
            {
                "measurements"
            } else {
                "weight"
            };
            data["error"] = labels[group][key].clone();
        }
        data["labels"] = labels;
        Ok(data)
    }

    async fn context(
        &self,
        query: HistoryPage,
        draft: Draft,
        error: Option<&OperationError>,
    ) -> DomainResult<Value, OperationError> {
        let kind = draft.kind;
        let catalogue = draft.standalone;
        let mut data = self.form_context(draft, error)?;
        if kind != Kind::BodyWeight || catalogue {
            self.attach_avatar(&mut data).await?;
        }
        let scope = weight::scope(self.tenant(), &self.person.portable_id);
        let (from, through) = query.dates(self).await?;
        let interval = query.links(from, through);
        let query = Filters {
            cursor: query.cursor,
            from,
            until: through.and_then(|date| date.succ_opt()),
            kind: Some(kind),
            ..Default::default()
        }
        .query(&scope)?;
        let rows = match &self.admission {
            Admission::Read(read, _) => read.history(&query).await?,
            Admission::Write(_) => {
                store::list(self.tenant(), &self.person.portable_id, &query).await?
            }
        };
        let history = weight::history_projected(rows, &query, &scope, catalogue)?;
        data["interval"] = interval;
        if kind != Kind::BodyWeight || catalogue {
            let projection =
                catalogue::chart_range(self, kind, from.zip(through), &data["labels"]).await?;
            data["charts"] = json!(projection.charts);
            data["chart_dense"] = json!(projection.dense);
        }
        let photos = if kind == Kind::BloodPressure && !history.data.is_empty() {
            let ids: Vec<_> = history.data.iter().map(|row| row.portable_id).collect();
            store::photo::available(self.tenant(), &ids).await?
        } else {
            Vec::new()
        };
        let records = history
            .data
            .into_iter()
            .map(|row| {
                let version = photos.contains(&row.portable_id).then_some(row.version);
                let mut projected = HistoryRow::project(row, &data["labels"], catalogue)?;
                projected.photo_version = version;
                Ok::<_, OperationError>(projected)
            })
            .collect::<DomainResult<Vec<_>, _>>()?;
        data["rows"] = json!(records);
        data["next_cursor"] = json!(history.next_cursor);
        data["can_record"] = json!(self.can_record().await?);
        Ok(data)
    }

    async fn attach_avatar(&self, data: &mut Value) -> DomainResult<(), OperationError> {
        if matches!(self.admission, Admission::Read(..)) {
            return Ok(());
        }
        rendering::attach_person_avatar(self.tenant(), &self.person, self.avatar_key, data).await
    }

    async fn render_manual(
        self,
        draft: Draft,
        query: HistoryPage,
        error: Option<OperationError>,
        notice: EntryNotice,
    ) -> Response {
        let data = async {
            let can_record = self.can_record().await?;
            if !query.overview && !can_record {
                return Err(OperationError::Forbidden);
            }
            let mut data = self.form_context(draft, error.as_ref())?;
            let title_key = if query.overview { "title" } else { "record" };
            data["title"] = data["labels"]["measurements"][title_key].clone();
            data["can_record"] = json!(can_record);
            data["overview"] = json!(query.overview);
            if query.overview {
                catalogue::overview(&self, &query, &mut data).await?;
            }
            match notice {
                EntryNotice::None => {}
                EntryNotice::Saved => data["saved"] = json!(true),
                EntryNotice::PhotoDiscarded => data["photo_discarded"] = json!(true),
                EntryNotice::WeightCheck(check) => data["weight_check"] = json!(check),
            }
            self.attach_avatar(&mut data).await?;
            Ok(data)
        }
        .await;
        self.render_data("people/measurement-overview.html", data, error)
            .await
    }

    async fn render(
        self,
        query: HistoryPage,
        draft: Draft,
        error: Option<OperationError>,
    ) -> Response {
        let data = self.context(query, draft, error.as_ref()).await;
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
            Ok(mut data) => {
                let (tenant, view, token) = match self.finish(Some(&mut data)).await {
                    Ok(parts) => parts,
                    Err(response) => return response,
                };
                let response = rendering::render(&view, &token, template, data, error.as_ref());
                if response.status().is_server_error() {
                    return response;
                }
                if tenant.commit().await.is_err() {
                    return unavailable();
                }
                response
            }
        }
    }

    async fn apply(&self, form: &Submission) -> DomainResult<Applied, OperationError> {
        let draft = &form.draft;
        let legacy_weight = !draft.standalone && draft.kind == Kind::BodyWeight;
        let viewer_matches = form.viewer_id.as_ref().map_or(legacy_weight, |viewer_id| {
            viewer_id.parse::<i64>() == Ok(self.tenant().scope().actor.account_id)
        });
        if !viewer_matches || form.person_id != self.person.portable_id {
            return Err(OperationError::Forbidden);
        }
        access::require_person_access(self.tenant(), self.person.id, PersonAccess::Record).await?;
        let id = Uuid::parse_str(&draft.id).map_err(|_| weight::invalid())?;
        let source = self.principal().provenance();
        let crop = form
            .reading_photo
            .as_deref()
            .filter(|value| !value.is_empty());
        if crop.is_some() {
            photo::verify(self, form)?;
        }
        if matches!(form.action, Action::Create | Action::CreateAnother) {
            let input = observation(draft, None)?;
            if !form.save_anyway
                && let Some(check) = catalogue::weight_check(self, draft, &input).await?
            {
                return Ok(Applied::Check(check));
            }
            if let Some(encoded) = crop {
                let photo = store::photo::decode(encoded).await?;
                self.principal()
                    .check_history_session(self.tenant().transaction())
                    .await?;
                store::create_with_photo(
                    self.tenant(),
                    &self.person.portable_id,
                    id,
                    &input,
                    source,
                    &photo,
                )
                .await?;
                store::authorize_write(self.tenant(), &self.person.portable_id).await?;
                self.principal()
                    .check_history_session(self.tenant().transaction())
                    .await?;
            } else {
                store::create(self.tenant(), &self.person.portable_id, id, &input, source).await?;
            }
            return Ok(Applied::Saved);
        }
        let row = store::read(self.tenant(), id).await?;
        if row.person_id != self.person.id || row.kind != draft.kind.as_str() {
            return Err(OperationError::NotFound);
        }
        let expected = weight::parse_etag(id, &draft.etag)?;
        match form.action {
            Action::Edit => {
                return Draft::from_reading(
                    Reading::from_row(row, draft.standalone)?,
                    draft.standalone,
                )
                .map(|draft| Applied::Edit(Box::new(draft)));
            }
            Action::Correct => {
                let current = (row.version == expected)
                    .then(|| Reading::from_row(row, draft.standalone))
                    .transpose()?;
                let input = observation(draft, current)?;
                store::correct(self.tenant(), id, expected, &input, source).await?;
            }
            Action::Delete => store::delete(self.tenant(), id, expected, source).await?,
            _ => return Err(weight::invalid()),
        }
        Ok(Applied::Saved)
    }
}

pub(super) async fn index(
    State(ctx): State<AppContext>,
    Path(path): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ReadShellView {
        view,
        deferred,
        filters: query,
        ..
    }: ReadShellView<HistoryPage>,
) -> Response {
    let page = match Page::read(
        &ctx,
        &session,
        path,
        request,
        token,
        (view, deferred),
        &query.locale,
    )
    .await
    {
        Ok(page) => page,
        Err(response) => return response,
    };
    if query.record {
        let zone = match household_zone(page.tenant()).await {
            Ok(zone) => zone,
            Err(error) => return operation_error(error),
        };
        let draft = Draft {
            kind: query.kind.unwrap_or_default(),
            standalone: true,
            ..page.draft_in(zone)
        };
        return page
            .render_manual(draft, query, None, EntryNotice::None)
            .await;
    }
    let draft = Draft {
        kind: query.kind.unwrap_or_default(),
        standalone: query.catalogue,
        ..page.draft()
    };
    if query.overview {
        return page
            .render_manual(draft, query, None, EntryNotice::None)
            .await;
    }
    page.render(query, draft, None).await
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

enum Applied {
    Edit(Box<Draft>),
    Check(catalogue::WeightCheck),
    Saved,
}

enum EntryNotice {
    PhotoDiscarded,
    None,
    Saved,
    WeightCheck(catalogue::WeightCheck),
}

async fn save_submission(page: Page, fields: Submission, entry_only: bool) -> Response {
    use sea_orm::TransactionTrait;
    let kind = fields.draft.kind;
    let recording = (fields.draft.standalone || kind != Kind::BodyWeight)
        && matches!(fields.action, Action::Create | Action::CreateAnother);
    let show_weight_trend = entry_only
        || (recording
            && kind == Kind::BodyWeight
            && !matches!(fields.action, Action::CreateAnother));
    let Ok(savepoint) = page.tenant().transaction().begin().await else {
        return unavailable();
    };
    match page.apply(&fields).await {
        Ok(outcome) => {
            if savepoint.commit().await.is_err() {
                return unavailable();
            }
            match outcome {
                Applied::Edit(draft) => {
                    return page.render(HistoryPage::default(), *draft, None).await;
                }
                Applied::Check(check) => {
                    if entry_only || !recording {
                        return page
                            .render(HistoryPage::default(), fields.draft, None)
                            .await;
                    }
                    let notice = EntryNotice::WeightCheck(check);
                    return page
                        .render_manual(fields.draft, HistoryPage::default(), None, notice)
                        .await;
                }
                Applied::Saved if matches!(fields.action, Action::CreateAnother) => {
                    let Draft {
                        local,
                        zone,
                        offset,
                        kind,
                        ..
                    } = fields.draft;
                    let draft = Draft {
                        kind,
                        local,
                        zone,
                        offset,
                        standalone: true,
                        ..page.draft()
                    };
                    return page
                        .render_manual(draft, HistoryPage::default(), None, EntryNotice::Saved)
                        .await;
                }
                Applied::Saved => {}
            }
            if page.admission.into_tenant().commit().await.is_err() {
                return unavailable();
            }
            let history_kind =
                if show_weight_trend || (kind == Kind::BodyWeight && !fields.draft.standalone) {
                    String::new()
                } else {
                    format!("&kind={}&catalogue=true", kind.as_str())
                };
            (
                StatusCode::SEE_OTHER,
                [
                    (
                        header::LOCATION,
                        format!(
                            "/households/{}/people/{}/measurements{}?locale={}{}",
                            page.slug,
                            page.person.id,
                            if show_weight_trend { "/trend" } else { "" },
                            page.lang,
                            history_kind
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
                Draft {
                    kind,
                    standalone: fields.draft.standalone,
                    ..page.draft()
                }
            };
            if entry_only {
                entry::render(page, draft, Some(error)).await
            } else if recording {
                let notice = if fields.reading_photo.is_some_and(|crop| !crop.is_empty()) {
                    EntryNotice::PhotoDiscarded
                } else {
                    EntryNotice::None
                };
                page.render_manual(draft, HistoryPage::default(), Some(error), notice)
                    .await
            } else {
                page.render(HistoryPage::default(), draft, Some(error))
                    .await
            }
        }
        Err(error) => operation_error(error),
    }
}
