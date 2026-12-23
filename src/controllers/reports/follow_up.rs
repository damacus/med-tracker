use super::*;
use crate::controllers::shell::{ReadQuery, ReadShellView, start_page};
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
    ReadShellView {
        mut view, deferred, ..
    }: ReadShellView<plan_read::Empty>,
) -> Response {
    let page = match start_page(&ctx, &session, &slug, request_id(request)).await {
        Ok(page) => page,
        Err(response) => return private(*response),
    };
    let result = async {
        let principal = &page.principal;
        let tenant = &page.tenant;
        let subject = PersonId::from_database(person_id);
        let draft = follow_up_drafts::open(tenant, subject).await?;
        let person = plan_read::subject(tenant, person_id).await?;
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
            follow_up_drafts::visits(tenant, subject, draft.content.visit_ref.as_deref()).await?
        );
        data["draft"] = json!(draft);
        let records = follow_up_drafts::current(tenant, subject, draft.revision);
        let identity = page.finish_actor(records).await?;
        plan_read::finish(page, identity, deferred, &mut view, &slug, &token).await?;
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
    ReadShellView {
        mut view, deferred, ..
    }: ReadShellView<plan_read::Empty>,
) -> Response {
    let preview = match surface.as_str() {
        "plan" => false,
        "print" => true,
        _ => return private(StatusCode::NOT_FOUND.into_response()),
    };
    let page = match start_page(&ctx, &session, &slug, request_id(request)).await {
        Ok(page) => page,
        Err(response) => return private(*response),
    };
    let result = async {
        let principal = &page.principal;
        let tenant = &page.tenant;
        let subject = PersonId::from_database(person_id);
        let plan =
            follow_up_drafts::plan(tenant, subject, (!preview).then(|| principal.time_zone()))
                .await?;
        let person = plan_read::subject(tenant, person_id).await?;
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
        let records = follow_up_drafts::current(tenant, subject, plan.revision);
        let identity = page.finish_actor(records).await?;
        plan_read::finish(page, identity, deferred, &mut view, &slug, &token).await?;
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

impl ReadQuery for PdfRequest {
    const GET_LOOKUP: access::MembershipLookup = access::MembershipLookup::BrowserRead;
}

pub(super) async fn pdf(
    State(ctx): State<AppContext>,
    Path((slug, person_id)): Path<(String, i64)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    ReadShellView {
        view,
        filters: input,
        ..
    }: ReadShellView<PdfRequest>,
) -> Response {
    let request_id = request_id(request);
    let page = match start_page(&ctx, &session, &slug, request_id.clone()).await {
        Ok(page) => page,
        Err(response) => return private(*response),
    };
    let result = async {
        let tenant = &page.tenant;
        let subject = PersonId::from_database(person_id);
        let plan = follow_up_drafts::plan(tenant, subject, None).await?;
        if plan.revision != input.revision {
            return Err(OperationError::NotFound);
        }
        let person = plan_read::subject(tenant, person_id).await?;
        let binding = |page: &crate::models::identity::browser::BrowserPage| {
            let member = page.tenant.membership();
            (
                page.principal.account_id(),
                page.tenant.scope().household_id,
                member.id,
                member.person_id,
                member.permissions_version,
                member.role.clone(),
            )
        };
        let expected = binding(&page);
        page.finish_query(sea_orm::sea_query::Expr::val(true)).await?;
        page.tenant.commit().await?;
        let engine = view.document_engine();
        let bytes = tokio::task::spawn_blocking(move || report_pdf::render_follow_up(&engine, plan, person.name))
            .await
            .map_err(|_| OperationError::unavailable("follow_up_pdf_join"))?
            .map_err(|_| OperationError::unavailable("follow_up_pdf_render"))?;
        let page = start_page(&ctx, &session, &slug, request_id)
            .await
            .map_err(|_| OperationError::NotFound)?;
        let tenant = &page.tenant;
        if expected != binding(&page) {
            return Err(OperationError::NotFound);
        }
        let revision = follow_up_drafts::revision(tenant, subject).await?;
        if revision != input.revision {
            return Err(OperationError::NotFound);
        }
        let event = if input.inline { "reports.follow_up_plan.previewed" } else { "reports.follow_up_plan.downloaded" };
        report_data::record_download(
            tenant, event,
            json!({"person_id":person_id, "revision":revision, "format":"pdf", "outcome":"success"}),
        ).await?;
        page.finish_query(follow_up_drafts::current(tenant, subject, revision)).await?;
        page.tenant.commit().await?;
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
