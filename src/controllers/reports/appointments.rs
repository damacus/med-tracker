use super::*;
use crate::controllers::shell::{ReadQuery, ReadShellView, start_page};
use axum::{Json, extract::rejection::JsonRejection, http::Method};
use serde::Serialize;
use uuid::Uuid;

use crate::models::{
    care::{
        gp_appointments::{self, publication},
        weekly_recap,
    },
    ids::PersonId,
};

#[derive(Deserialize)]
pub(super) struct Choice {
    person_id: Option<i64>,
    draft_id: Option<Uuid>,
    new: Option<bool>,
    review_revision: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SaveRequest {
    authenticity_token: String,
    viewer_id: i64,
    person_id: i64,
    id: Uuid,
    revision: i64,
    content: gp_appointments::DraftContent,
}

const REVIEW_KEY: &str = "gp_appointment_review";

#[derive(Deserialize, Serialize)]
struct Review {
    id: Uuid,
    viewer: i64,
    person: i64,
    household: i64,
    draft: Uuid,
    revision: i64,
    fingerprint: String,
    language: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PublishForm {
    authenticity_token: String,
    review_id: Uuid,
    patient_review: Option<String>,
}

#[derive(Serialize)]
struct Saved {
    revision: i64,
}

fn private(response: Response) -> Response {
    let mut response = no_store(response);
    response.headers_mut().insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    response
}

impl ReadQuery for Choice {
    const GET_LOOKUP: access::MembershipLookup = access::MembershipLookup::BrowserRead;
}

pub(super) async fn index(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    (headers, request, method): (HeaderMap, Option<Extension<LocoRequestId>>, Method),
    token: CsrfToken,
    ReadShellView {
        mut view,
        filters: choice,
        deferred,
        ..
    }: ReadShellView<Choice>,
) -> Response {
    let page = match start_page(&ctx, &session, &slug, request_id(request)).await {
        Ok(page) => page,
        Err(response) => return private(*response),
    };
    let result = async {
        let principal = &page.principal;
        let tenant = &page.tenant;
        if let Some(viewer) = headers.get("x-medtracker-draft-viewer")
            && viewer
                .to_str()
                .ok()
                .and_then(|value| value.parse::<i64>().ok())
                != Some(principal.account_id())
        {
            return Err(OperationError::Forbidden);
        }
        let language = report_pdf::locale(
            headers
                .get(header::ACCEPT_LANGUAGE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("en"),
        );
        let mut data = appearance_context();
        data["title"] = json!("Prepare for a GP appointment");
        data["lang"] = json!(language);
        data["slug"] = json!(slug);
        data["authenticity_token"] = json!(
            token
                .authenticity_token()
                .map_err(|_| OperationError::Unavailable)?
        );
        data["viewer_id"] = json!(principal.account_id());
        let mut template = "reports/gp_appointment.html";
        let mut review = None;
        let identity = if let Some(person_id) = choice.person_id {
            let person = plan_read::subject(tenant, person_id).await?;
            let zone = weekly_recap::household_zone(tenant).await?;
            let now = Utc::now();
            let today = now.with_timezone(&zone).date_naive();
            let draft = gp_appointments::open(
                tenant,
                PersonId::from_database(person.id),
                choice.draft_id,
                choice.new == Some(true),
                today,
            )
            .await?;
            if let Some(revision) = choice.review_revision {
                if choice.draft_id.is_none() || revision <= 0 || revision != draft.revision {
                    return Err(OperationError::Conflict {
                        code: "stale_version".into(),
                        details: json!({}),
                    });
                }
                let brief = publication::prepare(
                    tenant,
                    &person,
                    draft.content.clone(),
                    today,
                    zone,
                    language,
                )
                .await?;
                if method == Method::GET {
                    let receipt = Review {
                        id: Uuid::new_v4(),
                        viewer: principal.account_id(),
                        person: person.id,
                        household: tenant.scope().household_id,
                        draft: draft.id,
                        revision,
                        fingerprint: brief.fingerprint()?,
                        language: language.to_owned(),
                    };
                    data["review_id"] = json!(receipt.id);
                    review = Some(receipt);
                }
                data["brief"] = json!(brief);
                data["title"] = json!("GP appointment preview");
                template = "reports/gp_appointment_preview.html";
            } else {
                data["other_appointments"] = json!(
                    gp_appointments::other_appointments(
                        tenant,
                        PersonId::from_database(person.id),
                        draft.id,
                        zone,
                    )
                    .await?
                );
            }
            data["person"] = json!({"id": person.id, "name": person.name});
            data["draft"] = json!(draft);
            plan_read::managed(
                &page,
                person.id,
                gp_appointments::current(tenant, person.id, &draft),
            )
            .await?
        } else {
            if choice.draft_id.is_some() || choice.review_revision.is_some() {
                return Err(OperationError::NotFound);
            }
            let (people, identity) =
                crate::models::care::people::browser::medication_chooser(&page).await?;
            data["people"] = json!(view_people(&people));
            identity
        };
        plan_read::finish(page, identity, deferred, &mut view, &slug, &token).await?;
        let response = format::render()
            .view(&view, template, data)
            .map_err(|_| OperationError::Unavailable)?;
        if let Some(review) = review {
            session.set(REVIEW_KEY, review);
        }
        Ok(response)
    }
    .await;
    private(match result {
        Ok(response) => (token, response).into_response(),
        Err(error) => operation_error(error),
    })
}

pub(super) async fn publish(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    input: std::result::Result<Form<PublishForm>, FormRejection>,
) -> Response {
    let Ok(Form(input)) = input else {
        return private(StatusCode::UNPROCESSABLE_ENTITY.into_response());
    };
    if token.verify(&input.authenticity_token).is_err() {
        return private(operation_error(OperationError::Forbidden));
    }
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let result = async {
        let receipt = session
            .get::<Review>(REVIEW_KEY)
            .filter(|review| {
                review.id == input.review_id
                    && review.viewer == principal.account_id()
                    && review.household == tenant.scope().household_id
            })
            .ok_or_else(publication::stale)?;
        let person = selection(&tenant, &receipt.person.to_string(), PersonAccess::Manage).await?;
        let subject = PersonId::from_database(person.id);
        let draft =
            publication::lock_draft(&tenant, subject, receipt.draft, receipt.revision).await?;
        let zone = weekly_recap::household_zone(&tenant).await?;
        let today = Utc::now().with_timezone(&zone).date_naive();
        let brief = publication::prepare(
            &tenant,
            &person,
            draft.content.clone(),
            today,
            zone,
            &receipt.language,
        )
        .await?;
        if brief.fingerprint()? != receipt.fingerprint {
            return Err(publication::stale());
        }
        publication::insert(
            &tenant,
            subject,
            &draft,
            receipt.id,
            brief,
            input.patient_review.as_deref() == Some("1"),
        )
        .await?;
        principal
            .revalidate_account_person(
                tenant.transaction(),
                PersonId::from_database(tenant.membership().person_id),
            )
            .await?;
        access::require_person_access(&tenant, person.id, PersonAccess::Manage).await?;
        tenant.commit().await?;
        Ok(Redirect::to(&format!(
            "/households/{slug}/reports/gp-appointment/published/{}/{}",
            person.id, receipt.id
        ))
        .into_response())
    }
    .await;
    private(result.unwrap_or_else(operation_error))
}

pub(super) async fn published(
    State(ctx): State<AppContext>,
    Path((slug, person_id, id)): Path<(String, i64, Uuid)>,
    session: Session<SessionPgPool>,
    (headers, request, method): (HeaderMap, Option<Extension<LocoRequestId>>, Method),
    ReadShellView { view, .. }: ReadShellView<plan_read::Empty>,
) -> Response {
    let page = match start_page(&ctx, &session, &slug, request_id(request)).await {
        Ok(page) => page,
        Err(response) => return private(*response),
    };
    let result = async {
        let principal = &page.principal;
        let tenant = &page.tenant;
        if let Some(viewer) = headers.get("x-medtracker-draft-viewer")
            && viewer
                .to_str()
                .ok()
                .and_then(|value| value.parse::<i64>().ok())
                != Some(principal.account_id())
        {
            return Err(OperationError::Forbidden);
        }
        let person = plan_read::subject(tenant, person_id).await?;
        let saved = publication::read(tenant, PersonId::from_database(person.id), id).await?;
        if method == Method::GET {
            report_data::record_download(
                tenant,
                "gp_appointment_brief.viewed",
                json!({"person_id":person.id,"brief_id":id}),
            )
            .await?;
        }
        let viewer = principal.account_id();
        plan_read::managed(
            &page,
            person.id,
            publication::visible(tenant, person.id, id),
        )
        .await?;
        page.tenant.commit().await?;
        let mut data = appearance_context();
        data["slug"] = json!(slug);
        data["viewer_id"] = json!(viewer);
        data["brief"] = json!(saved.brief);
        data["publication"] = json!(saved);
        data["labels"] = report_pdf::translations("en").map_err(|_| OperationError::Unavailable)?;
        format::render()
            .view(&view, "reports/gp_appointment_published.html", data)
            .map_err(|_| OperationError::Unavailable)
    }
    .await;
    private(match result {
        Ok(response) => response.into_response(),
        Err(error) => operation_error(error),
    })
}

pub(super) async fn save(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    input: std::result::Result<Json<SaveRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = input else {
        return private(StatusCode::UNPROCESSABLE_ENTITY.into_response());
    };
    if token.verify(&input.authenticity_token).is_err() {
        return private(operation_error(OperationError::Forbidden));
    }
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id(request)).await {
        Ok(value) => value,
        Err(error) => return private(authentication_error(error)),
    };
    let result = async {
        if input.viewer_id != principal.account_id() {
            return Err(OperationError::Forbidden);
        }
        let person = selection(&tenant, &input.person_id.to_string(), PersonAccess::Manage).await?;
        let revision = gp_appointments::save(
            &tenant,
            PersonId::from_database(person.id),
            gp_appointments::Draft {
                id: input.id,
                revision: input.revision,
                content: input.content,
            },
        )
        .await?;
        principal
            .revalidate_account_person(
                tenant.transaction(),
                PersonId::from_database(tenant.membership().person_id),
            )
            .await?;
        access::require_person_access(&tenant, person.id, PersonAccess::Manage).await?;
        tenant.commit().await?;
        Ok(Saved { revision })
    }
    .await;
    private(match result {
        Ok(saved) => Json(saved).into_response(),
        Err(error) => operation_error(error),
    })
}
