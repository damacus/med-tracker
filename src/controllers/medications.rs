use crate::controllers::shell::{ShellView as TeraView, ShellViewEngine as ViewEngine};
pub(super) mod forms;
mod management;
pub(super) mod rendering;
mod scanner;
mod stock_check;
pub(super) mod stock_read;
mod wizard;
mod workflow;

use crate::models::{
    access::{self, MembershipLookup, PersonAccess, TenantTransaction},
    care::{
        browser_query::{self, InventoryRead},
        doses, medications,
    },
    errors::OperationError,
    identity::{
        browser::{self, BrowserPrincipal},
        resource::AuthenticationError,
    },
};
use axum::{
    Extension,
    extract::{Form as AxumForm, Query},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
};
use axum_csrf::CsrfToken;
use axum_session::Session;
use axum_session_sqlx::SessionPgPool;
use loco_rs::controller::middleware::request_id::LocoRequestId;
use loco_rs::prelude::*;
use std::collections::HashMap;

#[derive(serde::Deserialize)]
struct PreviewRequest {
    source_type: String,
    source_id: String,
    taken_at: String,
    #[serde(default)]
    taken_at_offset: String,
}

#[derive(Default, serde::Deserialize)]
struct ShowRequest {
    manage_options: Option<String>,
    record_source_type: Option<String>,
    record_source_id: Option<i64>,
    record_person_id: Option<i64>,
    #[serde(default, deserialize_with = "stock_check::empty_location")]
    moved_from: Option<i64>,
    #[serde(default, deserialize_with = "stock_check::empty_location")]
    moved_to: Option<i64>,
    #[serde(default, deserialize_with = "stock_check::empty_location")]
    filter_location_id: Option<i64>,
    filter_category: Option<String>,
}

#[derive(Default, serde::Deserialize)]
struct InventoryQuery {
    #[serde(default, deserialize_with = "stock_check::empty_location")]
    location_id: Option<i64>,
    category: Option<String>,
    #[serde(default, deserialize_with = "stock_check::empty_location")]
    moved_id: Option<i64>,
    #[serde(default, deserialize_with = "stock_check::empty_location")]
    moved_from: Option<i64>,
    #[serde(default, deserialize_with = "stock_check::empty_location")]
    moved_to: Option<i64>,
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/households")
        .add("/{slug}/medications", get(index).post(management::create))
        .add("/{slug}/medications/new", get(management::new))
        .add("/{slug}/medications/finder", get(scanner::finder))
        .add("/{slug}/medication-finder", get(scanner::finder))
        .add("/{slug}/medications/workflow", get(workflow::open))
        .add("/{slug}/add-medication", get(workflow::open))
        .add("/{slug}/medications/lookup", get(scanner::lookup))
        .add(
            "/{slug}/medications/stock-check",
            get(stock_check::show).post(stock_check::apply),
        )
        .add("/{slug}/medications/wizard", post(wizard::create))
        .add(
            "/{slug}/medications/{id}",
            get(show).post(management::update),
        )
        .add("/{slug}/medications/{id}/edit", get(management::edit))
        .add(
            "/{slug}/medications/{id}/move",
            get(management::open_move).post(management::apply_move),
        )
        .add(
            "/{slug}/medications/{id}/destroy",
            post(management::destroy),
        )
        .add("/{slug}/medications/{id}/doses", post(take))
        .add("/{slug}/medications/{id}/doses/preview", get(dose_preview))
        .add("/{slug}/medications/{id}/refill", post(refill))
        .add(
            "/{slug}/medications/{id}/stock/adjust",
            get(edit_stock).post(adjust_stock),
        )
}

