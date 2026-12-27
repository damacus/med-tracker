use super::*;
use crate::controllers::shell::{ShellView as TeraView, ShellViewEngine as ViewEngine};
use crate::models::{
    entities::person,
    ids::PersonId,
    profile::{avatar, builtin_avatar::BuiltInAvatar},
};
use axum::extract::{Multipart, multipart::MultipartRejection, rejection::FormRejection};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use uuid::Uuid;

pub(super) struct AvatarForm(Hmac<Sha256>);

pub(super) fn rejected(reason: &'static str) {
    tracing::warn!(
        event.name = "medtracker.profile.avatar.rejected",
        error.type = reason,
        "Profile avatar save rejected"
    );
}

pub(super) fn form(
    ctx: &AppContext,
    principal: &browser::BrowserPrincipal,
    person: PersonId,
) -> std::result::Result<AvatarForm, OperationError> {
    let layers = ctx
        .shared_store
        .get::<browser::BrowserLayers>()
        .ok_or(OperationError::Unavailable)?;
    let mut mac = Hmac::<Sha256>::new_from_slice(layers.identity_secret.as_bytes())
        .map_err(|_| OperationError::Unavailable)?;
    mac.update(b"medtracker-profile-avatar-v1\0");
    mac.update(&principal.account_id().to_be_bytes());
    mac.update(&person.get().to_be_bytes());
    mac.update(principal.provenance().reference.as_bytes());
    Ok(AvatarForm(mac))
}

impl AvatarForm {
    pub(super) fn token(self) -> Uuid {
        let mut bytes = [0; 16];
        bytes.copy_from_slice(&self.0.finalize().into_bytes()[..16]);
        Uuid::from_bytes(bytes)
    }

