use super::{
    administration,
    medications::{authentication_error, begin, operation_error, request_id, unavailable},
    shell::{GuardianView, ManagementView, ShellData},
};
use crate::models::{
    care::{
        person_schedules::{
            ClinicalRevision, PersonScheduleId, binding_choices, projection, sharing,
        },
        report_pdf,
    },
    errors::OperationError,
    identity::browser,
    ids::{AccountId, MedicationId},
};
use axum::{
    Extension,
    extract::{Form, Query, Request},
    http::{HeaderMap, HeaderValue, header},
    response::{IntoResponse, Redirect},
};
use axum_csrf::CsrfToken;
use axum_session::Session;
use axum_session_sqlx::SessionPgPool;
use loco_rs::{controller::middleware::request_id::LocoRequestId, prelude::*};
use serde::Deserialize;
use serde_json::json;

pub fn routes() -> Routes {
    Routes::new()
        .add("/profile/care-sharing", get(index))
        .add("/profile/care-sharing/{id}/withdraw", post(withdraw))
        .add("/households/{slug}/admin/shared-plans", get(plans))
        .add(
            "/households/{slug}/admin/shared-plans/{id}/bind",
            post(bind),
        )
}

#[derive(Deserialize)]
struct Review {
    review: Option<i64>,
}

