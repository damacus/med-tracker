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
    ViewEngine(view): ViewEngine<TeraView>,
) -> Response {
    let (_, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(result) => result,
        Err(error) => return authentication_error(error),
    };
    let result = async {
        let zone = weekly_recap::household_zone(&tenant).await?;
        let recap = weekly_recap::report(&tenant, week, Utc::now(), zone).await?;
        tenant.commit().await?;
        Ok::<_, OperationError>(recap)
    }
    .await;
    let recap = match result {
        Ok(recap) => recap,
        Err(error) => return operation_error(error),
    };
    let mut context = appearance_context();
    context["title"] = json!("Weekly recap");
    context["slug"] = json!(slug);
    context["recap"] = json!(recap);
    match format::render().view(&view, "reports/weekly-recap.html", context) {
        Ok(response) => (token, [(header::CACHE_CONTROL, "no-store")], response).into_response(),
        Err(_) => unavailable(),
    }
}
