use super::medications::{authentication_error, begin, operation_error, request_id, unavailable};
use crate::models::{
    access,
    care::{browser_query, dashboard, dose_occurrences, report_pdf},
    entities::{location, medication, person},
    errors::OperationError,
    ids::{MedicationId, PersonId},
};
use axum::{
    Extension,
    extract::{Form, Query},
    http::{HeaderMap, Method, StatusCode, header},
    response::IntoResponse,
};
use axum_csrf::CsrfToken;
use axum_session::Session;
use axum_session_sqlx::SessionPgPool;
use loco_rs::{controller::middleware::request_id::LocoRequestId, prelude::*};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;

mod dose_form;

#[derive(Default, Deserialize)]
struct Selection {
    dashboard_person_id: Option<String>,
    dashboard_grouping: Option<String>,
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/households")
        .add("/{slug}/dashboard", get(show))
        .add("/{slug}/dashboard/dose-form", get(dose_form::show))
        .add("/{slug}/dashboard/doses/{id}", post(take))
}

async fn show(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    (method, headers, request): (Method, HeaderMap, Option<Extension<LocoRequestId>>),
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Query(query): Query<Selection>,
) -> Response {
    let request_id = request_id(request);
    if method == Method::GET {
        let page = match crate::models::identity::browser::begin_browser_page(
            &ctx.db,
            &session,
            &slug,
            request_id,
            ctx.config.settings.as_ref(),
        )
        .await
        {
            Ok(page) => page,
            Err(error) => return authentication_error(error),
        };
        return full_page(page, &slug, &headers, token, &view, query)
            .await
            .unwrap_or_else(|error| *error);
    }
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    render_dashboard(ctx, slug, (principal, tenant), headers, token, view, query).await
}

async fn read_selection(
    reader: dashboard::Reader<'_>,
    slug: &str,
    person: Option<&str>,
) -> std::result::Result<dashboard::PageRead, Box<Response>> {
    let selection = match person {
        None => dashboard::Selection::Default,
        Some("all") => dashboard::Selection::Everyone,
        Some(value) => match value.parse::<i64>() {
            Ok(id) if id > 0 => dashboard::Selection::Person(PersonId::from_database(id)),
            _ => return Err(Box::new(operation_error(OperationError::NotFound))),
        },
    };
    dashboard::read_page(reader, selection, slug)
        .await
        .map_err(|error| match error {
            OperationError::Unauthenticated => authentication_error(
                crate::models::identity::resource::AuthenticationError::Unauthenticated,
            ),
            other => operation_error(other),
        })
        .map_err(Box::new)
}

async fn full_page(
    page: crate::models::identity::browser::BrowserPage,
    slug: &str,
    headers: &HeaderMap,
    token: CsrfToken,
    view: &TeraView,
    query: Selection,
) -> std::result::Result<Response, Box<Response>> {
    let read = read_selection(
        dashboard::Reader::Page(&page),
        slug,
        query.dashboard_person_id.as_deref(),
    )
    .await?;
    let mut data = Panel::new(slug, headers, query.dashboard_grouping.as_deref())?.data(
        &page.tenant,
        read.snapshot,
        read.can_manage_household,
        read.can_add_medication,
    );
    let template = if headers.contains_key("x-medtracker-dashboard-fragment") {
        "dashboard/panel.html"
    } else {
        let shell = super::shell::ShellData {
            identity: read.shell_identity,
            can_manage: read.can_manage_household,
            system_administrator: page.system_administrator,
            households: page.households,
            active_household: page.active_household,
        }
        .into_context(
            headers,
            slug,
            &format!("/households/{slug}/dashboard"),
            &token,
        )?;
        data["shell"] = json!(shell);
        data["version"] = json!(env!("CARGO_PKG_VERSION"));
        "dashboard/show.html"
    };
    let response = format::render()
        .view(view, template, data)
        .map_err(|_| unavailable())?;
    page.tenant.commit().await.map_err(|_| unavailable())?;
    Ok((token, [(header::CACHE_CONTROL, "no-store")], response).into_response())
}

pub(super) fn viewer_membership(tenant: &access::TenantTransaction) -> String {
    let membership = tenant.membership();
    format!(
        "{}:{}:{}:{}",
        membership.id, membership.person_id, membership.permissions_version, membership.role
    )
}

struct Panel<'a> {
    slug: &'a str,
    headers: &'a HeaderMap,
    locale: &'static str,
    labels: &'static serde_json::Value,
    grouping: &'static str,
}

