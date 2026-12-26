use super::*;
use crate::models::{
    care::referrals::{self as store, ListQuery, Section, browser::Submission},
    profile::personal_history::{AccessOutcome, record_scoped_access},
};
use axum::{
    extract::rejection::{FormRejection, PathRejection},
    response::Redirect,
};
use sha2::{Digest, Sha256};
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
    household: Option<String>,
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
    HistoryView(view, health): HistoryView,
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
        household: health.as_deref(),
    };
    let response = Destination::run(&page, path, options, None).await;
    (token, response).into_response()
}

pub(in crate::controllers::profile::account_profile) async fn save(
    State(ctx): State<AppContext>,
    path: Result<Path<Destination>, PathRejection>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    (HistoryView(view, health), request, headers): (
        HistoryView,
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
        household: health.as_deref(),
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
        scope: ReadScope,
        response: Response,
    ) -> Response {
        match deny_history(&page.ctx.db, actor, &page.request_id, scope).await {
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
        let subject = PersonId::from_database(self.person_id);
        let write = form.is_some();
        let scope = || ReadScope::Referrals {
            subject: Some(subject),
            write,
        };
        let admission = if write {
            let principal = match browser::authenticate(
                &page.ctx.db,
                page.session,
                page.ctx.config.settings.as_ref(),
            )
            .await
            {
                Ok(value) => value,
                Err(error) => {
                    return Self::denied(page, None, scope(), authentication_error(error)).await;
                }
            };
            match principal.account_transaction(&page.ctx.db, true).await {
                Ok(db) => Ok((principal, db)),
                Err(error) => {
                    return Self::denied(
                        page,
                        Some(&HistoryActor::browser(&principal)),
                        scope(),
                        authentication_error(error),
                    )
                    .await;
                }
            }
        } else {
            browser::begin_account_read(
                &page.ctx.db,
                page.session,
                page.ctx.config.settings.as_ref(),
            )
            .await
        };
        let (principal, db) = match admission {
            Ok(value) => value,
            Err(error) => {
                return Self::denied(page, None, scope(), authentication_error(error)).await;
            }
        };
        let actor = HistoryActor::browser(&principal);
        let health_url = page
            .household
            .map(|slug| format!("/households/{slug}/people/{}/health", subject.get()));
        let result = async {
            let access = store::Access::begin(&db, &actor, Some(subject)).await?;
            let viewer = hex::encode(Sha256::digest(format!(
                "referral-view:{}:{}:{}",
                principal.provenance().reference,
                principal.account_id(),
                subject.get()
            )));
            let response = async {
                if options.check && form.is_none() {
                    if page
                        .headers
                        .get("x-referral-viewer")
                        .and_then(|value| value.to_str().ok())
                        != Some(viewer.as_str())
                    {
                        return Err(OperationError::NotFound);
                    }
                    return Ok(StatusCode::NO_CONTENT.into_response());
                }
                let locale = report_pdf::locale(
                    options
                        .locale
                        .as_deref()
                        .or_else(|| page.headers.get(header::ACCEPT_LANGUAGE)?.to_str().ok())
                        .unwrap_or("en"),
                );
                let base = format!("/profile/care-history/{}/referrals", subject.get());
                let household_query = options
                    .household
                    .as_deref()
                    .filter(|slug| write || page.household == Some(*slug))
                    .map(|slug| {
                        format!(
                            "&household={}",
                            url::form_urlencoded::byte_serialize(slug.as_bytes())
                                .collect::<String>()
                        )
                    })
                    .unwrap_or_default();
                let mut error = None;
                if let Some(draft) = &form {
                    if draft.viewer != viewer {
                        return Err(OperationError::NotFound);
                    }
                    if page.token.verify(&draft.authenticity_token).is_err() {
                        return Err(OperationError::Forbidden);
                    }
                    match draft.save(&db, &access, self.id).await {
                        Ok(id) => {
                            return Ok(Redirect::to(&format!(
                                "{base}/{id}?locale={locale}{household_query}"
                            ))
                            .into_response());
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
                data["person_name"] = json!(access.name(&db).await?);
                data["viewer"] = json!(viewer);
                data["household_query"] = json!(household_query);
                data["base"] = json!(base);
                data["past"] = json!(options.past);
                data["lang"] = json!(locale);
                data["title"] = labels["referrals"]["title"].clone();
                data["labels"] = labels;
                if let Some(id) = self.id {
                    let detail = store::read(&db, &access, id).await?;
                    data["revision"] = json!(detail.revision());
                    data["referral"] = json!(detail);
                } else if options.form || form.is_some() {
                    data["revision"] = json!(
                        form.as_ref()
                            .map_or_else(Uuid::new_v4, |draft| draft.revision)
                    );
                }
                data["health_url"] = json!(health_url);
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
                    data["results"] = json!(store::list(&db, &access, query).await?);
                    "profile/referrals/list.html"
                };
                let mut response = format::render()
                    .view(page.view, template, data)
                    .map_err(|_| OperationError::unavailable("referrals_render"))?
                    .into_response();
                if error.is_some() {
                    *response.status_mut() = StatusCode::UNPROCESSABLE_ENTITY;
                }
                Ok::<_, OperationError>(response)
            }
            .await?;
            let outcome = if !write {
                AccessOutcome::Read
            } else if response.status().is_redirection() {
                AccessOutcome::Write
            } else {
                AccessOutcome::Denied
            };
            record_scoped_access(&db, &actor, &page.request_id, outcome, scope()).await?;
            principal
                .revalidate_account_person(&db, access.recorder_person())
                .await?;
            if !write || response.status() == StatusCode::UNPROCESSABLE_ENTITY {
                page.view.check_history(&principal, &db).await?;
            }
            access.recheck(&db).await?;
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
        Self::denied(page, Some(&actor), scope(), operation_error(error)).await
    }
}
