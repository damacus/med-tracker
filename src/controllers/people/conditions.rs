use super::*;
use crate::controllers::shell::{ShellView as TeraView, ShellViewEngine as ViewEngine};
use crate::models::{
    access::{self, PersonAccess},
    care::{conditions::browser, report_pdf},
};
use serde::Deserialize;

#[derive(Default, Deserialize)]
pub(super) struct Filters {
    locale: Option<String>,
}

pub(super) async fn index(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Query(filters): Query<Filters>,
) -> Response {
    let request_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let result = async {
        let (person, avatar_key) =
            people::browser::detail(&tenant, &id, principal.time_zone()).await?;
        let person_id = person.id;
        let conditions = browser::collection(&tenant, person_id).await?;
        let language = report_pdf::locale(filters.locale.as_deref().unwrap_or("en"));
        let labels =
            report_pdf::shared_translations(language).map_err(|_| OperationError::Unavailable)?;
        let title = labels["conditions"]["index"]["title"]
            .as_str()
            .ok_or(OperationError::Unavailable)?
            .replace("%{person}", &person.name);
        let mut data = super::super::medications::rendering::appearance_context();
        data["slug"] = json!(slug);
        data["person"] = json!(person);
        rendering::attach_person_avatar(&tenant, &person, avatar_key, &mut data).await?;
        data["title"] = json!(title);
        data["lang"] = json!(language);
        data["conditions_labels"] = labels["conditions"].clone();
        data["labels"] = labels.clone();
        data["health_events_label"] = labels["people"]["show"]["health_events"].clone();
        data["conditions"] = json!(conditions);
        data["can_manage"] =
            json!(access::can_access_person(&tenant, person_id, PersonAccess::Manage).await?);
        Ok::<_, OperationError>(data)
    }
    .await;
    let data = match result {
        Ok(data) => data,
        Err(error) => return operation_error(error),
    };
    let response = rendering::render(&view, &token, "conditions/index.html", data, None);
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}

