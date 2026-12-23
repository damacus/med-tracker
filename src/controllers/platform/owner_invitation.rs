use super::*;

pub(super) async fn show(
    State(ctx): State<AppContext>,
    Extension(service): Extension<IdentityService>,
    headers: HeaderMap,
    token: CsrfToken,
    PlatformView(view, _): PlatformView,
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
    if let Err(error) =
        platform::read_administrator(&transaction, account_id, "read_platform_users").await
    {
        return operation_error(error);
    }
    if transaction.commit().await.is_err() {
        return unavailable();
    }
    render_form(&view, token, None)
}

fn render_form(view: &TeraView, token: CsrfToken, rejected: Option<&InviteOwner>) -> Response {
    let Ok(authenticity_token) = token.authenticity_token() else {
        return unavailable();
    };
    match format::render().view(
        view,
        "administration/service/invite_owner.html",
        json!({
            "title":"Invite new household owner",
            "authenticity_token":authenticity_token,
            "rejected":rejected.is_some(),
            "name":rejected.map_or("", |form| form.name.as_str()),
            "email":rejected.map_or("", |form| form.email.as_str()),
        }),
    ) {
        Ok(response) => (
            if rejected.is_some() {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::OK
            },
            token,
            response,
        )
            .into_response(),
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
    let response = proof(
        &service,
        &headers,
        request_id,
        token.clone(),
        &view,
        &form.authenticity_token,
        (
            json!({"action":"platform_invite_owner","name":form.name,"email":form.email}),
            "new household invitation",
        ),
    )
    .await;
    if response.status() == StatusCode::BAD_REQUEST {
        render_form(&view, token, Some(&form))
    } else {
        response
    }
}
