use super::*;
use crate::models::{
    care::weekly_recap,
    identity::{browser, resource::AuthenticationError},
};

pub(crate) fn routes() -> Routes {
    Routes::new()
        .prefix("/weekly-recaps")
        .add("/{household_id}/{week}", get(open))
}

async fn open(
    State(ctx): State<AppContext>,
    Path((household_id, week)): Path<(i64, NaiveDate)>,
    session: Session<SessionPgPool>,
) -> Response {
    let principal =
        match browser::authenticate(&ctx.db, &session, ctx.config.settings.as_ref()).await {
            Ok(principal) => principal,
            Err(AuthenticationError::Unauthenticated) => {
                session.set("weekly_recap_pending", (household_id, week));
                session.set_store(true);
                return authentication_error(AuthenticationError::Unauthenticated);
            }
            Err(error) => return authentication_error(error),
        };
    let households = match principal.households(&ctx.db).await {
        Ok(rows) => rows,
        Err(error) => return authentication_error(error),
    };
    let Some(household) = households.iter().find(|row| row.id == household_id) else {
        return operation_error(OperationError::NotFound);
    };
    (
        [(header::CACHE_CONTROL, "no-store")],
        Redirect::to(&format!(
            "/households/{}/reports/weekly/{week}",
            household.slug
        )),
    )
        .into_response()
}

pub(super) async fn show(
    State(ctx): State<AppContext>,
    Path((slug, week)): Path<(String, NaiveDate)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ReadShellView {
        mut view, deferred, ..
    }: ReadShellView<ReportShell>,
) -> Response {
    let page = match start_page(&ctx, &session, &slug, request_id(request)).await {
        Ok(page) => page,
        Err(response) => return *response,
    };
    let result = async {
        let zone = weekly_recap::household_zone(&page.tenant).await?;
        let now = Utc::now();
        let (recap, people) =
            weekly_recap::report_with_people(&page.tenant, week, now, zone).await?;
        let identity =
            report_identity(&page, &people, now.with_timezone(&zone).date_naive()).await?;
        Ok::<_, OperationError>((recap, identity))
    }
    .await;
    let (recap, identity) = match result {
        Ok(result) => result,
        Err(error) => return operation_error(error),
    };
    let (tenant, layout) = ShellData::from_page(page, identity);
    if let Some(shell) = deferred
        && let Err(response) = shell.attach(&mut view, &slug, &token, layout)
    {
        return *response;
    }
    let mut context = appearance_context();
    context["title"] = json!("Weekly recap");
    context["slug"] = json!(slug);
    context["start_label"] = json!(recap.start.format("%-d %b %Y").to_string());
    context["end_label"] = json!(recap.end.format("%-d %b %Y").to_string());
    context["recap"] = json!(recap);
    let response = match format::render().view(&view, "reports/weekly-recap.html", context) {
        Ok(response) => (token, [(header::CACHE_CONTROL, "no-store")], response).into_response(),
        Err(_) => return unavailable(),
    };
    commit_render(tenant, response).await
}
