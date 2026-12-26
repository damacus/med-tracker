use super::*;

#[derive(Deserialize)]
pub(in crate::controllers::people) struct EntryForm {
    viewer_id: i64,
    dialog: Option<bool>,
    #[serde(flatten)]
    submission: Submission,
}

pub(in crate::controllers::people) async fn index(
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
    match page.can_record().await {
        Ok(true) => {}
        Ok(false) => return operation_error(OperationError::Forbidden),
        Err(error) => return operation_error(error),
    }
    let draft = page.draft();
    render(page, draft, None).await
}

pub(in crate::controllers::people) async fn submit(
    State(ctx): State<AppContext>,
    Path(path): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(form): AxumForm<EntryForm>,
) -> Response {
    let fields = form.submission;
    if token.verify(&fields.authenticity_token).is_err() {
        return operation_error(OperationError::Forbidden);
    }
    let page = match Page::open(&ctx, &session, path, request, token, view, &fields.locale).await {
        Ok(page) => page,
        Err(response) => return response,
    };
    if form.viewer_id != page.tenant().scope().actor.account_id
        || fields.person_id != page.person.portable_id
    {
        return operation_error(OperationError::Forbidden);
    }
    if !matches!(fields.action, Action::Create)
        || fields.draft.kind != Kind::BodyWeight
        || !fields.draft.etag.is_empty()
    {
        return operation_error(weight::invalid());
    }
    let response = save_submission(page, fields, true).await;
    if form.dialog == Some(true) && response.status() == StatusCode::SEE_OTHER {
        return (
            StatusCode::NO_CONTENT,
            [(header::CACHE_CONTROL, "no-store")],
        )
            .into_response();
    }
    response
}

pub(super) async fn render(page: Page, draft: Draft, error: Option<OperationError>) -> Response {
    let data = page.form_context(draft, error.as_ref()).map(|mut data| {
        data["title"] = data["labels"]["weight"]["record"].clone();
        data
    });
    page.render_data("people/weight-entry.html", data, error)
        .await
}