async fn plans(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    request: Option<Extension<LocoRequestId>>,
    ManagementView(mut view, shell): ManagementView,
    incoming: Request,
) -> Response {
    let query = incoming.uri().query();
    let language = match administration::presentation_language(query, incoming.headers()) {
        Ok(value) => value,
        Err(_) => return administration::presentation_invalid_link(&view, incoming.headers()),
    };
    let (account_id, choices) = {
        let page = match browser::begin_browser_page(
            &ctx.db,
            &session,
            &slug,
            request_id(request),
            ctx.config.settings.as_ref(),
        )
        .await
        {
            Ok(value) => value,
            Err(error) => return authentication_error(error),
        };
        let account_id = page.principal.account_id();
        let choices = match binding_choices::list(&page.tenant).await {
            Ok(value) => value,
            Err(error) => {
                return private(operation_error(
                    page.tenant.rollback().await.err().unwrap_or(error),
                ));
            }
        };
        let disclosure = match binding_choices::disclosure(&page.tenant, &choices) {
            Ok(value) => value,
            Err(error) => return private(operation_error(error)),
        };
        let identity = match page.finish_actor(disclosure).await {
            Ok(value) => value,
            Err(error) => return private(operation_error(error)),
        };
        let (tenant, layout) = ShellData::from_page(page, identity);
        if let Err(error) = tenant.commit().await {
            return private(operation_error(error));
        }
        if let Err(response) = shell.attach(&mut view, &slug, &token, layout) {
            return *response;
        }
        (account_id, choices)
    };
    let (Some(mut data), Ok(csrf)) = (labels(language), token.authenticity_token()) else {
        return unavailable();
    };
    data["title"] = data["sharing"]["plans"].clone();
    data["language_suffix"] = json!(administration::language_suffix(language, query.is_some()));
    data["authenticity_token"] = json!(csrf);
    data["account_id"] = json!(account_id);
    data["slug"] = json!(slug);
    data["choices"] = json!(choices);
    match format::render().view(&view, "administration/shared_plans.html", data) {
        Ok(response) => private((token, response).into_response()),
        Err(_) => unavailable(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    lang: Option<String>,
    authenticity_token: String,
    account_id: i64,
    approval_id: i64,
    revision: i64,
    medication_id: i64,
}

async fn bind(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    request: Option<Extension<LocoRequestId>>,
    Form(form): Form<Binding>,
) -> Response {
    if token.verify(&form.authenticity_token).is_err() {
        return private(operation_error(OperationError::Forbidden));
    }
    let suffix = match form.lang.as_deref() {
        Some(value) => match administration::supported_language(value) {
            Some(language) => administration::language_suffix(language, true),
            None => return private(operation_error(OperationError::NotFound)),
        },
        None => String::new(),
    };
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let result = async {
        if form.account_id != principal.account_id() {
            return Err(OperationError::Forbidden);
        }
        let command = projection::BindStock {
            approval: projection::BindingApproval::Reviewed(form.approval_id),
            plan: PersonScheduleId::parse(&id)?,
            revision: ClinicalRevision::parse(form.revision)?,
            medication: MedicationId::from_database(form.medication_id),
        };
        projection::bind(&tenant, command, principal.provenance()).await
    }
    .await;
    if let Err(error) = result {
        return private(operation_error(
            tenant.rollback().await.err().unwrap_or(error),
        ));
    }
    match tenant.commit().await {
        Ok(()) => private(
            Redirect::to(&format!("/households/{slug}/admin/shared-plans{suffix}")).into_response(),
        ),
        Err(error) => private(operation_error(error)),
    }
}

fn private(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn labels(locale: &str) -> Option<serde_json::Value> {
    let labels = report_pdf::translations(locale).ok()?;
    let mut data = super::medications::rendering::appearance_context();
    data["lang"] = json!(locale);
    data["sharing"] = labels["care_sharing"].clone();
    data["labels"] = labels;
    Some(data)
}

async fn index(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    mut view: GuardianView,
    headers: HeaderMap,
    Query(page): Query<Review>,
) -> Response {
    let (principal, db) =
        match browser::begin_account_read(&ctx.db, &session, ctx.config.settings.as_ref()).await {
            Ok(value) => value,
            Err(error) => return authentication_error(error),
        };
    let actor = AccountId::from_database(principal.account_id());
    let shares = match sharing::guardian_shares(&db, actor).await {
        Ok(value) => value,
        Err(error) => {
            if let Err(error) = db.rollback().await {
                return operation_error(error.into());
            }
            return operation_error(error);
        }
    };
    if let Err(error) = view.verify_sharing(&principal, &db, &shares).await {
        return private(operation_error(error));
    }
    if let Err(error) = db.commit().await {
        return operation_error(error.into());
    }
    if let Some(id) = page.review
        && !shares.iter().any(|share| share.id == id)
    {
        return private(operation_error(OperationError::NotFound));
    }
    let (Some(mut data), Ok(csrf)) = (
        labels(administration::fallback_language(&headers)),
        token.authenticity_token(),
    ) else {
        return unavailable();
    };
    data["title"] = data["sharing"]["title"].clone();
    data["authenticity_token"] = json!(csrf);
    data["account_id"] = json!(actor.get());
    data["shares"] = json!(shares);
    data["review"] = json!(page.review);
    data["withdrawn"] = json!(session.get::<i64>("care_share_withdrawn") == Some(actor.get()));
    session.remove("care_share_withdrawn");
    match format::render().view(&view.0, "profile/care_sharing.html", data) {
        Ok(response) => private((token, response).into_response()),
        Err(_) => unavailable(),
    }
}

#[derive(Deserialize)]
struct Withdrawal {
    authenticity_token: String,
    account_id: i64,
    confirmed: bool,
}

async fn withdraw(
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    request: Option<Extension<LocoRequestId>>,
    Form(form): Form<Withdrawal>,
) -> Response {
    if !form.confirmed || token.verify(&form.authenticity_token).is_err() {
        return private(operation_error(OperationError::Forbidden));
    }
    let principal =
        match browser::authenticate(&ctx.db, &session, ctx.config.settings.as_ref()).await {
            Ok(value) => value,
            Err(error) => return authentication_error(error),
        };
    if form.account_id != principal.account_id() {
        return private(operation_error(OperationError::Forbidden));
    }
    let db = match principal.account_transaction(&ctx.db, true).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let actor = AccountId::from_database(principal.account_id());
    let result = async {
        if !sharing::guardian_shares(&db, actor)
            .await?
            .iter()
            .any(|share| share.id == id)
        {
            return Err(OperationError::NotFound);
        }
        sharing::withdraw(&db, actor, id, &request_id(request), principal.provenance()).await
    }
    .await;
    match result {
        Ok(()) => match db.commit().await {
            Ok(()) => {
                session.set("care_share_withdrawn", actor.get());
                private(Redirect::to("/profile/care-sharing").into_response())
            }
            Err(error) => private(operation_error(error.into())),
        },
        Err(error) => match db.rollback().await {
            Ok(()) => private(operation_error(error)),
            Err(error) => private(operation_error(error.into())),
        },
    }
}
