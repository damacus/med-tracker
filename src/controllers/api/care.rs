mod administration;
mod ai_suggestions;
mod assignments;
mod audit;
pub(in crate::controllers) use audit::record_browser_measurement_trends;
pub(super) mod avatar;
mod conditions;
mod data_exports;
mod dosages;
mod dose_history;
mod dose_occurrences;
mod dose_slots;
mod health_events;
mod input;
mod invitations;
mod locations;
mod me;
mod measurements;
mod medication_crud;
mod medication_lookup;
mod medication_reads;
mod native_device_tokens;
mod notification_preferences;
mod orders;
mod pause_periods;
mod people;
mod portable_imports;
mod profile;
mod projection;
mod push_subscriptions;
mod removals;
mod reports;
mod response;
mod review_prompts;
mod schedule_lifecycle;
mod sharing;
mod stock_allocations;
mod sync;
mod treatments;
mod ui_capabilities;

use crate::models::{
    access::TenantTransaction,
    care::{doses, medications},
    entities::{medication_take, security_audit_event},
    errors::OperationError,
    identity::{
        credentials::{CredentialMethod, CredentialProvenance},
        resource::{self, AuthenticationError, ValidatedPrincipal},
    },
};
use crate::views::medication_takes::MedicationTakeResponse;
use axum::{
    Extension, Json as AxumJson,
    extract::rejection::JsonRejection,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use chrono::Utc;
use loco_rs::controller::middleware::request_id::LocoRequestId;
use loco_rs::prelude::*;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseTransaction, EntityTrait, QueryFilter, Set,
    TransactionTrait,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub(super) struct ApiPath<T>(pub T);

impl<T, S> axum::extract::FromRequestParts<S> for ApiPath<T>
where
    T: serde::de::DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &S,
    ) -> std::result::Result<Self, Self::Rejection> {
        match Path::<T>::from_request_parts(parts, state).await {
            Ok(Path(value)) => Ok(Self(value)),
            Err(_) => Err(response::error(
                response::Failure::bad_request("Invalid path parameter"),
                &path_rejection_request_id(parts),
            )),
        }
    }
}

fn path_rejection_request_id(parts: &axum::http::request::Parts) -> String {
    parts.extensions.get::<LocoRequestId>().map_or_else(
        || uuid::Uuid::new_v4().to_string(),
        |id| id.get().to_owned(),
    )
}

#[derive(Clone)]
pub struct AgeValidationClock {
    instant: chrono::DateTime<Utc>,
    zone: chrono_tz::Tz,
}

impl AgeValidationClock {
    pub fn fixed(instant: chrono::DateTime<Utc>, zone: chrono_tz::Tz) -> Self {
        Self { instant, zone }
    }

    pub fn today(&self) -> chrono::NaiveDate {
        self.instant.with_timezone(&self.zone).date_naive()
    }
}

fn age_reference_date(ctx: &AppContext) -> chrono::NaiveDate {
    ctx.shared_store
        .get::<AgeValidationClock>()
        .unwrap_or_else(|| {
            AgeValidationClock::fixed(Utc::now(), doses::app_zone(ctx.config.settings.as_ref()))
        })
        .today()
}