impl<'a> Panel<'a> {
    fn new(
        slug: &'a str,
        headers: &'a HeaderMap,
        group: Option<&str>,
    ) -> std::result::Result<Self, Box<Response>> {
        let locale = dashboard_locale(headers);
        let labels = report_pdf::shared_translations(locale).map_err(|_| unavailable())?;
        Ok(Self {
            slug,
            headers,
            locale,
            labels,
            grouping: grouping(group),
        })
    }

    fn data(
        self,
        tenant: &access::TenantTransaction,
        snapshot: dashboard::Snapshot,
        can_manage: bool,
        can_add_medication: bool,
    ) -> serde_json::Value {
        let Self {
            slug,
            headers,
            locale,
            labels,
            grouping,
        } = self;
        let mut data = super::medications::rendering::appearance_context();
        data["title"] = labels["dashboard"]["title"].clone();
        data["lang"] = json!(locale);
        data["slug"] = json!(slug);
        data["dashboard_viewer"] = json!(format!(
            "{}:{can_manage}:{can_add_medication}",
            viewer_membership(tenant)
        ));
        data["can_add_medication"] = json!(can_add_medication);
        data["dose_update"] = json!(
            headers.contains_key("x-medtracker-dashboard-dose")
                && headers.contains_key("x-medtracker-dashboard-fragment")
        );
        data["dashboard"] = snapshot.render_panel(labels);
        data["labels"] = dashboard_labels(
            labels,
            headers.contains_key("x-medtracker-dashboard-fragment"),
        );
        data["grouping"] = json!(grouping);
        data
    }
}

async fn render_dashboard(
    ctx: AppContext,
    slug: String,
    (principal, tenant): (
        crate::models::identity::browser::BrowserPrincipal,
        access::TenantTransaction,
    ),
    headers: HeaderMap,
    token: CsrfToken,
    view: TeraView,
    query: Selection,
) -> Response {
    let selected = match query.dashboard_person_id.as_deref() {
        None => {
            match access::person_queries::household_people(tenant.scope())
                .filter(person::Column::Id.eq(tenant.membership().person_id))
                .filter(
                    person::Column::Id
                        .in_subquery(access::participating_people(tenant.membership())),
                )
                .one(tenant.transaction())
                .await
            {
                Ok(value) => value.map(|person| person.id),
                Err(_) => return unavailable(),
            }
        }
        Some("all") => None,
        Some(value) => match value.parse::<i64>() {
            Ok(id) if id > 0 => Some(id),
            _ => return operation_error(OperationError::NotFound),
        },
    };
    let grouping = grouping(query.dashboard_grouping.as_deref());
    let locale = dashboard_locale(&headers);
    let labels = match report_pdf::shared_translations(locale) {
        Ok(value) => value,
        Err(_) => return unavailable(),
    };
    let snapshot = match dashboard::read(&tenant, principal.time_zone(), selected, &slug).await {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let can_manage = access::can_manage_household(&tenant);
    let can_add_medication = match crate::models::care::medications::crud::can_create(&tenant).await
    {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let mut data = Panel {
        slug: &slug,
        headers: &headers,
        locale,
        labels,
        grouping,
    }
    .data(&tenant, snapshot, can_manage, can_add_medication);
    let page = if headers.contains_key("x-medtracker-dashboard-fragment") {
        if tenant.commit().await.is_err() {
            return unavailable();
        }
        "dashboard/panel.html"
    } else {
        let path = format!("/households/{slug}/dashboard");
        let shell = match super::shell::load_authorized(
            &ctx,
            (principal, tenant),
            &slug,
            &headers,
            &token,
            &path,
            access::MembershipLookup::Standard,
        )
        .await
        {
            Ok(shell) => shell,
            Err(response) => return *response,
        };
        data["shell"] = json!(shell);
        data["version"] = json!(env!("CARGO_PKG_VERSION"));
        "dashboard/show.html"
    };
    match format::render().view(&view, page, data) {
        Ok(response) => (token, [(header::CACHE_CONTROL, "no-store")], response).into_response(),
        Err(_) => unavailable(),
    }
}

fn grouping(value: Option<&str>) -> &'static str {
    if value == Some("time") {
        "time"
    } else {
        "person"
    }
}

fn dashboard_locale(headers: &HeaderMap) -> &'static str {
    report_pdf::locale(
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("en"),
    )
}

#[derive(Serialize)]
struct StockOption {
    id: String,
    label: String,
}

