use crate::controllers::shell::{ShellView, ShellViewEngine};
use crate::{
    controllers::medications::{authentication_error, operation_error, rendering, unavailable},
    models::{entities::platform_admin, errors::OperationError, identity::browser, nhs_dmd},
};
use axum::{
    extract::{DefaultBodyLimit, Multipart},
    http::{StatusCode, header},
    response::IntoResponse,
};
use axum_csrf::CsrfToken;
use axum_session::Session;
use axum_session_sqlx::SessionPgPool;
use loco_rs::prelude::*;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde_json::json;

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/administration")
        .add(
            "/nhs-dmd",
            get(index).post(upload).layer(DefaultBodyLimit::max(
                nhs_dmd::storage::MAX_ARCHIVE_BYTES + 1024 * 1024,
            )),
        )
        .add("/nhs-dmd/progress", get(progress))
}

async fn authorize(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
) -> std::result::Result<(), Box<Response>> {
    let principal = browser::authenticate(&ctx.db, session, ctx.config.settings.as_ref())
        .await
        .map_err(|error| Box::new(authentication_error(error)))?;
    let admin = platform_admin::Entity::find()
        .filter(platform_admin::Column::AccountId.eq(principal.account_id()))
        .filter(platform_admin::Column::Status.eq("active"))
        .one(&ctx.db)
        .await
        .map_err(|_| Box::new(unavailable()))?;
    if admin.is_none() {
        return Err(Box::new(operation_error(OperationError::Forbidden)));
    }
    Ok(())
}

async fn progress(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
    ViewEngine(view): ViewEngine<TeraView>,
) -> Response {
    if let Err(response) = authorize(&ctx, &session).await {
        return *response;
    }
    let active = match nhs_dmd::active(&ctx).await {
        Ok(row) => row.as_ref().map(import_view),
        Err(error) => return operation_error(error),
    };
    match format::render().view(
        &view,
        "administration/service/nhs-dmd-progress.html",
        json!({"active":active}),
    ) {
        Ok(response) => ([(header::CACHE_CONTROL, "no-store")], response).into_response(),
        Err(_) => unavailable(),
    }
}

async fn index(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    ShellViewEngine(view): ShellViewEngine<ShellView>,
) -> Response {
    if let Err(response) = authorize(&ctx, &session).await {
        return *response;
    }
    render(&ctx, &token, &view, None).await
}

fn import_view(row: &crate::models::entities::nhs_dmd_import::Model) -> serde_json::Value {
    let status = match row.status {
        0 => "Queued",
        1 => "Extracting files",
        2 => "Counting records",
        3 => "Importing records",
        4 => "Completed",
        _ => "Failed",
    };
    let date = row.completed_at.unwrap_or(row.created_at);
    let age = match (chrono::Utc::now().date_naive() - date.date()).num_days() {
        ..=0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        days => format!("{days} days ago"),
    };
    json!({
        "id": row.id, "filename": row.uploaded_filename, "status": status,
        "date": date.format("%-d %b %Y").to_string(), "age": age,
        "started": row.created_at.format("%-d %b %Y, %H:%M UTC").to_string(),
        "finished": row.completed_at.map(|end| end.format("%-d %b %Y, %H:%M UTC").to_string()),
        "total": row.total_records, "processed": row.processed_records,
        "created": row.created_count, "updated": row.updated_count,
        "unchanged": row.unchanged_count, "skipped": row.skipped_count,
        "expired": row.skipped_expired_count, "missing": row.skipped_missing_name_count,
        "invalid": row.skipped_invalid_count, "error": row.error_message,
        "reference": row.trace_id, "log": row.log.as_deref().unwrap_or_default().lines().collect::<Vec<_>>(),
    })
}

async fn render(
    ctx: &AppContext,
    token: &CsrfToken,
    view: &ShellView,
    error: Option<&OperationError>,
) -> Response {
    let rows = match nhs_dmd::latest(ctx).await {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let Ok(authenticity) = token.authenticity_token() else {
        return unavailable();
    };
    let mut data = rendering::appearance_context();
    data["standalone_navigation"] = json!(true);
    data["title"] = json!("NHS dm+d catalogue");
    data["authenticity_token"] = json!(authenticity);
    data["error"] = json!(error.map(crate::controllers::medications::forms::message));
    let success = match rows.iter().find(|row| row.status == 4) {
        Some(row) => Some(import_view(row)),
        None if rows.len() == 20 => match nhs_dmd::last_success(ctx).await {
            Ok(row) => row.as_ref().map(import_view),
            Err(error) => return operation_error(error),
        },
        None => None,
    };
    data["success"] = json!(success);
    data["active"] = json!(rows.iter().find(|row| row.status < 4).map(import_view));
    data["imports"] = json!(
        rows.iter()
            .filter(|row| row.status >= 4)
            .map(import_view)
            .collect::<Vec<_>>()
    );
    match format::render().view(view, "administration/service/nhs-dmd.html", data) {
        Ok(response) => (
            error
                .map(crate::controllers::medications::forms::status)
                .unwrap_or(StatusCode::OK),
            token.clone(),
            [(header::CACHE_CONTROL, "no-store")],
            response,
        )
            .into_response(),
        Err(_) => unavailable(),
    }
}

async fn upload(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    ShellViewEngine(view): ShellViewEngine<ShellView>,
    mut multipart: Multipart,
) -> Response {
    if let Err(response) = authorize(&ctx, &session).await {
        return *response;
    }
    let mut authenticity = String::new();
    let mut archive = None;
    loop {
        let field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(_) => {
                return operation_error(OperationError::Validation {
                    details: json!({"error":"The upload could not be read."}),
                });
            }
        };
        match field.name() {
            Some("authenticity_token") => {
                authenticity = match field.text().await {
                    Ok(value) => value,
                    Err(_) => return operation_error(OperationError::Forbidden),
                }
            }
            Some("archive") => {
                let filename = field.file_name().unwrap_or("").to_owned();
                let bytes = match field.bytes().await {
                    Ok(value) => value.to_vec(),
                    Err(_) => {
                        return operation_error(OperationError::Validation {
                            details: json!({"error":"The archive could not be read."}),
                        });
                    }
                };
                archive = Some((filename, bytes));
            }
            _ => {}
        }
    }
    if token.verify(&authenticity).is_err() {
        return operation_error(OperationError::Forbidden);
    }
    if let Err(response) = authorize(&ctx, &session).await {
        return *response;
    }
    let result = match archive {
        Some((filename, bytes)) => nhs_dmd::upload(&ctx, &filename, bytes).await,
        None => Err(OperationError::Validation {
            details: json!({"error":"Choose a release archive."}),
        }),
    };
    match result {
        Ok(_) => (
            StatusCode::SEE_OTHER,
            [
                (header::LOCATION, "/administration/nhs-dmd"),
                (header::CACHE_CONTROL, "no-store"),
            ],
        )
            .into_response(),
        Err(error) => render(&ctx, &token, &view, Some(&error)).await,
    }
}