async fn dose_preview(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    Query(input): Query<PreviewRequest>,
) -> Response {
    let page = match super::shell::start_page(&ctx, &session, &slug, request_id(request)).await {
        Ok(value) => value,
        Err(response) => return *response,
    };
    let snapshot = match doses::PreviewStock::load(&page, &id).await {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let local = forms::LocalDoseTime::parse(&input.taken_at, page.principal.time_zone());
    let taken_at = match local.resolve(&input.taken_at_offset) {
        Ok(value) => value,
        Err(error) => {
            let Some(offsets) = local.offsets() else {
                return operation_error(error);
            };
            if let Err(error) = snapshot.offsets().await {
                return operation_error(error);
            }
            if page.tenant.commit().await.is_err() {
                return unavailable();
            }
            return (
                [(header::CACHE_CONTROL, "no-store")],
                axum::Json(serde_json::json!({"available": false, "offsets": offsets})),
            )
                .into_response();
        }
    };
    let preview = match snapshot
        .preview(&input.source_type, &input.source_id, taken_at)
        .await
    {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    if page.tenant.commit().await.is_err() {
        return unavailable();
    }
    let label = preview
        .amount
        .as_deref()
        .zip(preview.unit.as_deref())
        .map(|(amount, unit)| format!("{} {}", amount, rendering::unit_label(unit, amount)));
    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "no-store")],
        axum::Json(serde_json::json!({
            "available": preview.available,
            "amount": preview.amount,
            "unit": preview.unit,
            "label": label,
        })),
    )
        .into_response()
}

impl super::shell::ReadQuery for InventoryQuery {
    const GET_LOOKUP: MembershipLookup = MembershipLookup::Standard;
}

async fn fallback_inventory(
    tenant: &TenantTransaction,
    filters: &InventoryQuery,
) -> std::result::Result<InventoryRead, Box<Response>> {
    let inventory =
        browser_query::inventory(tenant, filters.location_id, filters.category.as_deref())
            .await
            .map_err(operation_error)?;
    let can_create = medications::crud::can_create(tenant)
        .await
        .map_err(operation_error)?;
    let can_manage = crate::models::care::administration::can_manage(tenant)
        .await
        .map_err(operation_error)?;
    let can_assign = access::has_person_access(tenant, PersonAccess::Manage)
        .await
        .map_err(operation_error)?;
    let moved = if let (Some(moved_id), Some(moved_from)) = (filters.moved_id, filters.moved_from)
        && let Ok(snapshot) = medications::read_stock_snapshot(tenant, &moved_id.to_string()).await
        && let Some(moved) = match browser_query::moved_locations(
            tenant,
            snapshot.medication.id,
            moved_from,
            filters.moved_to,
        )
        .await
        {
            Ok(value) => value,
            Err(error) => return Err(operation_error(error).into()),
        } {
        let medication_name = snapshot
            .representation
            .data
            .display_name
            .as_deref()
            .unwrap_or("Medication");
        Some(browser_query::InventoryMove {
            name: medication_name.to_owned(),
            location_id: snapshot.medication.location_id,
            locations: moved,
        })
    } else {
        None
    };
    Ok(InventoryRead {
        inventory,
        moved,
        can_create,
        can_manage,
        can_assign,
    })
}

