use super::*;

pub(super) async fn show(
    State(ctx): State<AppContext>,
    Extension(service): Extension<IdentityService>,
    headers: HeaderMap,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
) -> Response {
    let Ok(identity) = browser_identity(&service, &session_request(&headers)).await else {
        return unavailable();
    };
    let BrowserIdentity::Authenticated { user, .. } = identity else {
        return Redirect::to("/login").into_response();
    };
    let Ok(account_id) = user.id.display_string().and_then(|id| clinical_id(&id)) else {
        return unavailable();
    };
    let Ok(transaction) = platform::begin(&ctx.db).await else {
        return unavailable();
    };
    if let Err(error) = platform::administrator(&transaction, account_id).await {
        return operation_error(error);
    }
    if transaction.commit().await.is_err() {
        return unavailable();
    }
    let Ok(authenticity_token) = token.authenticity_token() else {
        return unavailable();
    };
    match format::render().view(
        &view,
        "administration/service/invite_owner.html",
        json!({"title":"Invite new household owner","authenticity_token":authenticity_token}),
    ) {
        Ok(response) => (token, response).into_response(),
        Err(_) => unavailable(),
    }
}

#[derive(Deserialize)]
pub(super) struct InviteOwner {
    name: String,
    email: String,
    authenticity_token: String,
}

pub(super) async fn submit(
    Extension(service): Extension<IdentityService>,
    headers: HeaderMap,
    request_id: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Form(form): Form<InviteOwner>,
) -> Response {
    proof(
        &service,
        &headers,
        request_id,
        token,
        &view,
        &form.authenticity_token,
        (
            json!({"action":"platform_invite_owner","name":form.name,"email":form.email}),
            "new household invitation",
        ),
    )
    .await
}
