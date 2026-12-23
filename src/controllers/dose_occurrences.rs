use crate::controllers::shell::{ShellView as TeraView, ShellViewEngine as ViewEngine};
mod forms;
mod page;
mod rendering;

use super::medications::{self as browser, forms as browser_forms};
use crate::models::{
    access::TenantTransaction,
    care::{assignments, browser_query, dose_occurrences, people, report_pdf, treatments},
    errors::OperationError,
};
use crate::views::{dose_occurrences::BrowserDoseOccurrence, treatments::TreatmentSource};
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
use std::{collections::HashMap, result::Result};

#[derive(Clone, Copy)]
enum Kind {
    Schedule,
    Assignment,
}
impl Kind {
    fn parse(value: &str) -> Result<Self, OperationError> {
        match value {
            "schedules" => Ok(Self::Schedule),
            "assignments" => Ok(Self::Assignment),
            _ => Err(OperationError::NotFound),
        }
    }
    fn model(self) -> &'static str {
        match self {
            Self::Schedule => "schedule",
            Self::Assignment => "person_medication",
        }
    }
    async fn read(
        self,
        tenant: &TenantTransaction,
        id: &str,
    ) -> Result<TreatmentSource, OperationError> {
        match self {
            Self::Schedule => Ok(treatments::lifecycle::read(tenant, id).await?.0.data.source),
            Self::Assignment => Ok(assignments::read(tenant, id).await?.0.data.source),
        }
    }
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/households")
        .add(
            "/{slug}/people/{person}/treatments/{kind}/{id}/doses",
            get(index),
        )
        .add(
            "/{slug}/people/{person}/treatments/{kind}/{id}/doses/{action}",
            post(change),
        )
}

impl super::shell::ReadQuery for dose_occurrences::RangeQuery {
    const GET_LOOKUP: crate::models::access::MembershipLookup =
        crate::models::access::MembershipLookup::Standard;
}

async fn index(
    State(ctx): State<AppContext>,
    Path(path): Path<(String, String, String, String)>,
    session: Session<SessionPgPool>,
    (headers, request): (HeaderMap, Option<Extension<LocoRequestId>>),
    token: CsrfToken,
    super::shell::ReadShellView {
        mut view,
        filters: query,
        deferred,
        ..
    }: super::shell::ReadShellView<dose_occurrences::RangeQuery>,
) -> Response {
    page::Page::new(
        &ctx,
        &session,
        &token,
        &mut view,
        &path,
        browser::request_id(request),
        report_pdf::locale(
            headers
                .get(header::ACCEPT_LANGUAGE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("en"),
        ),
    )
    .index(query, deferred)
    .await
}

async fn change(
    State(ctx): State<AppContext>,
    Path((slug, person, kind, id, action)): Path<(String, String, String, String, String)>,
    session: Session<SessionPgPool>,
    (headers, request): (HeaderMap, Option<Extension<LocoRequestId>>),
    token: CsrfToken,
    ViewEngine(mut view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    let path = (slug, person, kind, id);
    page::Page::new(
        &ctx,
        &session,
        &token,
        &mut view,
        &path,
        browser::request_id(request),
        report_pdf::locale(
            headers
                .get(header::ACCEPT_LANGUAGE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("en"),
        ),
    )
    .change(&action, draft)
    .await
}
