use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::controllers::people) struct EndForm {
    authenticity_token: Option<String>,
    etag: String,
    ended_on: String,
    locale: Option<String>,
}

impl FormPage<'_> {
    async fn episode(
        &self,
        id: &str,
        language: &str,
        rejected: Option<(&str, &OperationError)>,
    ) -> Response {
        let (principal, tenant) =
            match begin(self.ctx, self.session, self.slug, &self.request_id).await {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
        let result = async {
            let (person, _) = people::read(&tenant, self.person_id, principal.time_zone()).await?;
            let person = person.data;
            access::require_person_access(&tenant, person.id, PersonAccess::View).await?;
            let (row, links, _) = browser::event(&tenant, person.id, id).await?;
            let today = chrono::Utc::now()
                .with_timezone(&principal.time_zone())
                .date_naive();
            let labels =
                report_pdf::translations(language).map_err(|_| OperationError::Unavailable)?;
            let health = &labels["health_events"];
            let mut event = browser::display(&row, &links);
            localise_dates(&mut event, &labels)?;
            let mut others = browser::other_episodes(&tenant, person.id, row.id).await?;
            for other in &mut others {
                localise_dates(other, &labels)?;
            }
            let can_end = row.ended_on.is_none()
                && row.started_on <= today
                && access::can_access_person(&tenant, person.id, PersonAccess::Manage).await?;
            let date_error = rejected
                .is_some_and(|(_, error)| matches!(error, OperationError::Validation { .. }));
            let error = rejected.map(|(_, error)| match error {
                OperationError::Validation { .. } => &health["episode"]["end_range"],
                OperationError::Conflict { .. } => &health["browser"]["stale_error"],
                _ => &health["browser"]["unavailable_error"],
            });
            let draft = rejected
                .filter(|_| date_error)
                .and_then(|(value, _)| value.parse::<chrono::NaiveDate>().ok())
                .unwrap_or(today);
            let mut data = super::super::super::medications::rendering::appearance_context();
            data["slug"] = json!(self.slug);
            data["lang"] = json!(language);
            data["title"] = health["episode"]["details"].clone();
            data["person"] = json!(person);
            data["event"] = event;
            data["others"] = json!(others);
            data["can_end"] = json!(can_end);
            data["start_date"] = json!(row.started_on);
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
            rejected.map(|(_, error)| error),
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
            .episode(&id, language, Some((&form.ended_on, &error)))
            .await
        }
    }
}
