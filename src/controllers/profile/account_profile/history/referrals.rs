use super::*;
use crate::models::{
    care::referrals::{self as store, ListQuery, Section, browser::Submission},
    profile::personal_history::{AccessOutcome, record_scoped_access},
};
use axum::{
    extract::rejection::{FormRejection, PathRejection},
    response::Redirect,
};
use uuid::Uuid;

#[derive(Deserialize)]
pub(in crate::controllers::profile::account_profile) struct Destination {
    person_id: i64,
    id: Option<Uuid>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(in crate::controllers::profile::account_profile) struct Options {
    locale: Option<String>,
    past: bool,
    check: bool,
    form: bool,
    after: Option<Uuid>,
}

pub(in crate::controllers::profile::account_profile) async fn show(
    State(ctx): State<AppContext>,
    path: Result<Path<Destination>, PathRejection>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
    options: Result<Query<Options>, QueryRejection>,
) -> Response {
    let page = AccountPage {
        ctx: &ctx,
        session: &session,
        headers: &headers,
        token: &token,
        view: &view,
        request_id: request_id(request),
        household: None,
    };
    let response = Destination::run(&page, path, options, None).await;
    (token, response).into_response()
}

pub(in crate::controllers::profile::account_profile) async fn save(
    State(ctx): State<AppContext>,
    path: Result<Path<Destination>, PathRejection>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    (ViewEngine(view), request, headers): (
        ViewEngine<TeraView>,
        Option<Extension<LocoRequestId>>,
        HeaderMap,
    ),
    options: Result<Query<Options>, QueryRejection>,
    form: Result<Form<Submission>, FormRejection>,
) -> Response {
    let page = AccountPage {
        ctx: &ctx,
        session: &session,
        headers: &headers,
        token: &token,
        view: &view,
        request_id: request_id(request),
        household: None,
    };
    let response = Destination::run(&page, path, options, Some(form)).await;
    (token, response).into_response()
}

impl Destination {
    async fn run(
        page: &AccountPage<'_>,
        path: Result<Path<Self>, PathRejection>,
        options: Result<Query<Options>, QueryRejection>,
        form: Option<Result<Form<Submission>, FormRejection>>,
    ) -> Response {
        let mut response = match (path, options, form.transpose()) {
            (Ok(Path(path)), Ok(Query(options)), Ok(form)) => {
                path.request(page, options, form.map(|Form(value)| value))
                    .await
            }
            _ => StatusCode::BAD_REQUEST.into_response(),
        };
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            header::HeaderValue::from_static("no-store"),
        );
        response.headers_mut().insert(
            header::REFERRER_POLICY,
            header::HeaderValue::from_static("no-referrer"),
        );
        if let Ok(id) = header::HeaderValue::from_str(&page.request_id) {
            response.headers_mut().insert("x-request-id", id);
        }
        response
    }

    async fn denied(
        page: &AccountPage<'_>,
        actor: Option<&HistoryActor>,
        response: Response,
    ) -> Response {
        match deny_history(
            &page.ctx.db,
            actor,
            &page.request_id,
            ReadScope::SelfReferrals,
        )
        .await
        {
            Ok(()) => response,
            Err(error) => operation_error(error),
        }
    }