pub fn invitation_routes() -> Routes {
    Routes::new()
        .prefix("/api/v1")
        .add("/invitations/accept", post(invitations::accept))
        .add(
            "/invitations/dependent-sharing/accept",
            post(invitations::accept).layer(Extension(invitations::DependentSharing)),
        )
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/v1/households")
        .add(
            "/{household_id}/me",
            get(me::show).layer(axum::middleware::map_response(|response| async {
                profile::no_store(response)
            })),
        )
        .add(
            "/{household_id}/ui_capabilities",
            get(ui_capabilities::show).layer(axum::middleware::map_response(|response| async {
                profile::no_store(response)
            })),
        )
        .add(
            "/{household_id}/medication_lookup",
            get(medication_lookup::show),
        )
        .add(
            "/{household_id}/profile/avatar",
            get(avatar::show)
                .put(avatar::upload)
                .delete(avatar::remove)
                .layer(axum::extract::DefaultBodyLimit::max(6 * 1024 * 1024))
                .layer(axum::middleware::map_response(|response| async {
                    avatar::no_store(response)
                })),
        )
        .add(
            "/{household_id}/measurements",
            get(measurements::index).post(measurements::create),
        )
        .add(
            "/{household_id}/measurements/{id}",
            get(measurements::show)
                .patch(measurements::update)
                .delete(measurements::delete),
        )
        .add(
            "/{household_id}/measurement_trends",
            get(measurements::trends).layer(axum::middleware::map_response(|response| async {
                profile::no_store(response)
            })),
        )
        .add(
            "/{household_id}/health_events",
            get(health_events::index).post(health_events::create),
        )
        .add(
            "/{household_id}/health_events/{id}",
            get(health_events::show)
                .patch(health_events::update)
                .put(health_events::update)
                .delete(health_events::delete),
        )
        .add(
            "/{household_id}/health_events/{id}/close",
            post(health_events::close),
        )
        .add(
            "/{household_id}/health_events/{id}/entries",
            get(health_events::entries_index).post(health_events::entries_create),
        )
        .add(
            "/{household_id}/health_events/{id}/entries/{entry_id}",
            patch(health_events::entries_update).delete(health_events::entries_delete),
        )
        .add(
            "/{household_id}/health_events/{id}/dose_links",
            post(health_events::dose_links_create),
        )
        .add(
            "/{household_id}/health_events/{id}/dose_links/{link_id}",
            delete(health_events::dose_links_delete),
        )
        .add(
            "/{household_id}/health_events/{id}/conditions",
            post(health_events::conditions_create),
        )
        .add(
            "/{household_id}/health_events/{id}/conditions/{condition_id}",
            delete(health_events::conditions_delete),
        )
        .add(
            "/{household_id}/health_events/{id}/relations",
            post(health_events::relations_create),
        )
        .add(
            "/{household_id}/health_events/{id}/relations/{related_id}",
            delete(health_events::relations_delete),
        )
        .add(
            "/{household_id}/health_events/{id}/ai_summary",
            get(health_events::ai_summary_show).post(health_events::ai_summary_create),
        )
        .add(
            "/{household_id}/conditions",
            get(conditions::index).post(conditions::create),
        )
        .add(
            "/{household_id}/conditions/{id}",
            get(conditions::show)
                .patch(conditions::update)
                .put(conditions::update)
                .delete(conditions::delete),
        )
        .add(
            "/{household_id}/medication_review_prompts",
            get(review_prompts::index),
        )
        .add(
            "/{household_id}/medication_review_prompts/{id}",
            get(review_prompts::show)
                .patch(review_prompts::update)
                .put(review_prompts::update),
        )
        .add(
            "/{household_id}/medication_review_prompts/{id}/lease",
            post(review_prompts::acquire).delete(review_prompts::release),
        )
        .add(
            "/{household_id}/medication_review_prompts/{id}/lease/renew",
            post(review_prompts::renew),
        )
        .add(
            "/{household_id}/profile",
            get(profile::show)
                .patch(profile::update)
                .put(profile::update)
                .layer(axum::middleware::map_response(|response| async {
                    profile::no_store(response)
                })),
        )
        .add(
            "/{household_id}/notification_preference",
            get(notification_preferences::show)
                .patch(notification_preferences::update)
                .put(notification_preferences::update),
        )
        .add(
            "/{household_id}/data_exports/{mode}",
            get(data_exports::show).post(data_exports::submit_mode),
        )
        .add(
            "/{household_id}/portable_export",
            post(data_exports::portable_export),
        )
        .add(
            "/{household_id}/portable_export/{job_id}",
            get(data_exports::status),
        )
        .add(
            "/{household_id}/portable_export/{job_id}/download",
            get(data_exports::download),
        )
        .add(
            "/{household_id}/ai_medication_suggestions",
            post(ai_suggestions::create),
        )
        .add(
            "/{household_id}/portable_imports",
            post(portable_imports::apply)
                .layer(axum::extract::DefaultBodyLimit::max(24 * 1024 * 1024)),
        )
        .add(
            "/{household_id}/portable_imports/dry_run",
            post(portable_imports::dry_run)
                .layer(axum::extract::DefaultBodyLimit::max(24 * 1024 * 1024)),
        )
        .add(
            "/{household_id}/mobile_snapshot",
            get(data_exports::mobile_snapshot),
        )
        .add("/{household_id}/sync/snapshot", get(sync::snapshot))
        .add("/{household_id}/sync/changes", get(sync::changes))
        .add("/{household_id}/sync/batches", post(sync::create))
        .add(
            "/{household_id}/reports/health_history",
            get(reports::health_json),
        )
        .add(
            "/{household_id}/reports/health_history.pdf",
            get(reports::health_pdf),
        )
        .add(
            "/{household_id}/reports/medication_reviews",
            get(reports::reviews_json),
        )
        .add(
            "/{household_id}/reports/medication_reviews.pdf",
            get(reports::reviews_pdf),
        )
        .add(
            "/{household_id}/schedules/{id}/dose_occurrences",
            get(dose_occurrences::list_schedule),
        )
        .add(
            "/{household_id}/schedules/{id}/dose_occurrences/not_taken",
            post(dose_occurrences::not_taken_schedule),
        )
        .add(
            "/{household_id}/schedules/{id}/dose_occurrences/reopen",
            patch(dose_occurrences::reopen_schedule),
        )
        .add(
            "/{household_id}/schedules/{id}/dose_occurrences/take",
            post(dose_occurrences::take_schedule),
        )
        .add(
            "/{household_id}/person_medications/{id}/dose_occurrences",
            get(dose_occurrences::list_assignment),
        )
        .add(
            "/{household_id}/person_medications/{id}/dose_occurrences/not_taken",
            post(dose_occurrences::not_taken_assignment),
        )
        .add(
            "/{household_id}/person_medications/{id}/dose_occurrences/reopen",
            patch(dose_occurrences::reopen_assignment),
        )
        .add(
            "/{household_id}/person_medications/{id}/dose_occurrences/take",
            post(dose_occurrences::take_assignment),
        )
        .add(
            "/{household_id}/schedules/{id}/pause",
            patch(pause_periods::legacy::pause_schedule),
        )
        .add(
            "/{household_id}/schedules/{id}/resume",
            patch(pause_periods::legacy::resume_schedule),
        )
        .add(
            "/{household_id}/person_medications/{id}/pause",
            patch(pause_periods::legacy::pause_assignment),
        )
        .add(
            "/{household_id}/person_medications/{id}/resume",
            patch(pause_periods::legacy::resume_assignment),
        )
        .add(
            "/{household_id}/person_medications/{id}/reorder",
            patch(pause_periods::legacy::reorder_assignment),
        )
        .add(
            "/{household_id}/medication_pause_periods",
            get(pause_periods::index).post(pause_periods::create),
        )
        .add(
            "/{household_id}/medication_pause_periods/{id}/resume",
            post(pause_periods::resume),
        )
        .add(
            "/{household_id}/person_medications",
            get(assignments::index).post(assignments::create),
        )
        .add(
            "/{household_id}/person_medications/{id}",
            get(assignments::show)
                .patch(assignments::update)
                .put(assignments::update),
        )
        .add(
            "/{household_id}/push_subscription",
            post(push_subscriptions::create).delete(push_subscriptions::destroy),
        )
        .add(
            "/{household_id}/native_device_tokens",
            post(native_device_tokens::create),
        )
        .add(
            "/{household_id}/native_device_tokens/{id}",
            delete(native_device_tokens::destroy),
        )
        .add(
            "/{household_id}/schedules",
            get(schedule_lifecycle::index).post(treatments::create),
        )
        .add("/{household_id}/shared_schedules", get(sharing::index))
        .add(
            "/{household_id}/shared_schedules/{id}/medicine",
            patch(sharing::medicine),
        )
        .add(
            "/{household_id}/shared_schedules/{id}/stock_binding",
            post(sharing::bind),
        )
        .add(
            "/{household_id}/schedules/{id}",
            get(schedule_lifecycle::show)
                .patch(schedule_lifecycle::update)
                .put(schedule_lifecycle::update),
        )
        .add(
            "/{household_id}/dosage_options",
            get(dosages::index).post(dosages::create),
        )
        .add(
            "/{household_id}/dosage_options/{id}",
            get(dosages::show).patch(dosages::patch).put(dosages::put),
        )
        .add(
            "/{household_id}/admin/app_tokens",
            get(administration::app_tokens_index).post(administration::app_tokens_create),
        )
        .add(
            "/{household_id}/admin/app_tokens/{id}",
            delete(administration::app_tokens_destroy),
        )
        .add(
            "/{household_id}/admin/audit_logs",
            get(administration::audit_logs_index),
        )
        .add(
            "/{household_id}/admin/invitations",
            get(invitations::index).post(invitations::create),
        )
        .add(
            "/{household_id}/admin/dependent_sharing_invitations",
            post(invitations::create).layer(Extension(invitations::DependentSharing)),
        )
        .add(
            "/{household_id}/admin/invitations/{id}",
            delete(invitations::destroy),
        )
        .add(
            "/{household_id}/admin/invitations/{id}/resend",
            post(invitations::resend),
        )
        .add(
            "/{household_id}/admin/settings",
            get(administration::settings_show)
                .patch(administration::settings_update)
                .put(administration::settings_update),
        )
        .add(
            "/{household_id}/admin/memberships",
            get(administration::memberships_index),
        )
        .add(
            "/{household_id}/admin/memberships/{id}",
            patch(administration::memberships_update)
                .put(administration::memberships_update)
                .delete(administration::memberships_destroy),
        )
        .add(
            "/{household_id}/admin/person_access_grants",
            get(administration::grants_index).post(administration::grants_create),
        )
        .add(
            "/{household_id}/admin/person_access_grants/{id}",
            delete(administration::grants_destroy),
        )
        .add(
            "/{household_id}/people",
            get(people::index).post(people::create),
        )
        .add(
            "/{household_id}/people/{id}",
            get(people::show).patch(people::update).put(people::update),
        )
        .add(
            "/{household_id}/people/{id}/dose_slots",
            get(dose_slots::show).put(dose_slots::update),
        )
        .add(
            "/{household_id}/locations",
            get(locations::index).post(locations::create),
        )
        .add(
            "/{household_id}/locations/{id}",
            get(locations::show)
                .patch(locations::update)
                .put(locations::update)
                .delete(locations::destroy),
        )
        .add(
            "/{household_id}/medications",
            get(medication_reads::index).post(medication_crud::create),
        )
        .add(
            "/{household_id}/medications/{id}",
            get(medication_reads::show)
                .patch(medication_crud::update)
                .put(medication_crud::update),
        )
        .add(
            "/{household_id}/medication_takes",
            get(dose_history::index).post(take),
        )
        .add(
            "/{household_id}/medications/{id}/mark_as_ordered",
            patch(orders::ordered),
        )
        .add(
            "/{household_id}/medications/{id}/mark_as_received",
            patch(orders::received),
        )
        .add(
            "/{household_id}/medications/{id}/adjust_inventory",
            patch(adjust_stock),
        )
        .add(
            "/{household_id}/medications/{id}/stock_removals",
            get(removals::history).post(removals::create),
        )
        .add(
            "/{household_id}/medications/{id}/stock_allocations",
            post(stock_allocations::create),
        )
        .add(
            "/{household_id}/medications/{id}/stock_allocations/{submission_id}",
            delete(stock_allocations::release),
        )
}

