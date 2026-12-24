use crate::controllers::shell::{PostShellView, ShellView as TeraView};
mod form;

use super::medications::{
    authentication_error, begin, forms, operation_error, rendering, request_id, stock_read,
    unavailable,
};
use crate::models::{
    access::TenantTransaction,
    care::{dosages, medications, stock_check::disclosure::Subjects},
    errors::OperationError,
};
use axum::{
    Extension,
    extract::Form as AxumForm,
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
};
use axum_csrf::CsrfToken;
use axum_session::Session;
use axum_session_sqlx::SessionPgPool;
use loco_rs::{controller::middleware::request_id::LocoRequestId, prelude::*};
use serde_json::{Value, json};
use std::collections::HashMap;

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/households/{slug}/medications/{medication}/dosage_options")
        .add("/", get(index).post(create))
        .add("/new", get(new))
        .add("/{id}/edit", get(edit))
        .add("/{id}", post(update))
        .add("/{id}/destroy", post(destroy))
}

struct Page<'a, View = TeraView> {
    ctx: &'a AppContext,
    session: &'a Session<SessionPgPool>,
    token: &'a CsrfToken,
    view: View,
    slug: &'a str,
    medication: &'a str,
    request_id: String,
}

impl Page<'_> {
    async fn open(
        mut self,
        id: Option<&str>,
        listing: bool,
        deferred: Option<super::shell::DeferredShell>,
    ) -> Response {
        let read = match stock_read::Read::start(
            self.ctx,
            self.session,
            self.slug,
            self.request_id.clone(),
            deferred,
        )
        .await
        {
            Ok(value) => value,
            Err(error) => return *error,
        };
        let (data, subjects) = match self.data(read.tenant(), id, listing).await {
            Ok(data) => data,
            Err(error) => return operation_error(error),
        };
        let tenant = match read
            .finish(&mut self.view, self.slug, self.token, subjects)
            .await
        {
            Ok(value) => value,
            Err(error) => return *error,
        };
        let response = self.render(data, listing, StatusCode::OK);
        if tenant.commit().await.is_err() {
            return unavailable();
        }
        response
    }

    async fn data(
        &self,
        tenant: &TenantTransaction,
        id: Option<&str>,
        listing: bool,
    ) -> std::result::Result<(Value, Subjects), OperationError> {
        if !dosages::can_manage(tenant).await? {
            return Err(OperationError::Forbidden);
        }
        let parent = medications::reading::form_medication(tenant, self.medication).await?;
        let mut subjects = Subjects::medication(parent.id);
        let base = format!(
            "/households/{}/medications/{}/dosage_options",
            self.slug, parent.id
        );
        let mut data = rendering::appearance_context();
        data["title"] = json!(if listing {
            "Dose Options"
        } else if id.is_some() {
            "Edit Dose Option"
        } else {
            "Add Dose Option"
        });
        data["slug"] = json!(self.slug);
        data["base"] = json!(base);
        data["medication_url"] = json!(format!(
            "/households/{}/medications/{}",
            self.slug, parent.id
        ));
        data["medication_name"] = json!(
            parent
                .friendly_name
                .as_ref()
                .filter(|name| !name.is_empty())
                .or(parent.name.as_ref())
        );
        data["error"] = Value::Null;
        data["errors"] = json!({});
        data["changed"] = json!(false);
        if listing {
            let options = dosages::for_medication(tenant, &parent.id.to_string()).await?;
            subjects = Subjects::for_options(parent.id, options.iter().map(|row| row.id));
            data["options"] = json!(options);
        } else {
            let (record, etag) = match id {
                Some(id) => {
                    let (body, etag) = dosages::read(tenant, id).await?;
                    if body.data.medication_id != parent.id {
                        return Err(OperationError::NotFound);
                    }
                    subjects = Subjects::for_options(parent.id, [body.data.id]);
                    (
                        serde_json::to_value(body.data).map_err(|_| OperationError::Unavailable)?,
                        etag,
                    )
                }
                None => (form::defaults(), String::new()),
            };
            data["action"] = json!(id.map_or_else(|| base.clone(), |id| format!("{base}/{id}")));
            data["latest_url"] = json!(id.map(|id| format!("{base}/{id}/edit")));
            data["draft"] = json!(form::draft(&record, &etag));
        }
        Ok((data, subjects))
    }

    fn render(&self, mut data: Value, listing: bool, status: StatusCode) -> Response {
        let Ok(token) = self.token.authenticity_token() else {
            return unavailable();
        };
        data["authenticity_token"] = json!(token);
        data["units"] = json!([
            "tablet", "capsule", "gummy", "mg", "ml", "g", "mcg", "IU", "spray", "drop", "sachet",
            "pad"
        ]);
        data["cycles"] = json!(["daily", "weekly", "monthly"]);
        if !listing {
            data["dose_fields"] =
                form::fields(&data["draft"], &data["errors"], &["amount", "description"]);
            data["timing_fields"] = form::fields(
                &data["draft"],
                &data["errors"],
                &[
                    "frequency",
                    "default_max_daily_doses",
                    "default_min_hours_between_doses",
                ],
            );
            data["stock_fields"] = form::fields(
                &data["draft"],
                &data["errors"],
                &["current_supply", "reorder_threshold"],
            );
        }
        let template = if listing {
            "dosage_options/index.html"
        } else {
            "dosage_options/form.html"
        };
        match format::render().view(&self.view, template, data) {
            Ok(mut response) => {
                *response.status_mut() = status;
                response.headers_mut().insert(
                    header::CACHE_CONTROL,
                    header::HeaderValue::from_static("no-store"),
                );
                (self.token.clone(), response).into_response()
            }
            Err(_) => unavailable(),
        }
    }
}