    async fn request(
        &self,
        page: &AccountPage<'_>,
        options: Options,
        form: Option<Submission>,
    ) -> Response {
        let principal = match browser::authenticate(
            &page.ctx.db,
            page.session,
            page.ctx.config.settings.as_ref(),
        )
        .await
        {
            Ok(principal) => principal,
            Err(error) => return Self::denied(page, None, authentication_error(error)).await,
        };
        let actor = HistoryActor::browser(&principal);
        let health_url = if !options.check
            && self.id.is_none()
            && !options.form
            && form.is_none()
            && !options.past
        {
            match health_destination(
                page.ctx,
                &principal,
                PersonId::from_database(self.person_id),
                &page.request_id,
            )
            .await
            {
                Ok(url) => url,
                Err(response) => return response,
            }
        } else {
            None
        };
        let db = match principal
            .account_transaction(&page.ctx.db, form.is_some())
            .await
        {
            Ok(db) => db,
            Err(error) => {
                return Self::denied(page, Some(&actor), authentication_error(error)).await;
            }
        };
        let result = async {
            let person = access::person_queries::account_person(Actor {
                account_id: principal.account_id(),
            })
            .one(&db)
            .await?
            .filter(|person| person.id == self.person_id)
            .ok_or(OperationError::NotFound)?;
            if options.check && form.is_none() {
                return Ok(StatusCode::NO_CONTENT.into_response());
            }
            let locale = report_pdf::locale(
                options
                    .locale
                    .as_deref()
                    .or_else(|| page.headers.get(header::ACCEPT_LANGUAGE)?.to_str().ok())
                    .unwrap_or("en"),
            );
            let base = format!("/profile/care-history/{}/referrals", person.id);
            let mut error = None;
            if let Some(draft) = &form {
                if page.token.verify(&draft.authenticity_token).is_err() {
                    return Err(OperationError::Forbidden);
                }
                match draft.save(&db, actor.account_id(), self.id).await {
                    Ok(id) => {
                        return Ok(
                            Redirect::to(&format!("{base}/{id}?locale={locale}")).into_response()
                        );
                    }
                    Err(OperationError::Validation { details }) => {
                        error = Some(if details.get("event_date").is_some() {
                            "date_error"
                        } else if details.get("status").is_some() {
                            "status_error"
                        } else {
                            "form_error"
                        });
                    }
                    Err(other) => return Err(other),
                }
            }
            let labels =
                report_pdf::translations(locale).map_err(|_| OperationError::Unavailable)?;
            let mut data = crate::controllers::medications::rendering::appearance_context();
            data["person_name"] = json!(person.name);
            data["base"] = json!(base);
            data["past"] = json!(options.past);
            data["lang"] = json!(locale);
            data["title"] = labels["referrals"]["title"].clone();
            data["labels"] = labels;
            if let Some(id) = self.id {
                let detail = store::read(&db, actor.account_id(), id).await?;
                data["revision"] = json!(detail.revision());
                data["referral"] = json!(detail);
            } else if options.form || form.is_some() {
                data["revision"] = json!(
                    form.as_ref()
                        .map_or_else(Uuid::new_v4, |draft| draft.revision)
                );
            }
            let template = if options.form || form.is_some() {
                data["authenticity_token"] = json!(
                    page.token
                        .authenticity_token()
                        .map_err(|_| OperationError::Unavailable)?
                );
                data["draft"] = json!(form);
                data["error"] = json!(error);
                "profile/referrals/form.html"
            } else if self.id.is_some() {
                "profile/referrals/detail.html"
            } else {
                let section = if options.past {
                    Section::History
                } else {
                    Section::Waiting
                };
                let query = ListQuery {
                    section: Some(section),
                    after: options.after,
                };
                data["results"] = json!(store::list(&db, actor.account_id(), query).await?);
                data["health_url"] = json!(health_url);
                "profile/referrals/list.html"
            };
            let mut response = format::render()
                .view(page.view, template, data)
                .map_err(|_| OperationError::unavailable("referrals_render"))?
                .into_response();
            if error.is_some() {
                *response.status_mut() = StatusCode::UNPROCESSABLE_ENTITY;
            }
            record_scoped_access(
                &db,
                &actor,
                &page.request_id,
                AccessOutcome::Read,
                ReadScope::SelfReferrals,
            )
            .await?;
            Ok::<_, OperationError>(response)
        }
        .await;
        let error = match result {
            Ok(response) => match db.commit().await {
                Ok(()) => return response,
                Err(error) => error.into(),
            },
            Err(error) => db.rollback().await.err().map_or(error, Into::into),
        };
        Self::denied(page, Some(&actor), operation_error(error)).await
    }
}