async fn begin(
    ctx: &AppContext,
    headers: &HeaderMap,
    household_id: i64,
    request_id: &str,
) -> std::result::Result<(ValidatedPrincipal, TenantTransaction), response::Failure> {
    let principal = resource::authenticate_care(ctx, headers)
        .await
        .map_err(response::authentication)?;
    let tenant = principal
        .begin_household(
            &ctx.db,
            household_id,
            request_id.into(),
            ctx.config.settings.as_ref(),
        )
        .await
        .map_err(response::authentication)?;
    Ok((principal, tenant))
}

async fn begin_profile_write(
    ctx: &AppContext,
    headers: &HeaderMap,
    household_id: i64,
    request_id: &str,
) -> std::result::Result<(ValidatedPrincipal, TenantTransaction), response::Failure> {
    let principal = resource::authenticate_care(ctx, headers)
        .await
        .map_err(response::authentication)?;
    let tenant = principal
        .begin_household_for_profile_write(
            &ctx.db,
            household_id,
            request_id.into(),
            ctx.config.settings.as_ref(),
        )
        .await
        .map_err(response::authentication)?;
    Ok((principal, tenant))
}

async fn take(
    State(ctx): State<AppContext>,
    ApiPath(household_id): ApiPath<i64>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    body: std::result::Result<AxumJson<Value>, JsonRejection>,
) -> Response {
    tracing::event!(
        name: "medtracker.dose.attempted",
        tracing::Level::INFO,
        event.name = "medtracker.dose.attempted",
        medtracker.outcome = "success",
    );
    let request_id = request.map_or_else(
        || uuid::Uuid::new_v4().to_string(),
        |Extension(id)| id.get().to_owned(),
    );
    let (principal, tenant) = match begin(&ctx, &headers, household_id, &request_id).await {
        Ok(context) => context,
        Err(error) => return response::error(error, &request_id),
    };
    let input = match body {
        Ok(AxumJson(body)) => input::take(body),
        Err(_) => Err(response::Failure::bad_request("Invalid JSON request body")),
    };
    let savepoint = match tenant.transaction().begin().await {
        Ok(savepoint) => savepoint,
        Err(_) => return response::error(response::unavailable(), &request_id),
    };
    let mut blocked = false;
    let result = match input {
        Ok(command) => match doses::execute_attempt_in_timezone(
            &tenant,
            command,
            principal.time_zone(),
            Some(principal.provenance()),
        )
        .await
        {
            Ok(outcome) => Ok(outcome),
            Err(error) => {
                blocked = matches!(error, OperationError::Validation { .. });
                Err(response::operation(error))
            }
        },
        Err(error) => Err(error),
    };
    let result = match result {
        Ok(outcome) => {
            let (status, record) = match outcome {
                doses::Outcome::Created(record) => (StatusCode::CREATED, record),
                doses::Outcome::Replayed(record) => (StatusCode::OK, record),
            };
            projection::serialize(
                tenant.transaction(),
                std::slice::from_ref(&record),
                household_id,
            )
            .await
            .map(|rows| {
                (
                    status,
                    MedicationTakeResponse {
                        data: rows.into_iter().next().expect("Single take projection"),
                    },
                    Some(projection::take_etag(&record)),
                )
            })
            .map_err(response::operation)
        }
        Err(error) => Err(error),
    };
    let savepoint_result = if result.is_ok() {
        savepoint.commit().await
    } else {
        savepoint.rollback().await
    };
    if savepoint_result.is_err() {
        return response::error(response::unavailable(), &request_id);
    }
    let status = match &result {
        Ok((status, _, _)) => *status,
        Err(error) => error.status,
    };
    if audit::record(
        &tenant,
        principal.provenance(),
        audit::RequestAudit::take(),
        status,
    )
    .await
    .is_err()
    {
        if status == StatusCode::CREATED && tenant.rollback().await.is_ok() {
            tracing::event!(
                name: "medtracker.dose.rolled_back",
                tracing::Level::INFO,
                event.name = "medtracker.dose.rolled_back",
                medtracker.outcome = "rolled_back",
            );
        }
        return response::error(response::unavailable(), &request_id);
    }
    if tenant.commit().await.is_err() {
        return response::error(response::unavailable(), &request_id);
    }
    if blocked {
        tracing::event!(
            name: "medtracker.dose.blocked",
            tracing::Level::INFO,
            event.name = "medtracker.dose.blocked",
            medtracker.outcome = "blocked",
        );
    }
    let response = match result {
        Ok((status, body, etag)) => response::success(status, body, &request_id, etag),
        Err(error) => response::error(error, &request_id),
    };
    match response.status() {
        StatusCode::CREATED => tracing::event!(
            name: "medtracker.dose.committed",
            tracing::Level::INFO,
            event.name = "medtracker.dose.committed",
            medtracker.outcome = "success",
        ),
        StatusCode::OK => tracing::event!(
            name: "medtracker.dose.replayed",
            tracing::Level::INFO,
            event.name = "medtracker.dose.replayed",
            medtracker.outcome = "success",
        ),
        _ => {}
    }
    response
}

