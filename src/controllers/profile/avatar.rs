use super::super::medications::{authentication_error, operation_error, request_id, unavailable};
use crate::models::{errors::OperationError, profile::avatar};
use axum::{
    Extension,
    extract::Multipart,
    http::{StatusCode, header},
    response::IntoResponse,
};
use axum_csrf::CsrfToken;
use axum_session::Session;
use axum_session_sqlx::SessionPgPool;
use loco_rs::controller::middleware::request_id::LocoRequestId;
use loco_rs::prelude::*;

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/households")
        .add("/{slug}/people/{id}/avatar", get(show_person))
}

fn private(mut response: Response) -> Response {
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    response
}

async fn show_person(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
) -> Response {
    show_image(ctx, slug, session, request, id).await
}

async fn show_image(
    ctx: AppContext,
    slug: String,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    person: String,
) -> Response {
    let request_id = request_id(request);
    let (principal, tenant) = match crate::models::identity::browser::begin_episode_read(
        &ctx.db,
        &session,
        &slug,
        request_id,
        ctx.config.settings.as_ref(),
    )
    .await
    {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let photo = match avatar::browser_photo(&tenant, &principal, &slug, &person).await {
        Ok(value) => value,
        Err(error) => return private(operation_error(error)),
    };
    let scope = tenant.scope().clone();
    if tenant.commit().await.is_err() {
        return private(unavailable());
    }
    let storage = match avatar::Storage::configured(&ctx) {
        Ok(value) => value,
        Err(_) => return private(unavailable()),
    };
    let bytes = match storage.get(&photo.attachment().key).await {
        Ok(value) => value,
        Err(_) => return private(unavailable()),
    };
    let png = match avatar::for_display(bytes, &photo.attachment().content_type).await {
        Ok(value) => value,
        Err(_) => return private(unavailable()),
    };
    let tenant = match principal
        .begin_household_read(&ctx.db, &scope, ctx.config.settings.as_ref())
        .await
    {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    if let Err(error) = photo.recheck(&tenant, &principal, &slug).await {
        return private(operation_error(error));
    }
    if tenant.commit().await.is_err() {
        return private(unavailable());
    }
    private(
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, avatar::PNG_TYPE)],
            png,
        )
            .into_response(),
    )
}

pub(super) enum UploadError {
    Unsupported,
    TooLarge,
    Unreadable,
    Processing,
    Operation(OperationError),
}

impl From<axum::extract::multipart::MultipartError> for UploadError {
    fn from(error: axum::extract::multipart::MultipartError) -> Self {
        if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            Self::TooLarge
        } else {
            Self::Unreadable
        }
    }
}

pub(super) async fn uploaded(
    mut form: Multipart,
    token: &CsrfToken,
    verify_form: impl FnOnce(Option<uuid::Uuid>) -> std::result::Result<(), OperationError>,
) -> std::result::Result<avatar::Image, UploadError> {
    let mut authenticity_token = None;
    let mut avatar_form_token = None;
    let mut image = None;
    while let Some(field) = form.next_field().await? {
        match field.name() {
            Some("authenticity_token") if authenticity_token.is_none() => {
                authenticity_token = Some(field.text().await?);
            }
            Some("avatar_form_token") if avatar_form_token.is_none() => {
                avatar_form_token = Some(field.text().await?);
            }
            Some("avatar") if image.is_none() => {
                let content_type = field.content_type().unwrap_or_default().to_owned();
                let bytes = field.bytes().await?;
                image = Some((bytes, content_type));
            }
            _ => return Err(UploadError::Unreadable),
        }
    }
    token
        .verify(authenticity_token.as_deref().unwrap_or_default())
        .map_err(|_| UploadError::Operation(OperationError::Forbidden))?;
    verify_form(
        avatar_form_token
            .as_deref()
            .and_then(|value| uuid::Uuid::parse_str(value).ok()),
    )
    .map_err(UploadError::Operation)?;
    let (bytes, content_type) = image.ok_or(UploadError::Unreadable)?;
    if bytes.len() > avatar::MAX_UPLOAD {
        return Err(UploadError::TooLarge);
    }
    if !matches!(
        content_type.as_str(),
        "image/png" | "image/jpeg" | "image/webp"
    ) {
        return Err(UploadError::Unsupported);
    }
    avatar::for_upload(bytes, content_type)
        .await
        .map_err(|error| match error {
            OperationError::Validation { .. } => UploadError::Unreadable,
            OperationError::Unavailable => UploadError::Processing,
            other => UploadError::Operation(other),
        })
}