pub(super) async fn show(
    State(ctx): State<AppContext>,
    Path((slug, person_id, condition_id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Query(filters): Query<Filters>,
) -> Response {
    let request_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let result = async {
        let (person, avatar_key) =
            people::browser::detail(&tenant, &person_id, principal.time_zone()).await?;
        let pid = person.id;
        let condition = browser::show(&tenant, pid, &condition_id).await?;
        let language = report_pdf::locale(filters.locale.as_deref().unwrap_or("en"));
        let labels =
            report_pdf::shared_translations(language).map_err(|_| OperationError::Unavailable)?;
        let mut data = super::super::medications::rendering::appearance_context();
        data["slug"] = json!(slug);
        data["person"] = json!(person);
        rendering::attach_person_avatar(&tenant, &person, avatar_key, &mut data).await?;
        data["title"] = json!(condition.title);
        data["lang"] = json!(language);
        data["conditions_labels"] = labels["conditions"].clone();
        data["health_labels"] = labels["health_events"].clone();
        data["health_events_label"] = labels["people"]["show"]["health_events"].clone();
        data["labels"] = labels.clone();
        data["linked_episodes"] = json!(condition.linked_episodes);
        data["condition"] = json!(condition);
        data["can_manage"] =
            json!(access::can_access_person(&tenant, pid, PersonAccess::Manage).await?);
        Ok::<_, OperationError>(data)
    }
    .await;
    let data = match result {
        Ok(data) => data,
        Err(error) => return operation_error(error),
    };
    let response = rendering::render(&view, &token, "conditions/show.html", data, None);
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}

struct FormPage<'a> {
    ctx: &'a AppContext,
    session: &'a Session<SessionPgPool>,
    token: &'a CsrfToken,
    view: &'a TeraView,
    slug: &'a str,
    person_id: &'a str,
    request_id: String,
}

impl FormPage<'_> {
    async fn form(
        &self,
        id: Option<&str>,
        filters: &Filters,
        submitted: Option<&HashMap<String, String>>,
        error: Option<&OperationError>,
    ) -> Response {
        let (principal, tenant) =
            match begin(self.ctx, self.session, self.slug, &self.request_id).await {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
        let result = async {
            let (person, _) = people::read(&tenant, self.person_id, principal.time_zone()).await?;
            let person_id = person.data.id;
            access::require_person_access(&tenant, person_id, PersonAccess::Manage).await?;
            let language = report_pdf::locale(
                submitted
                    .and_then(|draft| draft.get("locale").map(String::as_str))
                    .or(filters.locale.as_deref())
                    .unwrap_or("en"),
            );
            let all_labels = report_pdf::shared_translations(language)
                .map_err(|_| OperationError::Unavailable)?;
            let labels = &all_labels["conditions"];
            let mut draft = HashMap::new();
            if let Some(id) = id {
                let record = browser::show(&tenant, person_id, id).await?;
                draft.insert("etag".into(), record.etag);
                draft.insert("title".into(), record.title);
                draft.insert("activity_status".into(), record.activity_status.into());
                draft.insert("certainty".into(), record.certainty.into());
                draft.insert("provenance".into(), record.provenance.into());
                draft.insert(
                    "diagnostic_source".into(),
                    record.diagnostic_source.unwrap_or_default(),
                );
                draft.insert(
                    "consulted_on".into(),
                    record.consulted_on.unwrap_or_default(),
                );
                draft.insert(
                    "service_type".into(),
                    record.service_type.unwrap_or_default(),
                );
                draft.insert("started_on".into(), record.started_on.unwrap_or_default());
                draft.insert("ended_on".into(), record.ended_on.unwrap_or_default());
                draft.insert(
                    "clinician_name".into(),
                    record.clinician_name.unwrap_or_default(),
                );
                draft.insert(
                    "practice_name".into(),
                    record.practice_name.unwrap_or_default(),
                );
                draft.insert("notes".into(), record.notes.unwrap_or_default());
            } else {
                for field in [
                    "etag",
                    "title",
                    "started_on",
                    "diagnostic_source",
                    "consulted_on",
                    "service_type",
                    "ended_on",
                    "clinician_name",
                    "practice_name",
                    "notes",
                ] {
                    draft.insert(field.into(), String::new());
                }
                draft.insert("activity_status".into(), "active".into());
                draft.insert("certainty".into(), "reported".into());
                draft.insert("provenance".into(), String::new());
            }
            if let Some(submitted) = submitted {
                draft = submitted.clone();
                for field in [
                    "etag",
                    "title",
                    "activity_status",
                    "certainty",
                    "provenance",
                    "started_on",
                    "diagnostic_source",
                    "consulted_on",
                    "service_type",
                    "ended_on",
                    "clinician_name",
                    "practice_name",
                    "notes",
                ] {
                    draft.entry(field.into()).or_default();
                }
            }
            let title = labels["form"][if id.is_none() {
                "new_title"
            } else {
                "edit_title"
            }]
            .as_str()
            .unwrap_or_default()
            .to_owned();
            let end_error =
                draft
                    .get("started_on")
                    .and_then(|value| chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
                    .zip(draft.get("ended_on").and_then(|value| {
                        chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
                    }))
                    .is_some_and(|(start, end)| end < start);
            let error_message = error.map(|error| match error {
                OperationError::Conflict { .. } => labels["browser"]["stale_error"].clone(),
                OperationError::Unavailable => labels["browser"]["unavailable_error"].clone(),
                _ if end_error => labels["browser"]["date_error"].clone(),
                _ => labels["browser"]["form_error"].clone(),
            });
            let mut data = super::super::medications::rendering::appearance_context();
            data["slug"] = json!(self.slug);
            data["person"] = json!(person.data);
            data["title"] = json!(title);
            data["lang"] = json!(language);
            data["conditions_labels"] = labels.clone();
            data["labels"] = all_labels.clone();
            data["draft"] = json!(draft);
            data["error"] = json!(error_message);
            data["end_error"] = json!(end_error && error.is_some());
            data["editing"] = json!(id.is_some());
            data["latest_url"] = json!(id.map(|id| {
                format!(
                    "/households/{}/people/{}/conditions/{id}/edit?locale={language}",
                    self.slug, person_id
                )
            }));
            data["action"] = json!(match id {
                Some(id) => format!(
                    "/households/{}/people/{person_id}/conditions/{id}",
                    self.slug
                ),
                None => format!("/households/{}/people/{person_id}/conditions", self.slug),
            });
            Ok::<_, OperationError>(data)
        }
        .await;
        let data = match result {
            Ok(data) => data,
            Err(error) => return operation_error(error),
        };
        let response =
            rendering::render(self.view, self.token, "conditions/form.html", data, error);
        if tenant.commit().await.is_err() {
            return unavailable();
        }
        response
    }

    async fn save(&self, id: Option<&str>, draft: HashMap<String, String>) -> Response {
        if self
            .token
            .verify(forms::field(&draft, "authenticity_token"))
            .is_err()
        {
            return operation_error(OperationError::Forbidden);
        }
        let (principal, tenant) =
            match begin(self.ctx, self.session, self.slug, &self.request_id).await {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
        let result = async {
            let (person, _) = people::read(&tenant, self.person_id, principal.time_zone()).await?;
            let person_id = person.data.id;
            let saved =
                browser::save(&tenant, person_id, id, &draft, principal.provenance()).await?;
            Ok::<_, OperationError>((person_id, saved.id))
        }
        .await;
        match result {
            Ok((person_id, condition_id)) => {
                if tenant.commit().await.is_err() {
                    return unavailable();
                }
                let language = report_pdf::locale(forms::field(&draft, "locale"));
                let location = if id.is_some() {
                    format!(
                        "/households/{}/people/{person_id}/conditions/{condition_id}?locale={language}",
                        self.slug
                    )
                } else {
                    format!(
                        "/households/{}/people/{person_id}/conditions?locale={language}",
                        self.slug
                    )
                };
                (
                    StatusCode::SEE_OTHER,
                    [
                        (header::LOCATION, location),
                        (header::CACHE_CONTROL, "no-store".into()),
                    ],
                )
                    .into_response()
            }
            Err(error) => {
                if tenant.rollback().await.is_err() {
                    return unavailable();
                }
                self.form(id, &Filters::default(), Some(&draft), Some(&error))
                    .await
            }
        }
    }
}

pub(super) async fn new(
    State(ctx): State<AppContext>,
    Path((slug, person_id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Query(filters): Query<Filters>,
) -> Response {
    FormPage {
        ctx: &ctx,
        session: &session,
        token: &token,
        view: &view,
        slug: &slug,
        person_id: &person_id,
        request_id: request_id(request),
    }
    .form(None, &filters, None, None)
    .await
}

pub(super) async fn edit(
    State(ctx): State<AppContext>,
    Path((slug, person_id, id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Query(filters): Query<Filters>,
) -> Response {
    FormPage {
        ctx: &ctx,
        session: &session,
        token: &token,
        view: &view,
        slug: &slug,
        person_id: &person_id,
        request_id: request_id(request),
    }
    .form(Some(&id), &filters, None, None)
    .await
}

pub(super) async fn create(
    State(ctx): State<AppContext>,
    Path((slug, person_id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    FormPage {
        ctx: &ctx,
        session: &session,
        token: &token,
        view: &view,
        slug: &slug,
        person_id: &person_id,
        request_id: request_id(request),
    }
    .save(None, draft)
    .await
}

pub(super) async fn update(
    State(ctx): State<AppContext>,
    Path((slug, person_id, id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    FormPage {
        ctx: &ctx,
        session: &session,
        token: &token,
        view: &view,
        slug: &slug,
        person_id: &person_id,
        request_id: request_id(request),
    }
    .save(Some(&id), draft)
    .await
}

pub(super) async fn delete(
    State(ctx): State<AppContext>,
    Path((slug, person_id, id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    if token
        .verify(forms::field(&draft, "authenticity_token"))
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let result = async {
        let (person, _) = people::read(&tenant, &person_id, principal.time_zone()).await?;
        let person_id = person.data.id;
        browser::delete_for_person(
            &tenant,
            person_id,
            &id,
            forms::field(&draft, "etag"),
            principal.provenance(),
        )
        .await?;
        Ok::<_, OperationError>(person_id)
    }
    .await;
    match result {
        Ok(person_id) => {
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            let language = report_pdf::locale(forms::field(&draft, "locale"));
            (
                StatusCode::SEE_OTHER,
                [
                    (
                        header::LOCATION,
                        format!(
                            "/households/{slug}/people/{person_id}/conditions?locale={language}"
                        ),
                    ),
                    (header::CACHE_CONTROL, "no-store".into()),
                ],
            )
                .into_response()
        }
        Err(error) => {
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            operation_error(error)
        }
    }
}