async fn adjust_stock(
    State(ctx): State<AppContext>,
    ApiPath((household_id, id)): ApiPath<(i64, String)>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    body: std::result::Result<AxumJson<Value>, JsonRejection>,
) -> Response {
    let request_id = request.map_or_else(
        || uuid::Uuid::new_v4().to_string(),
        |Extension(id)| id.get().to_owned(),
    );
    let (principal, tenant) = match begin(&ctx, &headers, household_id, &request_id).await {
        Ok(context) => context,
        Err(error) => return response::error(error, &request_id),
    };
    let input = match body {
        Ok(AxumJson(body)) => input::stock(body, id),
        Err(_) => Err(response::Failure::bad_request("Invalid request body")),
    };
    let savepoint = match tenant.transaction().begin().await {
        Ok(savepoint) => savepoint,
        Err(_) => return response::error(response::unavailable(), &request_id),
    };
    let result = match input {
        Ok(command) => medications::execute_with_options(
            &tenant,
            medications::Command::AdjustStock(command),
            None,
            Some(principal.provenance()),
        )
        .await
        .map_err(response::operation),
        Err(error) => Err(error),
    };
    let result = match result {
        Ok(record) => medications::read_stock_snapshot(&tenant, &record.id.to_string())
            .await
            .map(|snapshot| (StatusCode::OK, snapshot.representation, Some(snapshot.etag)))
            .map_err(response::operation),
        Err(error) => Err(error),
    };
    if settle_savepoint(savepoint, result.is_ok()).await.is_err() {
        return response::error(response::unavailable(), &request_id);
    }
    finish_typed(
        tenant,
        principal.provenance(),
        audit::RequestAudit::stock(),
        result,
        &request_id,
    )
    .await
}