async fn stock_options(
    tenant: &access::TenantTransaction,
    medicines: &[medication::Model],
) -> Result<Vec<StockOption>, OperationError> {
    let locations: HashMap<_, _> = location::Entity::find()
        .filter(location::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(location::Column::Id.is_in(medicines.iter().map(|medicine| medicine.location_id)))
        .all(tenant.transaction())
        .await?
        .into_iter()
        .map(|location| (location.id, location.name))
        .collect();
    Ok(medicines
        .iter()
        .filter_map(|medicine| {
            let location = locations.get(&medicine.location_id)?;
            let supply = medicine
                .current_supply
                .map(|value| value.normalize().to_string())
                .unwrap_or_else(|| "Untracked".into());
            let unit = if medicine.dose_unit.as_deref() == Some("ml") {
                "ml"
            } else if medicine.current_supply == Some(sea_orm::prelude::Decimal::ONE) {
                "unit"
            } else {
                "units"
            };
            Some(StockOption {
                id: medicine.id.to_string(),
                label: format!("{location} · {supply} {unit}"),
            })
        })
        .collect())
}

#[derive(Clone)]
struct DoseFailure {
    draft: HashMap<String, String>,
    error: OperationError,
}

fn update_failure(status: StatusCode) -> axum::body::Bytes {
    if matches!(
        status,
        StatusCode::UNAUTHORIZED
            | StatusCode::FORBIDDEN
            | StatusCode::NOT_FOUND
            | StatusCode::SEE_OTHER
    ) {
        axum::body::Bytes::from_static(b"<span data-dashboard-access-changed></span>")
    } else {
        axum::body::Bytes::new()
    }
}

async fn render_dose_update(
    principal: &crate::models::identity::browser::BrowserPrincipal,
    tenant: access::TenantTransaction,
    slug: &str,
    headers: &HeaderMap,
    view: &TeraView,
    query: dose_form::DoseSelection,
) -> std::result::Result<Response, Box<Response>> {
    let read = read_selection(
        dashboard::Reader::DoseUpdate(principal, &tenant),
        slug,
        query.dashboard_person_id.as_deref(),
    )
    .await?;
    let data = Panel::new(slug, headers, query.dashboard_grouping.as_deref())?.data(
        &tenant,
        read.snapshot,
        read.can_manage_household,
        read.can_add_medication,
    );
    let response = format::render()
        .view(view, "dashboard/panel.html", data)
        .map_err(|_| unavailable())?;
    tenant.commit().await.map_err(|_| unavailable())?;
    Ok(response)
}

async fn take(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, i64)>,
    session: Session<SessionPgPool>,
    (headers, request): (HeaderMap, Option<Extension<LocoRequestId>>),
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Form(draft): Form<HashMap<String, String>>,
) -> Response {
    let forms = &draft;
    if token
        .verify(super::medications::forms::field(
            forms,
            "authenticity_token",
        ))
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let (principal, tenant) = match super::medications::begin_medication_write(
        &ctx,
        &session,
        &slug,
        &request_id(request.clone()),
    )
    .await
    {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let result = async {
        access::medication_scope(&tenant)
            .filter(medication::Column::Id.eq(id))
            .one(tenant.transaction())
            .await?
            .ok_or(OperationError::NotFound)?;
        let kind = super::medications::forms::field(&draft, "source_type");
        let source_id = super::medications::forms::field(&draft, "source_id");
        let selected = source_id
            .parse()
            .ok()
            .and_then(|id| dashboard::SourceKey::parse(kind, id))
            .ok_or(OperationError::Forbidden)?;
        let (assignments, _) =
            browser_query::dose_assignments(&tenant, id, principal.time_zone(), Some(selected))
                .await?;
        let input = super::medications::forms::take(&assignments, &draft, principal.time_zone())?;
        let key = super::medications::forms::optional(&draft, "record_occurrence_key");
        let secret = dose_occurrences::configured_signing_key(ctx.config.settings.as_ref())?;
        let etag = super::medications::forms::optional(&draft, "record_occurrence_etag");
        dose_occurrences::with_dashboard_timezone(
            principal.time_zone(),
            dose_occurrences::browser_take(
                &tenant,
                dose_occurrences::BrowserTake {
                    source: (kind, source_id),
                    medication_id: id,
                    occurrence_key: key.as_deref(),
                    etag: etag.as_deref(),
                    attempt: input,
                    zone: principal.time_zone(),
                },
                &secret,
                principal.provenance(),
            ),
        )
        .await
    }
    .await;
    let query = dose_form::DoseSelection::after_submission(id, &draft);
    match result {
        Ok(take_id) => {
            let scope = tenant.scope().clone();
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            if headers
                .get("x-medtracker-dashboard-dose")
                .is_some_and(|value| value == "1")
            {
                let recorded = take_id.map_or_else(|| "recorded".to_owned(), |id| id.to_string());
                let body = axum::body::Body::from_stream(futures_util::stream::once(async move {
                    let tenant = principal
                        .begin_household_read(&ctx.db, &scope, ctx.config.settings.as_ref())
                        .await;
                    let tenant = match tenant {
                        Ok(tenant) => tenant,
                        Err(error) => {
                            return Ok::<_, std::convert::Infallible>(update_failure(
                                authentication_error(error).status(),
                            ));
                        }
                    };
                    let mut headers = headers;
                    headers.insert(
                        "x-medtracker-dashboard-fragment",
                        header::HeaderValue::from_static("1"),
                    );
                    let response =
                        match render_dose_update(&principal, tenant, &slug, &headers, &view, query)
                            .await
                        {
                            Ok(response) => response,
                            Err(error) => return Ok(update_failure(error.status())),
                        };
                    Ok(axum::body::to_bytes(response.into_body(), usize::MAX)
                        .await
                        .unwrap_or_default())
                }));
                return (
                    [
                        (header::CACHE_CONTROL, "no-store".to_string()),
                        (header::CONTENT_TYPE, "text/html; charset=utf-8".to_string()),
                        (
                            header::HeaderName::from_static("x-medtracker-dose-recorded"),
                            recorded,
                        ),
                    ],
                    body,
                )
                    .into_response();
            }
            let person = query
                .dashboard_person_id
                .as_deref()
                .filter(|value| *value == "all" || value.parse::<i64>().is_ok())
                .unwrap_or("all");
            let grouping = if query.dashboard_grouping.as_deref() == Some("time") {
                "time"
            } else {
                "person"
            };
            axum::response::Redirect::to(&format!("/households/{slug}/dashboard?dashboard_person_id={person}&dashboard_grouping={grouping}")).into_response()
        }
        Err(mut error) => {
            if let OperationError::Validation { details } = &mut error {
                if details["errors"]["taken_at"] == json!(["does not match the occurrence window"])
                {
                    details["error"] = json!(
                        "This time is outside the selected scheduled dose window. Record a past dose from medication details."
                    );
                } else if details["code"] == "invalid_occurrence" {
                    details["error"] = json!(
                        "This scheduled dose is unavailable. Refresh today's timeline and choose a dose that is due."
                    );
                } else if details["errors"]["key"].is_array() {
                    details["error"] = json!("Choose the scheduled dose from today's timeline.");
                }
            }
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            dose_form::render(
                ctx,
                slug,
                session,
                (headers, request),
                token,
                view,
                (query, Some(DoseFailure { draft, error })),
            )
            .await
        }
    }
}

fn dashboard_labels(labels: &serde_json::Value, fragment: bool) -> serde_json::Value {
    if !fragment {
        return labels.clone();
    }
    json!({
        "dashboard": labels["dashboard"],
        "forms": {"medications": {"saving": labels["forms"]["medications"]["saving"]}},
        "layouts": {
            "sidebar": {"health": labels["layouts"]["sidebar"]["health"]},
            "mobile_rail": {"inventory": labels["layouts"]["mobile_rail"]["inventory"]},
        },
        "medications": {"show": {"browser": labels["medications"]["show"]["browser"]}},
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashboard_fragment_keeps_localised_panel_labels_only() {
        for locale in ["en", "cy", "es", "ga", "pt"] {
            let labels = report_pdf::shared_translations(locale).unwrap();
            let fragment = dashboard_labels(labels, true);
            assert_eq!(dashboard_labels(labels, false), *labels);
            for path in [
                "/dashboard/timeline/dose_recorded",
                "/forms/medications/saving",
                "/layouts/sidebar/health",
                "/layouts/mobile_rail/inventory",
                "/medications/show/browser/stock_in",
            ] {
                assert!(
                    labels
                        .pointer(path)
                        .is_some_and(serde_json::Value::is_string),
                    "{locale} {path}"
                );
                assert_eq!(fragment.pointer(path), labels.pointer(path));
            }
            assert!(
                fragment.get("schedules").is_none(),
                "{locale} fragment copied schedule translations"
            );
            assert!(fragment.pointer("/medications/dose_dialog").is_none());
        }
    }
}