async fn index(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    headers: HeaderMap,
    token: CsrfToken,
    super::shell::ReadShellView {
        mut view,
        filters,
        deferred,
        ..
    }: super::shell::ReadShellView<InventoryQuery>,
) -> Response {
    let id = request_id(request);
    let (
        tenant,
        InventoryRead {
            inventory,
            moved,
            can_create,
            can_manage,
            can_assign,
        },
    ) = if let Some(shell) = deferred {
        let page = match super::shell::start_page(&ctx, &session, &slug, id).await {
            Ok(page) => page,
            Err(response) => return *response,
        };
        let movement = filters
            .moved_id
            .zip(filters.moved_from)
            .map(|(id, from)| (id, from, filters.moved_to));
        let (read, identity) = match browser_query::inventory_page(
            &page,
            filters.location_id,
            filters.category.as_deref(),
            movement,
        )
        .await
        {
            Ok(read) => read,
            Err(error) => return operation_error(error),
        };
        let (tenant, layout) = super::shell::ShellData::from_page(page, identity);
        if let Err(response) = shell.attach(&mut view, &slug, &token, layout) {
            return *response;
        }
        (tenant, read)
    } else {
        let (_, tenant) = match begin(&ctx, &session, &slug, &id).await {
            Ok(value) => value,
            Err(error) => return authentication_error(error),
        };
        let read = match fallback_inventory(&tenant, &filters).await {
            Ok(read) => read,
            Err(response) => return *response,
        };
        (tenant, read)
    };
    let locale = crate::models::care::report_pdf::locale(
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("en"),
    );
    let labels = match crate::models::care::report_pdf::translations(locale) {
        Ok(value) => value,
        Err(_) => return unavailable(),
    };
    let moved_notice = moved.map(|notice| {
        let moved = notice.locations;
        let medication_name = &notice.name;
        let mut banner = rendering::moved_banner(
            &labels,
            medication_name,
            Some(moved.from_name.as_str()),
            &moved.to_name,
        );
        if let Some(filtered_id) = filters.location_id
            && filtered_id != notice.location_id
            && filtered_id != moved.to_id
            && let Some(filtered_name) = inventory
                .locations
                .iter()
                .find(|location| location.id == filtered_id)
                .map(|location| location.name.as_str())
        {
            let hint = labels["medications"]["show"]["browser"]["moved_filter_hint"]
                .as_str()
                .unwrap_or("It is no longer listed under %{location}.")
                .replace("%{location}", filtered_name);
            banner.push(' ');
            banner.push_str(&hint);
        }
        banner
    });
    let response = rendering::index(
        &view,
        &token,
        &slug,
        rendering::IndexPage {
            inventory,
            location_id: filters.location_id,
            category: filters.category.as_deref(),
            moved_notice,
        },
        locale,
        labels,
        rendering::IndexPermissions {
            create: can_create,
            adjust: forms::can_adjust(&tenant),
            assign: can_assign,
            manage: can_manage,
        },
    );
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}

pub(super) async fn begin_medication_write(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    slug: &str,
    request_id: &str,
) -> std::result::Result<(BrowserPrincipal, TenantTransaction), AuthenticationError> {
    browser::begin_medication_write(
        &ctx.db,
        session,
        slug,
        request_id.to_owned(),
        ctx.config.settings.as_ref(),
    )
    .await
}

pub(super) async fn begin(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    slug: &str,
    request_id: &str,
) -> std::result::Result<(BrowserPrincipal, TenantTransaction), AuthenticationError> {
    begin_with_membership_lookup(ctx, session, slug, request_id, MembershipLookup::Standard).await
}

pub(super) async fn begin_with_membership_lookup(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    slug: &str,
    request_id: &str,
    lookup: MembershipLookup,
) -> std::result::Result<(BrowserPrincipal, TenantTransaction), AuthenticationError> {
    let settings = ctx.config.settings.as_ref();
    let request_id = request_id.to_owned();
    match lookup {
        MembershipLookup::Standard => {
            let principal = browser::authenticate(&ctx.db, session, settings).await?;
            let tenant = principal
                .begin_household_slug(&ctx.db, slug, request_id, settings)
                .await?;
            Ok((principal, tenant))
        }
        MembershipLookup::BrowserRead => {
            browser::begin_episode_read(&ctx.db, session, slug, request_id, settings).await
        }
    }
}

impl super::shell::ReadQuery for ShowRequest {
    const GET_LOOKUP: MembershipLookup = MembershipLookup::Standard;
}