async fn settle_savepoint(
    savepoint: DatabaseTransaction,
    succeeded: bool,
) -> Result<(), sea_orm::DbErr> {
    if succeeded {
        savepoint.commit().await
    } else {
        savepoint.rollback().await
    }
}

type Reply<T = Value> = std::result::Result<(StatusCode, T, Option<String>), response::Failure>;

async fn finish(
    tenant: TenantTransaction,
    provenance: &CredentialProvenance,
    request: audit::RequestAudit,
    reply: Reply,
    request_id: &str,
) -> Response {
    finish_typed(tenant, provenance, request, reply, request_id).await
}

async fn finish_typed<T: serde::Serialize>(
    tenant: TenantTransaction,
    provenance: &CredentialProvenance,
    request: audit::RequestAudit,
    reply: Reply<T>,
    request_id: &str,
) -> Response {
    let status = match &reply {
        Ok((status, _, _)) => *status,
        Err(error) => error.status,
    };
    if audit::record(&tenant, provenance, request, status)
        .await
        .is_err()
        || tenant.commit().await.is_err()
    {
        return response::error(response::unavailable(), request_id);
    }
    match reply {
        Ok((status, body, etag)) => response::success(status, body, request_id, etag),
        Err(error) => response::error(error, request_id),
    }
}
