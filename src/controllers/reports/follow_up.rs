use super::*;
use axum::{Json, extract::rejection::JsonRejection};
use uuid::Uuid;

pub(super) mod share;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SaveRequest {
    authenticity_token: String,
    viewer_id: String,
    draft: follow_up_drafts::Draft,
    request_id: Uuid,
    intent: Option<follow_up_drafts::Intent>,
}

fn private(mut response: Response) -> Response {
    response.headers_mut().insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    no_store(response)
}

pub(super) async fn edit(
    State(ctx): State<AppContext>,
    Path((slug, person_id)): Path<(String, i64)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
) -> Response {
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let result = async {
        let subject = PersonId::from_database(person_id);
        let draft = follow_up_drafts::open(&tenant, subject).await?;
        let person = selection(&tenant, &person_id.to_string(), PersonAccess::Manage).await?;
        let mut data = appearance_context();
        data["title"] = json!("Make a follow-up plan");
        data["slug"] = json!(slug);
        data["person"] = json!({"id": person.id, "name": person.name});
        data["viewer_id"] = json!(principal.account_id().to_string());
        data["authenticity_token"] = json!(
            token
                .authenticity_token()
                .map_err(|_| OperationError::Unavailable)?
        );
        data["visits"] = json!(
            follow_up_drafts::visits(&tenant, subject, draft.content.visit_ref.as_deref()).await?
        );
        data["draft"] = json!(draft);
        principal
            .revalidate_account_person(tenant.transaction(), subject)
            .await?;
        follow_up_drafts::authorize(&tenant, subject).await?;
        tenant.commit().await?;
        format::render()
            .view(&view, "reports/follow_up_draft.html", data)
            .map_err(|_| OperationError::Unavailable)
    }
    .await;
    private(match result {
        Ok(response) => (token, response).into_response(),
        Err(error) => operation_error(error),
    })
}

pub(super) async fn save(
    State(ctx): State<AppContext>,
    Path((slug, person_id)): Path<(String, i64)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    input: std::result::Result<Json<SaveRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = input else {
        return private(StatusCode::UNPROCESSABLE_ENTITY.into_response());
    };
    if token.verify(&input.authenticity_token).is_err() {
        return private(operation_error(OperationError::Forbidden));
    }
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let result = async {
        if input.viewer_id.parse::<i64>().ok() != Some(principal.account_id()) {
            return Err(OperationError::NotFound);
        }
        let subject = PersonId::from_database(person_id);

        let person = selection(&tenant, &person_id.to_string(), PersonAccess::Manage).await?;
        let saved = follow_up_drafts::save(
            &tenant,
            subject,
            &person.name,
            follow_up_drafts::Change {
                draft: input.draft,
                request_id: input.request_id,
                intent: input.intent,
            },
        )
        .await?;
        principal
            .revalidate_account_person(tenant.transaction(), subject)
            .await?;
        follow_up_drafts::authorize(&tenant, subject).await?;
        tenant.commit().await?;
        Ok(saved)
    }
    .await;
    private(match result {
        Ok(saved) => Json(saved).into_response(),
        Err(error) => operation_error(error),
    })
}