    pub(super) fn verify(self, token: Option<Uuid>) -> std::result::Result<(), OperationError> {
        let Some(token) = token else {
            rejected("missing_or_invalid_form");
            return Err(OperationError::Forbidden);
        };
        self.0.verify_truncated_left(token.as_bytes()).map_err(|_| {
            rejected("form_mismatch");
            OperationError::Forbidden
        })
    }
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

pub(super) async fn show(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
) -> Response {
    let (principal, transaction) =
        match browser::begin_account_read(&ctx.db, &session, ctx.config.settings.as_ref()).await {
            Ok(value) => value,
            Err(error) => return private(authentication_error(error)),
        };
    let account_id = AccountId::from_database(principal.account_id());
    let attachment = match displayed_attachment(&transaction, account_id).await {
        Ok(Some(value)) => value,
        Ok(None) => return private(operation_error(OperationError::NotFound)),
        Err(error) => return private(operation_error(error)),
    };
    if let Err(error) = transaction.commit().await {
        return private(operation_error(error.into()));
    }
    let storage = match avatar::Storage::configured(&ctx) {
        Ok(value) => value,
        Err(error) => return private(operation_error(error)),
    };
    let bytes = match storage.get(&attachment.key).await {
        Ok(value) => value,
        Err(error) => return private(operation_error(error)),
    };
    let png = match avatar::for_display(bytes, &attachment.content_type).await {
        Ok(value) => value,
        Err(error) => return private(operation_error(error)),
    };
    let transaction = match principal.account_transaction(&ctx.db, false).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    match displayed_attachment(&transaction, account_id).await {
        Ok(Some(current)) if current.key == attachment.key => {}
        Ok(_) => return private(operation_error(OperationError::NotFound)),
        Err(error) => return private(operation_error(error)),
    }
    if let Err(error) = transaction.commit().await {
        return private(operation_error(error.into()));
    }
    private(([(header::CONTENT_TYPE, avatar::PNG_TYPE)], png).into_response())
}

async fn displayed_attachment(
    transaction: &DatabaseTransaction,
    account_id: AccountId,
) -> std::result::Result<Option<avatar::Attachment>, OperationError> {
    let person = access::person_queries::account_person(Actor {
        account_id: account_id.get(),
    })
    .one(transaction)
    .await?
    .ok_or(OperationError::Unauthenticated)?;
    if !avatar_choice::Source::from_code(person.avatar_source).shows_photo() {
        return Ok(None);
    }
    avatar::account_attachment(transaction, account_id).await
}

async fn lock_person(
    transaction: &DatabaseTransaction,
    principal: &browser::BrowserPrincipal,
    expected: PersonId,
) -> std::result::Result<person::Model, OperationError> {
    let person = avatar_choice::lock_self(
        transaction,
        AccountId::from_database(principal.account_id()),
    )
    .await?;
    if person.id != expected.get() {
        return Err(OperationError::Forbidden);
    }
    principal
        .revalidate_account_person(transaction, expected)
        .await?;
    Ok(person)
}

async fn write_choice(
    transaction: &DatabaseTransaction,
    principal: &browser::BrowserPrincipal,
    person: person::Model,
    request_id: &str,
    choice: avatar_choice::Choice,
) -> std::result::Result<(), OperationError> {
    let person_id = PersonId::from_database(person.id);
    avatar_choice::write_self(
        transaction,
        AccountId::from_database(principal.account_id()),
        person,
        choice,
        request_id,
        principal.provenance(),
    )
    .await?;
    principal
        .revalidate_account_person(transaction, person_id)
        .await
}

pub(super) async fn choose_self(
    transaction: &DatabaseTransaction,
    principal: &browser::BrowserPrincipal,
    expected: PersonId,
    request_id: &str,
    choice: avatar_choice::Choice,
) -> std::result::Result<(), OperationError> {
    let person = lock_person(transaction, principal, expected).await?;
    write_choice(transaction, principal, person, request_id, choice).await
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ChoiceSource {
    BuiltIn,
    Photo,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ChoiceForm {
    authenticity_token: String,
    avatar_form_token: Option<Uuid>,
    source: ChoiceSource,
    key: Option<String>,
}

pub(super) async fn save_choice(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
    headers: HeaderMap,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    (Query(query), request): (Query<ProfileQuery>, Option<Extension<LocoRequestId>>),
    form: std::result::Result<Form<ChoiceForm>, FormRejection>,
) -> Response {
    let page = AccountPage {
        ctx: &ctx,
        session: &session,
        headers: &headers,
        token: &token,
        view: &view,
        request_id: request_id(request),
        household: query.household.as_deref(),
    };
    let Ok(Form(form)) = form else {
        return failure(&page, "invalid_choice", StatusCode::UNPROCESSABLE_ENTITY).await;
    };
    if token.verify(&form.authenticity_token).is_err() {
        rejected("csrf");
        return private(operation_error(OperationError::Forbidden));
    }
    let choice = match (form.source, form.key.as_deref()) {
        (ChoiceSource::BuiltIn, Some(key)) => {
            BuiltInAvatar::parse(key).map(avatar_choice::Choice::BuiltIn)
        }
        (ChoiceSource::Photo, None) => Some(avatar_choice::Choice::Photo),
        _ => None,
    };
    let Some(choice) = choice else {
        return failure(&page, "invalid_choice", StatusCode::UNPROCESSABLE_ENTITY).await;
    };
    let retry = match &choice {
        avatar_choice::Choice::BuiltIn(avatar) => {
            form.avatar_form_token.map(|token| (token, *avatar))
        }
        _ => None,
    };
    let (principal, transaction, person_id) = match begin_with_person(&ctx, &session, true).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let result = match self::form(&ctx, &principal, person_id)
        .and_then(|binding| binding.verify(form.avatar_form_token))
    {
        Ok(()) => {
            choose_self(
                &transaction,
                &principal,
                person_id,
                &page.request_id,
                choice,
            )
            .await
        }
        Err(error) => Err(error),
    };
    if let Err(error) = result {
        if let Err(rollback) = transaction.rollback().await {
            return private(operation_error(rollback.into()));
        }
        return match error {
            OperationError::Validation { .. } => {
                failure(&page, "invalid_choice", StatusCode::UNPROCESSABLE_ENTITY).await
            }
            OperationError::Unavailable => {
                failure_with_retry(
                    &page,
                    "storage_unavailable",
                    StatusCode::SERVICE_UNAVAILABLE,
                    "avatar",
                    retry,
                )
                .await
            }
            error => private(operation_error(error)),
        };
    }
    match transaction.commit().await {
        Ok(()) => {
            session.set("profile_avatar_saved", form.avatar_form_token);
            private(redirect(page.household, "profile"))
        }
        Err(error) => {
            let _ = OperationError::from(error);
            failure(&page, "save_uncertain", StatusCode::SERVICE_UNAVAILABLE).await
        }
    }
}

async fn failure(page: &AccountPage<'_>, key: &str, status: StatusCode) -> Response {
    failure_with_retry(page, key, status, "avatar", None).await
}

async fn failure_with_retry(
    page: &AccountPage<'_>,
    key: &str,
    status: StatusCode,
    setting: &str,
    retry: Option<(Uuid, BuiltInAvatar)>,
) -> Response {
    let mut response = page
        .render_with_avatar_retry(
            Some(HashMap::from([
                ("setting".into(), setting.into()),
                ("avatar_error".into(), key.into()),
            ])),
            retry,
        )
        .await;
    if response.status() == StatusCode::UNPROCESSABLE_ENTITY {
        *response.status_mut() = status;
    }
    private(response)
}

async fn upload_failure(page: &AccountPage<'_>, key: &str, status: StatusCode) -> Response {
    failure_with_retry(page, key, status, "avatar_upload", None).await
}

pub(super) async fn upload(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
    headers: HeaderMap,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    (Query(query), request): (Query<ProfileQuery>, Option<Extension<LocoRequestId>>),
    form: std::result::Result<Multipart, MultipartRejection>,
) -> Response {
    let page = AccountPage {
        ctx: &ctx,
        session: &session,
        headers: &headers,
        token: &token,
        view: &view,
        request_id: request_id(request),
        household: query.household.as_deref(),
    };
    let (principal, transaction, person_id) = match begin_with_person(&ctx, &session, false).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let binding = match self::form(&ctx, &principal, person_id) {
        Ok(binding) => binding,
        Err(error) => return private(operation_error(error)),
    };
    if let Err(error) = principal
        .revalidate_account_person(&transaction, person_id)
        .await
    {
        return private(operation_error(error));
    }
    if let Err(error) = transaction.commit().await {
        return private(operation_error(error.into()));
    }
    use super::super::avatar::UploadError;
    let image = match form {
        Ok(form) => {
            super::super::avatar::uploaded(form, &token, |token| binding.verify(token)).await
        }
        Err(_) => Err(UploadError::Unreadable),
    };
    let image = match image {
        Ok(value) => value,
        Err(error) => {
            let key = match error {
                UploadError::Unsupported => "unsupported",
                UploadError::TooLarge => "too_large",
                UploadError::Unreadable => "unreadable",
                UploadError::Processing => {
                    return upload_failure(
                        &page,
                        "processing_unavailable",
                        StatusCode::SERVICE_UNAVAILABLE,
                    )
                    .await;
                }
                UploadError::Operation(error) => return private(operation_error(error)),
            };
            return upload_failure(&page, key, StatusCode::UNPROCESSABLE_ENTITY).await;
        }
    };
    let storage = match avatar::Storage::configured(&ctx) {
        Ok(value) => value,
        Err(_) => {
            return upload_failure(&page, "photo_unavailable", StatusCode::SERVICE_UNAVAILABLE)
                .await;
        }
    };
    let account_id = AccountId::from_database(principal.account_id());
    let key = format!(
        "avatars/accounts/{account_id}/{}",
        uuid::Uuid::new_v4().simple()
    );
    if storage.put(&key, &image).await.is_err() {
        avatar::discard_upload(&ctx, &storage, &key).await;
        return upload_failure(&page, "photo_unavailable", StatusCode::SERVICE_UNAVAILABLE).await;
    }
    let transaction = match principal.account_transaction(&ctx.db, true).await {
        Ok(value) => value,
        Err(error) => {
            avatar::discard_upload(&ctx, &storage, &key).await;
            return private(authentication_error(error));
        }
    };
    let updated = async {
        let person = lock_person(&transaction, &principal, person_id).await?;
        avatar::replace_account(
            &transaction,
            account_id,
            &page.request_id,
            key.clone(),
            &image,
            storage.bucket(),
            avatar::UploadOrigin::Profile,
        )
        .await?;
        write_choice(
            &transaction,
            &principal,
            person,
            &page.request_id,
            avatar_choice::Choice::Photo,
        )
        .await
    }
    .await;
    match updated {
        Ok(_) => match transaction.commit().await {
            Ok(()) => private(redirect(page.household, "profile")),
            Err(_) => {
                avatar::discard_upload(&ctx, &storage, &key).await;
                upload_failure(&page, "photo_uncertain", StatusCode::SERVICE_UNAVAILABLE).await
            }
        },
        Err(error) => {
            if let Err(rollback) = transaction.rollback().await {
                avatar::discard_upload(&ctx, &storage, &key).await;
                return private(operation_error(rollback.into()));
            }
            avatar::discard_upload(&ctx, &storage, &key).await;
            private(operation_error(error))
        }
    }
}

pub(super) async fn remove(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    request: Option<Extension<LocoRequestId>>,
    Query(query): Query<ProfileQuery>,
    Form(fields): Form<HashMap<String, String>>,
) -> Response {
    if token
        .verify(fields.get("authenticity_token").map_or("", String::as_str))
        .is_err()
    {
        return private(operation_error(OperationError::Forbidden));
    }
    let (principal, transaction, person_id) = match begin_with_person(&ctx, &session, true).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let storage = match avatar::Storage::configured(&ctx) {
        Ok(value) => value,
        Err(error) => return private(operation_error(error)),
    };
    let request_id = request_id(request);
    let updated = async {
        let form_token = fields
            .get("avatar_form_token")
            .and_then(|token| Uuid::parse_str(token).ok());
        form(&ctx, &principal, person_id)?.verify(form_token)?;
        let person = lock_person(&transaction, &principal, person_id).await?;
        avatar::remove_account(
            &transaction,
            AccountId::from_database(principal.account_id()),
            &request_id,
            storage.bucket(),
        )
        .await?;
        write_choice(
            &transaction,
            &principal,
            person,
            &request_id,
            avatar_choice::Choice::PhotoRemoved,
        )
        .await
    }
    .await;
    match updated {
        Ok(_) => match transaction.commit().await {
            Ok(()) => private(redirect(query.household.as_deref(), "profile")),
            Err(error) => private(operation_error(error.into())),
        },
        Err(error) => private(operation_error(error)),
    }
}