async fn show(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
    super::shell::ReadShellView {
        mut view,
        filters: input,
        deferred,
        ..
    }: super::shell::ReadShellView<ShowRequest>,
) -> Response {
    let request_id = request_id(request);
    let (
        zone,
        tenant,
        browser_query::DetailRead {
            detail,
            moved,
            filter_location_name,
        },
    ) =
        if let Some(shell) = deferred {
            let page = match super::shell::start_page(&ctx, &session, &slug, request_id).await {
                Ok(page) => page,
                Err(response) => return *response,
            };
            let movement = input.moved_from.map(|from| (from, input.moved_to));
            let (read, identity) =
                match browser_query::detail_page(&page, &id, movement, input.filter_location_id)
                    .await
                {
                    Ok(value) => value,
                    Err(error) => return operation_error(error),
                };
            let zone = page.principal.time_zone();
            let (tenant, layout) = super::shell::ShellData::from_page(page, identity);
            if let Err(response) = shell.attach(&mut view, &slug, &token, layout) {
                return *response;
            }
            (zone, tenant, read)
        } else {
            let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id).await {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
            let zone = principal.time_zone();
            let detail = match browser_query::detail(&tenant, &id, zone).await {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            };
            let moved = match input.moved_from {
                Some(moved_from) => match browser_query::moved_locations(
                    &tenant,
                    detail.stock.medication.id,
                    moved_from,
                    input.moved_to,
                )
                .await
                {
                    Ok(value) => value,
                    Err(error) => return operation_error(error),
                },
                None => None,
            };
            let filter_location_name = match input.filter_location_id {
                Some(filter_id) => crate::models::care::locations::list(&tenant)
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .find(|location| location.id == filter_id)
                    .map(|location| location.name),
                None => None,
            };

            (
                zone,
                tenant,
                browser_query::DetailRead {
                    detail,
                    moved,
                    filter_location_name,
                },
            )
        };
    let selected = match (
        input.record_source_type.as_deref(),
        input.record_source_id,
        input.record_person_id,
    ) {
        (None, None, None) => None,
        (Some(kind), Some(source_id), Some(person_id)) => {
            let Some(source) = detail.assignments.iter().find(|source| {
                source.can_record
                    && source.source_type == kind
                    && source.id == source_id
                    && source.person_id == person_id
            }) else {
                return operation_error(OperationError::NotFound);
            };
            Some(forms::dose_for(source, detail.stock.medication.id, zone))
        }
        _ => return operation_error(OperationError::NotFound),
    };
    let draft = selected
        .as_ref()
        .cloned()
        .unwrap_or_else(|| forms::dose(&detail, zone));
    let membership = tenant.membership();
    let navigation = rendering::ShowNavigation {
        viewer: format!(
            "{}:{}:{}:{}",
            membership.id, membership.person_id, membership.permissions_version, membership.role
        ),
        manage_options: input.manage_options.as_deref() == Some("true"),
        moved,
        filter_location_id: input.filter_location_id,
        filter_location_name,
        filter_category: input.filter_category,
    };
    let response = rendering::detail(
        &view,
        &token,
        &slug,
        detail,
        rendering::DosePresentation {
            zone,
            language: headers
                .get(header::ACCEPT_LANGUAGE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("en"),
            draft: &draft,
            error: None,
            open: selected.is_some(),
            navigation: Some(navigation),
        },
    );
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}

async fn edit_stock(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
    token: CsrfToken,
    super::shell::ReadShellView {
        mut view, deferred, ..
    }: super::shell::ReadShellView<stock_read::NoFilters>,
) -> Response {
    let read =
        match stock_read::Read::start(&ctx, &session, &slug, request_id(request), deferred).await {
            Ok(value) => value,
            Err(response) => return *response,
        };
    let snapshot = match medications::read_stock_snapshot(read.tenant(), &id).await {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    if !forms::can_adjust(read.tenant()) {
        return operation_error(OperationError::Forbidden);
    }
    let subjects =
        crate::models::care::stock_check::disclosure::Subjects::medication(snapshot.medication.id);
    let tenant = match read.finish(&mut view, &slug, &token, subjects).await {
        Ok(value) => value,
        Err(response) => return *response,
    };
    let draft = HashMap::from([
        ("etag".into(), snapshot.etag.clone()),
        (
            "new_quantity".into(),
            snapshot
                .medication
                .current_supply
                .map(|value| value.normalize().to_string())
                .unwrap_or_default(),
        ),
        ("reason".into(), String::new()),
    ]);
    let language = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("en");
    let response = rendering::stock(
        &view,
        &token,
        &slug,
        rendering::StockPage {
            medication: &snapshot.medication,
            draft: &draft,
            error: None,
            status: StatusCode::OK,
        },
        language,
    );
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    response
}

async fn take(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
    view: super::shell::PostShellView,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    if token
        .verify(forms::field(&draft, "authenticity_token"))
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let request_id = request_id(request);
    let (principal, tenant) = match begin_medication_write(&ctx, &session, &slug, &request_id).await
    {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let result = async {
        let assignments =
            browser_query::detail_dose_assignments(&tenant, &id, principal.time_zone()).await?;
        let input = forms::take(&assignments, &draft, principal.time_zone())?;
        doses::execute_attempt_in_timezone(
            &tenant,
            input,
            principal.time_zone(),
            Some(principal.provenance()),
        )
        .await
    }
    .await;
    match result {
        Ok(_) => {
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            redirect(&slug, &id)
        }
        Err(error) => {
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            let view = match view
                .for_error(&ctx, &session, &slug, &request_id, &headers, &token)
                .await
            {
                Ok(view) => view,
                Err(response) => return *response,
            };
            let tenant = match principal
                .begin_household_slug(&ctx.db, &slug, request_id, ctx.config.settings.as_ref())
                .await
            {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
            let mut detail = match browser_query::detail(&tenant, &id, principal.time_zone()).await
            {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            };
            if let Ok(preview) = forms::draft_preview(
                &tenant,
                detail.stock.medication.id,
                &draft,
                principal.time_zone(),
            )
            .await
                && let (Some(amount), Some(unit)) = (preview.amount, preview.unit)
                && let Some(source) = detail.assignments.iter_mut().find(|source| {
                    source.source_type == forms::field(&draft, "source_type")
                        && source.id.to_string() == forms::field(&draft, "source_id")
                })
            {
                source.amount = amount;
                source.unit = unit;
                source.available = preview.available;
            }
            let response = rendering::detail(
                &view,
                &token,
                &slug,
                detail,
                rendering::DosePresentation {
                    zone: principal.time_zone(),
                    language: headers
                        .get(header::ACCEPT_LANGUAGE)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or("en"),
                    draft: &draft,
                    error: Some(&error),
                    open: true,
                    navigation: None,
                },
            );
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            response
        }
    }
}

async fn refill(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    if token
        .verify(forms::field(&draft, "authenticity_token"))
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let request_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    if forms::field(&draft, "etag").trim().is_empty() {
        if let Err(error) = browser_query::detail(&tenant, &id, principal.time_zone()).await {
            return operation_error(error);
        }
        if tenant.commit().await.is_err() {
            return unavailable();
        }
        return (
            StatusCode::PRECONDITION_REQUIRED,
            [(header::CACHE_CONTROL, "no-store")],
            "Reopen the refill form before saving.",
        )
            .into_response();
    }
    let input = medications::Restock {
        medication_id: id.clone(),
        quantity: forms::field(&draft, "quantity").into(),
        restock_date: forms::field(&draft, "restock_date").into(),
        original_etag: forms::field(&draft, "etag").into(),
    };
    let result = match forms::optional(&draft, "dosage_option_id") {
        Some(id) => {
            medications::restock_option(&tenant, input, &id, Some(principal.provenance())).await
        }
        None => medications::restock(&tenant, input, Some(principal.provenance())).await,
    };
    match result {
        Ok(_) => {
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            redirect(&slug, &id)
        }
        Err(error) => {
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            let tenant = match principal
                .begin_household_slug(&ctx.db, &slug, request_id, ctx.config.settings.as_ref())
                .await
            {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
            let detail = match browser_query::detail(&tenant, &id, principal.time_zone()).await {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            };
            let response = rendering::refill_failure(
                &view,
                &token,
                &slug,
                detail,
                rendering::RefillPresentation {
                    zone: principal.time_zone(),
                    language: headers
                        .get(header::ACCEPT_LANGUAGE)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or("en"),
                    draft: &draft,
                    error: &error,
                },
            );
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            response
        }
    }
}

async fn adjust_stock(
    State(ctx): State<AppContext>,
    Path((slug, id)): Path<(String, String)>,
    session: Session<SessionPgPool>,
    (request, headers): (Option<Extension<LocoRequestId>>, HeaderMap),
    token: CsrfToken,
    view: super::shell::PostShellView,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    if token
        .verify(forms::field(&draft, "authenticity_token"))
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let request_id = request_id(request);
    let (principal, tenant) = match begin_medication_write(&ctx, &session, &slug, &request_id).await
    {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    if forms::field(&draft, "etag").trim().is_empty() {
        if let Err(error) = medications::read_stock_snapshot(&tenant, &id).await {
            return operation_error(error);
        }
        if !forms::can_adjust(&tenant) {
            return operation_error(OperationError::Forbidden);
        }
        if tenant.commit().await.is_err() {
            return unavailable();
        }
        return (
            StatusCode::PRECONDITION_REQUIRED,
            [(header::CACHE_CONTROL, "no-store")],
            "Reopen the stock adjustment form before saving.",
        )
            .into_response();
    }
    let input = medications::AdjustStock {
        medication_id: id.clone(),
        new_quantity: forms::field(&draft, "new_quantity").into(),
        reason: forms::optional(&draft, "reason"),
    };
    let original = medications::ScalarPrecondition {
        original_etag: forms::field(&draft, "etag").into(),
    };
    let result = medications::execute_with_options(
        &tenant,
        medications::Command::AdjustStock(input),
        Some(&original),
        Some(principal.provenance()),
    )
    .await;
    match result {
        Ok(_) => {
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            redirect(&slug, &id)
        }
        Err(error) => {
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            let view = match view
                .for_error(&ctx, &session, &slug, &request_id, &headers, &token)
                .await
            {
                Ok(view) => view,
                Err(response) => return *response,
            };
            let tenant = match principal
                .begin_household_slug(&ctx.db, &slug, request_id, ctx.config.settings.as_ref())
                .await
            {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
            if forms::field(&draft, "presentation") == "stock" && forms::can_adjust(&tenant) {
                let medication = match medications::reading::form_medication(&tenant, &id).await {
                    Ok(value) => value,
                    Err(error) => return operation_error(error),
                };
                let response = rendering::stock(
                    &view,
                    &token,
                    &slug,
                    rendering::StockPage {
                        medication: &medication,
                        draft: &draft,
                        error: Some(forms::message(&error)),
                        status: forms::status(&error),
                    },
                    headers
                        .get(header::ACCEPT_LANGUAGE)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or("en"),
                );
                if tenant.commit().await.is_err() {
                    return unavailable();
                }
                return response;
            }
            let detail = match browser_query::detail(&tenant, &id, principal.time_zone()).await {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            };
            let response = rendering::adjustment_failure(
                &view,
                &token,
                &slug,
                detail,
                rendering::AdjustmentPresentation {
                    zone: principal.time_zone(),
                    language: headers
                        .get(header::ACCEPT_LANGUAGE)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or("en"),
                    draft: &draft,
                    error: &error,
                },
            );
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            response
        }
    }
}

pub(super) fn request_id(request: Option<Extension<LocoRequestId>>) -> String {
    request.map_or_else(
        || uuid::Uuid::new_v4().to_string(),
        |Extension(id)| id.get().to_owned(),
    )
}

fn redirect(slug: &str, id: &str) -> Response {
    (
        StatusCode::SEE_OTHER,
        [
            (
                header::LOCATION,
                format!("/households/{slug}/medications/{id}"),
            ),
            (header::CACHE_CONTROL, "no-store".into()),
        ],
    )
        .into_response()
}

pub(super) fn operation_error(error: OperationError) -> Response {
    (
        forms::status(&error),
        [(header::CACHE_CONTROL, "no-store")],
        forms::message(&error),
    )
        .into_response()
}

pub(super) fn authentication_error(error: AuthenticationError) -> Response {
    match error {
        AuthenticationError::Unauthenticated => (
            StatusCode::SEE_OTHER,
            [
                (header::LOCATION, "/login"),
                (header::CACHE_CONTROL, "no-store"),
            ],
        )
            .into_response(),
        AuthenticationError::Forbidden
        | AuthenticationError::NotFound
        | AuthenticationError::InsufficientScope { .. } => {
            operation_error(OperationError::Forbidden)
        }
        AuthenticationError::Unavailable => unavailable(),
    }
}

pub(super) fn unavailable() -> Response {
    operation_error(OperationError::Unavailable)
}