impl Page<'_, PostShellView> {
    async fn save(
        self,
        headers: &HeaderMap,
        id: Option<&str>,
        draft: HashMap<String, String>,
        deleting: bool,
    ) -> Response {
        if self
            .token
            .verify(forms::field(&draft, "authenticity_token"))
            .is_err()
        {
            return operation_error(OperationError::Forbidden);
        }
        let (principal, tenant) =
            match begin(self.ctx, self.session, self.slug, &self.request_id).await {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
        let result = async {
            let parent = medications::read_stock_snapshot(&tenant, self.medication).await?;
            if let Some(id) = id {
                let (body, current_etag) = dosages::read(&tenant, id).await?;
                if body.data.medication_id != parent.medication.id {
                    return Err(OperationError::NotFound);
                }
                if deleting {
                    return dosages::destroy(&tenant, id, Some(principal.provenance())).await;
                }
                if forms::field(&draft, "etag") != current_etag {
                    return Err(OperationError::Conflict {
                        code: "conflict".into(),
                        details: json!({}),
                    });
                }
                if !form::browser_hours_valid(&draft, Some(&body.data.default_min_hours_between_doses)) {
                    return Err(OperationError::Validation {
                        details: json!({"error":"Minimum hours between doses must be a whole number.","errors":{"default_min_hours_between_doses":["must be a whole number"]}}),
                    });
                }
                dosages::update(
                    &tenant,
                    id,
                    form::attributes(&draft, None),
                    Some(forms::field(&draft, "etag")),
                    Some(principal.provenance()),
                )
                .await?;
            } else {
                if !form::browser_hours_valid(&draft, None) {
                    return Err(OperationError::Validation {
                        details: json!({"error":"Minimum hours between doses must be a whole number.","errors":{"default_min_hours_between_doses":["must be a whole number"]}}),
                    });
                }
                dosages::create(
                    &tenant,
                    form::attributes(&draft, Some(parent.medication.id)),
                    Some(principal.provenance()),
                )
                .await?;
            }
            Ok(())
        }
        .await;
        match result {
            Ok(()) => {
                if tenant.commit().await.is_err() {
                    return unavailable();
                }
                if forms::field(&draft, "presentation") == "inline_options" {
                    return (
                        StatusCode::NO_CONTENT,
                        [
                            (header::CACHE_CONTROL, "no-store"),
                            (
                                header::HeaderName::from_static("x-medtracker-options-saved"),
                                "1",
                            ),
                        ],
                    )
                        .into_response();
                }
                (
                    StatusCode::SEE_OTHER,
                    [
                        (
                            header::LOCATION,
                            format!(
                                "/households/{}/medications/{}/dosage_options",
                                self.slug, self.medication
                            ),
                        ),
                        (header::CACHE_CONTROL, "no-store".into()),
                    ],
                )
                    .into_response()
            }
            Err(error) => {
                if tenant.rollback().await.is_err() {
                    return unavailable();
                }
                let view = match self
                    .view
                    .for_error(
                        self.ctx,
                        self.session,
                        self.slug,
                        &self.request_id,
                        headers,
                        self.token,
                    )
                    .await
                {
                    Ok(view) => view,
                    Err(response) => return *response,
                };
                let tenant = match principal
                    .begin_household_slug(
                        &self.ctx.db,
                        self.slug,
                        self.request_id.clone(),
                        self.ctx.config.settings.as_ref(),
                    )
                    .await
                {
                    Ok(value) => value,
                    Err(error) => return authentication_error(error),
                };
                let page = Page {
                    ctx: self.ctx,
                    session: self.session,
                    token: self.token,
                    view,
                    slug: self.slug,
                    medication: self.medication,
                    request_id: self.request_id,
                };
                let (mut data, _) = match page.data(&tenant, id, deleting).await {
                    Ok(value) => value,
                    Err(error) => return operation_error(error),
                };
                if !deleting {
                    data["draft"] = json!(draft);
                }
                data["error"] = json!(forms::message(&error));
                if let OperationError::Validation { details } = &error {
                    data["errors"] = details["errors"].clone();
                }
                data["changed"] = json!(matches!(error, OperationError::Conflict { .. }));
                let response = page.render(data, deleting, forms::status(&error));
                if tenant.commit().await.is_err() {
                    return unavailable();
                }
                response
            }
        }
    }
}

