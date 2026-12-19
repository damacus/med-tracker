use super::*;

use crate::models::care::follow_up_drafts::shares;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::controllers::reports) struct ShareForm {
    authenticity_token: String,
    viewer_id: String,
    recipient: i64,
    revision: i64,
    intent: String,
}

pub(in crate::controllers::reports) async fn picker(
    State(ctx): State<AppContext>,
    Path((slug, person_id, task)): Path<(String, i64, Uuid)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
) -> Response {
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let subject = PersonId::from_database(person_id);
    let result = async {
        let share = shares::picker(&tenant, subject, task).await?;
        let person = selection(&tenant, &person_id.to_string(), PersonAccess::Manage).await?;
        let mut data = appearance_context();
        data["title"] = json!("Ask for help");
        data["slug"] = json!(slug);
        data["person_id"] = json!(person_id);
        data["person_name"] = json!(person.name);
        data["task"] = json!(task);
        data["share"] = json!(share);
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
            .view(&view, "reports/follow_up_share.html", data)
            .map_err(|_| OperationError::Unavailable)
    }
    .await;
    private(match result {
        Ok(response) => (token, response).into_response(),
        Err(error) => operation_error(error),
    })
}

pub(in crate::controllers::reports) async fn change(
    State(ctx): State<AppContext>,
    Path((slug, person_id, task)): Path<(String, i64, Uuid)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    Form(input): Form<ShareForm>,
) -> Response {
    if token.verify(&input.authenticity_token).is_err() {
        return private(operation_error(OperationError::NotFound));
    }
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let subject = PersonId::from_database(person_id);
    let result = async {
        if input.viewer_id.parse::<i64>().ok() != Some(principal.account_id()) {
            return Err(OperationError::NotFound);
        }
        match input.intent.as_str() {
            "share" => {
                shares::share(&tenant, subject, task, input.recipient, input.revision).await?
            }
            "stop" => {
                shares::stop_sharing(&tenant, subject, task, input.recipient, input.revision)
                    .await?
            }
            _ => return Err(OperationError::NotFound),
        }
        principal
            .revalidate_account_person(tenant.transaction(), subject)
            .await?;
        follow_up_drafts::authorize(&tenant, subject).await?;
        tenant.commit().await?;
        Ok(Redirect::to(&format!(
            "/households/{slug}/reports/follow-up/{person_id}/shares/{task}"
        ))
        .into_response())
    }
    .await;
    private(match result {
        Ok(response) => response,
        Err(error) => operation_error(error),
    })
}

pub(in crate::controllers::reports) async fn received(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    ViewEngine(view): ViewEngine<TeraView>,
) -> Response {
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let result = async {
        let mut data = appearance_context();
        data["title"] = json!("Tasks shared with me");
        data["slug"] = json!(slug);
        let current_person = PersonId::from_database(tenant.membership().person_id);
        principal
            .revalidate_account_person(tenant.transaction(), current_person)
            .await?;
        data["tasks"] = json!(shares::received_tasks(&tenant).await?);
        tenant.commit().await?;
        format::render()
            .view(&view, "reports/follow_up_received.html", data)
            .map_err(|_| OperationError::Unavailable)
    }
    .await;
    private(match result {
        Ok(response) => response,
        Err(error) => operation_error(error),
    })
}
