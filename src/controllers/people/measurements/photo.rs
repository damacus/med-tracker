use super::*;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

fn context(page: &Page, id: &str) -> DomainResult<Hmac<Sha256>, OperationError> {
    let mut mac = Hmac::<Sha256>::new_from_slice(page.principal().session_token().as_bytes())
        .map_err(|_| OperationError::Unavailable)?;
    mac.update(b"medtracker-blood-pressure-photo-v1\0");
    mac.update(&page.principal().account_id().to_be_bytes());
    mac.update(&page.tenant().scope().household_id.to_be_bytes());
    mac.update(&page.person.id.to_be_bytes());
    mac.update(id.as_bytes());
    Ok(mac)
}

pub(super) fn binding(page: &Page, id: &str) -> DomainResult<String, OperationError> {
    Ok(hex::encode(context(page, id)?.finalize().into_bytes()))
}

pub(super) fn verify(page: &Page, form: &Submission) -> DomainResult<(), OperationError> {
    if form.draft.kind != Kind::BloodPressure
        || !form.draft.standalone
        || !form.draft.etag.is_empty()
        || !matches!(form.action, Action::Create | Action::CreateAnother)
    {
        return Err(weight::invalid());
    }
    let mut signature = [0_u8; 32];
    hex::decode_to_slice(
        form.photo_binding.as_deref().unwrap_or_default(),
        &mut signature,
    )
    .map_err(|_| OperationError::Forbidden)?;
    context(page, &form.draft.id)?
        .verify_slice(&signature)
        .map_err(|_| OperationError::Forbidden)
}

pub(in crate::controllers::people) async fn show(
    State(ctx): State<AppContext>,
    Path((slug, person, id, version)): Path<(String, i64, Uuid, i64)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
) -> Response {
    let page = match shell::start_page(&ctx, &session, &slug, request_id(request)).await {
        Ok(page) => page,
        Err(response) => return *response,
    };
    let tenant = &page.tenant;
    let result = async {
        let row = store::read(tenant, id).await?;
        if row.person_id != person
            || row.version != version
            || row.kind != Kind::BloodPressure.as_str()
        {
            return Err(OperationError::NotFound);
        }
        let (_, jpeg) = store::photo::load(tenant, &[id])
            .await?
            .pop()
            .ok_or(OperationError::NotFound)?;
        crate::models::care::reports::record_download(
            tenant,
            "measurement_photo.viewed",
            json!({"person_id": person, "measurement_id": id}),
        )
        .await?;
        page.finish_query(store::photo::current(tenant, person, &[(id, version)])?)
            .await?;
        Ok::<_, OperationError>(jpeg)
    }
    .await;
    match result {
        Ok(jpeg) => {
            if page.tenant.commit().await.is_err() {
                return unavailable();
            }
            (
                [
                    (header::CONTENT_TYPE, "image/jpeg"),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                ],
                jpeg,
            )
                .into_response()
        }
        Err(error) => operation_error(error),
    }
}