async fn index(
    State(ctx): State<AppContext>,
    Path((slug, medication)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    super::shell::ReadShellView { view, deferred, .. }: super::shell::ReadShellView<
        stock_read::NoFilters,
    >,
) -> Response {
    Page {
        ctx: &ctx,
        session: &session,
        token: &token,
        view,
        slug: &slug,
        medication: &medication,
        request_id: request_id(request),
    }
    .open(None, true, deferred)
    .await
}
async fn new(
    State(ctx): State<AppContext>,
    Path((slug, medication)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    super::shell::ReadShellView { view, deferred, .. }: super::shell::ReadShellView<
        stock_read::NoFilters,
    >,
) -> Response {
    Page {
        ctx: &ctx,
        session: &session,
        token: &token,
        view,
        slug: &slug,
        medication: &medication,
        request_id: request_id(request),
    }
    .open(None, false, deferred)
    .await
}
async fn edit(
    State(ctx): State<AppContext>,
    Path((slug, medication, id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    super::shell::ReadShellView { view, deferred, .. }: super::shell::ReadShellView<
        stock_read::NoFilters,
    >,
) -> Response {
    Page {
        ctx: &ctx,
        session: &session,
        token: &token,
        view,
        slug: &slug,
        medication: &medication,
        request_id: request_id(request),
    }
    .open(Some(&id), false, deferred)
    .await
}
async fn create(
    State(ctx): State<AppContext>,
    Path((slug, medication)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    (view, headers): (PostShellView, HeaderMap),
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    Page {
        ctx: &ctx,
        session: &session,
        token: &token,
        view,
        slug: &slug,
        medication: &medication,
        request_id: request_id(request),
    }
    .save(&headers, None, draft, false)
    .await
}
async fn update(
    State(ctx): State<AppContext>,
    Path((slug, medication, id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    (view, headers): (PostShellView, HeaderMap),
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    Page {
        ctx: &ctx,
        session: &session,
        token: &token,
        view,
        slug: &slug,
        medication: &medication,
        request_id: request_id(request),
    }
    .save(&headers, Some(&id), draft, false)
    .await
}
async fn destroy(
    State(ctx): State<AppContext>,
    Path((slug, medication, id)): Path<(String, String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    (view, headers): (PostShellView, HeaderMap),
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    Page {
        ctx: &ctx,
        session: &session,
        token: &token,
        view,
        slug: &slug,
        medication: &medication,
        request_id: request_id(request),
    }
    .save(&headers, Some(&id), draft, true)
    .await
}
