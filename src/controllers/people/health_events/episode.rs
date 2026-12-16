use super::*;
use crate::models::care::health_events::entries;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::controllers::people) struct EntryForm {
    authenticity_token: Option<String>,
    etag: String,
    occurred_on: String,
    occurred_time: Option<String>,
    body: String,
    locale: Option<String>,
}

enum Rejected<'a> {
    End(&'a str, &'a OperationError),
    Entry(&'a entries::Draft, &'a OperationError),
}

impl Rejected<'_> {
    fn error(&self) -> &OperationError {
        match self {
            Self::End(_, error) | Self::Entry(_, error) => error,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::controllers::people) struct EndForm {
    authenticity_token: Option<String>,
    etag: String,
    ended_on: String,
    locale: Option<String>,
}

impl FormPage<'_> {
    async fn episode(&self, id: &str, language: &str, rejected: Option<Rejected<'_>>) -> Response {
        let (principal, tenant) =
            match begin(self.ctx, self.session, self.slug, &self.request_id).await {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
        let result = async {
            let (person, _) = people::read(&tenant, self.person_id, principal.time_zone()).await?;
            let person = person.data;
            access::require_person_access(&tenant, person.id, PersonAccess::View).await?;
            let (row, links, entries) =
                browser::event_details(&tenant, person.id, id, false).await?;
            let today = chrono::Utc::now()
                .with_timezone(&principal.time_zone())
                .date_naive();
            let labels =
                report_pdf::translations(language).map_err(|_| OperationError::Unavailable)?;
            let health = &labels["health_events"];
            let mut event = browser::display(&row, &links, &entries);
            let end_min = entries.last().map_or(row.started_on, |entry| {
                row.started_on.max(entry.occurred_on)
            });
            let entries = entries
                .iter()
                .rev()
                .map(|entry| {
                    json!({
                        "id": entry.portable_id,
                        "date": crate::views::local_date(entry.occurred_on, &labels),
                        "time": entry.occurred_time.map(|time| time.format("%H:%M").to_string()),
                        "time_zone": entry.time_zone,
                        "body": entry.body,
                    })
                })
                .collect::<Vec<_>>();
            localise_dates(&mut event, &labels)?;
            let mut others = browser::other_episodes(&tenant, person.id, row.id).await?;
            for other in &mut others {
                localise_dates(other, &labels)?;
            }
            let can_end = row.ended_on.is_none()
                && end_min <= today
                && access::can_access_person(&tenant, person.id, PersonAccess::Manage).await?;
            let can_append = row.ended_on.is_none()
                && row.started_on <= today
                && access::can_access_person(&tenant, person.id, PersonAccess::Record).await?;
            let date_error = matches!(
                &rejected,
                Some(Rejected::End(_, OperationError::Validation { .. }))
            );
            let entry_draft = match &rejected {
                Some(Rejected::Entry(draft, OperationError::Validation { .. })) if can_append => {
                    Some(*draft)
                }
                _ => None,
            };
            let error = rejected.as_ref().map(|rejected| match rejected {
                Rejected::End(_, OperationError::Validation { .. }) if end_min > row.started_on => {
                    &health["episode"]["end_update_range"]
                }
                Rejected::End(_, OperationError::Validation { .. }) => {
                    &health["episode"]["end_range"]
                }
                Rejected::Entry(_, OperationError::Validation { .. }) => {
                    &health["episode"]["entry_invalid"]
                }
                _ => match rejected.error() {
                    OperationError::Conflict { .. } => &health["browser"]["stale_error"],
                    _ => &health["browser"]["unavailable_error"],
                },
            });
            let draft = match &rejected {
                Some(Rejected::End(value, _)) if date_error => {
                    value.parse::<chrono::NaiveDate>().unwrap_or(today)
                }
                _ => today,
            };
            let mut data = super::super::super::medications::rendering::appearance_context();
            data["slug"] = json!(self.slug);
            data["lang"] = json!(language);
            data["title"] = health["episode"]["details"].clone();
            data["person"] = json!(person);
            data["event"] = event;
            data["others"] = json!(others);
            data["can_end"] = json!(can_end);
            data["can_append"] = json!(can_append);
            data["entries"] = json!(entries);
            data["entry_error"] = json!(entry_draft.is_some());
            data["entry_date"] = json!(
                entry_draft
                    .map(|draft| draft.occurred_on.clone())
                    .unwrap_or_else(|| today.to_string())
            );
            data["entry_zone"] = json!(principal.time_zone().name());
            data["entry_time"] = json!(
                entry_draft
                    .and_then(|draft| draft.occurred_time.as_deref())
                    .unwrap_or_default()
            );
            data["entry_body"] = json!(
                entry_draft
                    .map(|draft| draft.body.as_str())
                    .unwrap_or_default()
            );
            data["start_date"] = json!(row.started_on);
            data["end_min"] = json!(end_min);
            data["today"] = json!(today);
            data["end_draft"] = json!(draft);
            data["error"] = json!(error);
            data["date_error"] = json!(date_error);
            data["health_labels"] = health.clone();
            data["labels"] = labels;
            Ok::<_, OperationError>(data)
        }
        .await;
        let data = match result {
            Ok(value) => value,
            Err(error) => return operation_error(error),
        };
        let response = rendering::render(
            self.view,
            self.token,
            "health_events/detail.html",
            data,
            rejected.as_ref().map(Rejected::error),
        );
        if tenant.commit().await.is_err() {
            return unavailable();
        }
        response
    }
}

pub(in crate::controllers::people) async fn detail(
    State(ctx): State<AppContext>,
    Path((slug, person_id, id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Query(filters): Query<Filters>,
) -> Response {
    let language = report_pdf::locale(
        filters
            .locale
            .as_deref()
            .or_else(|| headers.get(header::ACCEPT_LANGUAGE)?.to_str().ok())
            .unwrap_or("en"),
    );
    FormPage {
        ctx: &ctx,
        session: &session,
        token: &token,
        view: &view,
        slug: &slug,
        person_id: &person_id,
        request_id: request_id(request),
    }
    .episode(&id, language, None)
    .await
}

pub(in crate::controllers::people) async fn end_episode(
    State(ctx): State<AppContext>,
    Path((slug, person_id, id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(form): AxumForm<EndForm>,
) -> Response {
    if token
        .verify(form.authenticity_token.as_deref().unwrap_or_default())
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let request_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let language = report_pdf::locale(form.locale.as_deref().unwrap_or("en"));
    let result = async {
        let (person, _) = people::read(&tenant, &person_id, principal.time_zone()).await?;
        let today = chrono::Utc::now()
            .with_timezone(&principal.time_zone())
            .date_naive();
        browser::end_episode(
            &tenant,
            person.data.id,
            &id,
            &form.etag,
            &form.ended_on,
            today,
            principal.provenance(),
        )
        .await?;
        Ok::<_, OperationError>(person.data.id)
    }
    .await;
    match result {
        Ok(subject) => {
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            (
                StatusCode::SEE_OTHER,
                [
                    (header::LOCATION, format!("/households/{slug}/people/{subject}/health_events/{id}?locale={language}")),
                    (header::CACHE_CONTROL, "no-store".into()),
                ],
            ).into_response()
        }
        Err(error) => {
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            if !matches!(
                error,
                OperationError::Conflict { .. } | OperationError::Validation { .. }
            ) {
                return operation_error(error);
            }
            FormPage {
                ctx: &ctx,
                session: &session,
                token: &token,
                view: &view,
                slug: &slug,
                person_id: &person_id,
                request_id,
            }
            .episode(&id, language, Some(Rejected::End(&form.ended_on, &error)))
            .await
        }
    }
}

pub(in crate::controllers::people) async fn add_entry(
    State(ctx): State<AppContext>,
    Path((slug, person_id, id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(form): AxumForm<EntryForm>,
) -> Response {
    if token
        .verify(form.authenticity_token.as_deref().unwrap_or_default())
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let request_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let language = report_pdf::locale(form.locale.as_deref().unwrap_or("en"));
    let draft = entries::Draft {
        occurred_on: form.occurred_on,
        occurred_time: form.occurred_time,
        body: form.body,
    };
    let result = async {
        let (person, _) = people::read(&tenant, &person_id, principal.time_zone()).await?;
        entries::append(
            &tenant,
            &person.data,
            &id,
            &form.etag,
            &draft,
            principal.time_zone(),
            principal.provenance(),
        )
        .await?;
        Ok::<_, OperationError>(person.data.id)
    }
    .await;
    match result {
        Ok(subject) => {
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            (
                StatusCode::SEE_OTHER,
                [
                    (header::LOCATION, format!("/households/{slug}/people/{subject}/health_events/{id}?locale={language}")),
                    (header::CACHE_CONTROL, "no-store".into()),
                ],
            ).into_response()
        }
        Err(error) => {
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            if !matches!(
                error,
                OperationError::Conflict { .. } | OperationError::Validation { .. }
            ) {
                return operation_error(error);
            }
            FormPage {
                ctx: &ctx,
                session: &session,
                token: &token,
                view: &view,
                slug: &slug,
                person_id: &person_id,
                request_id,
            }
            .episode(&id, language, Some(Rejected::Entry(&draft, &error)))
            .await
        }
    }
}