pub(super) async fn plan(
    State(ctx): State<AppContext>,
    Path((slug, person_id, surface)): Path<(String, i64, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
) -> Response {
    let preview = match surface.as_str() {
        "plan" => false,
        "print" => true,
        _ => return private(StatusCode::NOT_FOUND.into_response()),
    };
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let result = async {
        let subject = PersonId::from_database(person_id);
        let plan =
            follow_up_drafts::plan(&tenant, subject, (!preview).then(|| principal.time_zone()))
                .await?;
        let person = selection(&tenant, &person_id.to_string(), PersonAccess::Manage).await?;
        let mut data = appearance_context();
        data["title"] = json!("My appointment plan");
        data["slug"] = json!(slug);
        data["person"] = json!({"id": person.id, "name": person.name});
        data["plan"] = json!(plan);
        data["preview"] = json!(preview);
        data["viewer_id"] = json!(principal.account_id().to_string());
        data["authenticity_token"] = json!(
            token
                .authenticity_token()
                .map_err(|_| OperationError::Unavailable)?
        );
        principal
            .revalidate_account_person(tenant.transaction(), subject)
            .await?;
        follow_up_drafts::authorize(&tenant, subject).await?;
        tenant.commit().await?;
        format::render()
            .view(&view, "reports/follow_up_plan.html", data)
            .map_err(|_| OperationError::Unavailable)
    }
    .await;
    private(match result {
        Ok(response) => (token, response).into_response(),
        Err(error) => operation_error(error),
    })
}

#[derive(Deserialize)]
pub(super) struct PdfRequest {
    revision: i64,
    #[serde(default)]
    inline: bool,
}

pub(super) async fn pdf(
    State(ctx): State<AppContext>,
    Path((slug, person_id)): Path<(String, i64)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    Query(input): Query<PdfRequest>,
    ViewEngine(view): ViewEngine<TeraView>,
) -> Response {
    let request_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let result = async {
        let subject = PersonId::from_database(person_id);
        let plan = follow_up_drafts::plan(&tenant, subject, None).await?;
        if plan.revision != input.revision {
            return Err(OperationError::NotFound);
        }
        let person = selection(&tenant, &person_id.to_string(), PersonAccess::Manage).await?;
        principal.revalidate_account_person(tenant.transaction(), subject).await?;
        tenant.commit().await?;
        let expected_account = principal.account_id();
        let engine = view.document_engine();
        let bytes = tokio::task::spawn_blocking(move || report_pdf::render_follow_up(&engine, plan, person.name))
            .await
            .map_err(|_| OperationError::unavailable("follow_up_pdf_join"))?
            .map_err(|_| OperationError::unavailable("follow_up_pdf_render"))?;
        let (principal, tenant) = begin(&ctx, &session, &slug, &request_id).await
            .map_err(|_| OperationError::NotFound)?;
        if principal.account_id() != expected_account {
            return Err(OperationError::NotFound);
        }
        let revision = follow_up_drafts::revision(&tenant, subject).await?;
        if revision != input.revision {
            return Err(OperationError::NotFound);
        }
        principal.revalidate_account_person(tenant.transaction(), subject).await?;
        let event = if input.inline { "reports.follow_up_plan.previewed" } else { "reports.follow_up_plan.downloaded" };
        report_data::record_download(
            &tenant, event,
            json!({"person_id":person_id, "revision":revision, "format":"pdf", "outcome":"success"}),
        ).await?;
        tenant.commit().await?;
        let disposition = if input.inline { "inline" } else { "attachment; filename=\"medtracker-follow-up-plan.pdf\"" };
        Ok((
            [
                (header::CONTENT_TYPE, "application/pdf"),
                (header::CONTENT_DISPOSITION, disposition),
            ],
            bytes,
        ).into_response())
    }.await;
    private(match result {
        Ok(response) => response,
        Err(error) => operation_error(error),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TaskChangeForm {
    authenticity_token: String,
    viewer_id: String,
    revision: i64,
    intent: follow_up_drafts::TaskChange,
    note: Option<String>,
    reminder_time: Option<String>,
}

pub(super) async fn change_task(
    State(ctx): State<AppContext>,
    Path((slug, person_id, task_id)): Path<(String, i64, Uuid)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    Form(input): Form<TaskChangeForm>,
) -> Response {
    if token.verify(&input.authenticity_token).is_err() {
        return private(operation_error(OperationError::NotFound));
    }
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let result = async {
        if input.viewer_id.parse::<i64>().ok() != Some(principal.account_id()) {
            return Err(OperationError::NotFound);
        }
        let subject = PersonId::from_database(person_id);
        let due = input
            .reminder_time
            .as_deref()
            .filter(|text| !text.is_empty())
            .map(|text| {
                use chrono::TimeZone;
                let local = chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M")
                    .ok()
                    .and_then(|time| principal.time_zone().from_local_datetime(&time).single())
                    .ok_or_else(|| OperationError::Validation {
                        details: json!({"error":"Choose a valid local reminder time"}),
                    })?;
                Ok::<_, OperationError>(local.with_timezone(&Utc))
            })
            .transpose()?;
        follow_up_drafts::change_task(
            &tenant,
            subject,
            task_id,
            follow_up_drafts::TaskUpdate {
                revision: input.revision,
                intent: input.intent,
                note: input.note,
                due,
            },
        )
        .await?;
        principal
            .revalidate_account_person(tenant.transaction(), subject)
            .await?;
        follow_up_drafts::authorize(&tenant, subject).await?;
        tenant.commit().await?;
        let suffix = if matches!(input.intent, follow_up_drafts::TaskChange::Edit) {
            ""
        } else {
            "/plan"
        };
        Ok(Redirect::to(&format!(
            "/households/{slug}/reports/follow-up/{person_id}{suffix}"
        ))
        .into_response())
    }
    .await;
    private(match result {
        Ok(response) => response,
        Err(error) => operation_error(error),
    })
}
