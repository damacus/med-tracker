use super::*;
use crate::models::{care::treatments, entities::schedule};

#[derive(Default, Deserialize)]
pub(super) struct DoseSelection {
    pub(super) dashboard_person_id: Option<String>,
    pub(super) dashboard_grouping: Option<String>,
    record_medication_id: i64,
    record_source_type: Option<String>,
    record_source_id: Option<i64>,
    record_person_id: Option<i64>,
    record_occurrence_key: Option<String>,
    record_occurrence_etag: Option<String>,
}

impl DoseSelection {
    pub(super) fn after_submission(medication_id: i64, draft: &HashMap<String, String>) -> Self {
        Self {
            record_medication_id: medication_id,
            dashboard_person_id: draft.get("dashboard_person_id").cloned(),
            dashboard_grouping: draft.get("dashboard_grouping").cloned(),
            ..Self::default()
        }
    }
}

pub(super) async fn show(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    (headers, request): (HeaderMap, Option<Extension<LocoRequestId>>),
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Query(query): Query<DoseSelection>,
) -> Response {
    render(
        ctx,
        slug,
        session,
        (headers, request),
        token,
        view,
        (query, None),
    )
    .await
}

pub(super) async fn render(
    ctx: AppContext,
    slug: String,
    session: Session<SessionPgPool>,
    (headers, request): (HeaderMap, Option<Extension<LocoRequestId>>),
    token: CsrfToken,
    view: TeraView,
    (query, failure): (DoseSelection, Option<DoseFailure>),
) -> Response {
    let page = match crate::models::identity::browser::begin_browser_page(
        &ctx.db,
        &session,
        &slug,
        request_id(request),
        ctx.config.settings.as_ref(),
    )
    .await
    {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let zone = page.principal.time_zone();
    let locale = dashboard_locale(&headers);
    let status = failure.as_ref().map_or(StatusCode::OK, |failure| {
        super::super::medications::forms::status(&failure.error)
    });
    let Ok(authenticity_token) = token.authenticity_token() else {
        return unavailable();
    };
    let dose = match context(&page, &slug, zone, locale, query, failure).await {
        Ok(mut dose) => {
            dose["authenticity_token"] = json!(authenticity_token);
            dose
        }
        Err(error) => return operation_error(error),
    };
    if page.tenant.commit().await.is_err() {
        return unavailable();
    }
    match format::render().view(
        &view,
        "medications/record-dose-dialog.html",
        json!({"labels": dose["labels"], "dose": dose}),
    ) {
        Ok(response) => (
            status,
            token,
            [(header::CACHE_CONTROL, "no-store")],
            response,
        )
            .into_response(),
        Err(_) => unavailable(),
    }
}

async fn context(
    page: &crate::models::identity::browser::BrowserPage,
    slug: &str,
    zone: chrono_tz::Tz,
    locale: &str,
    query: DoseSelection,
    failure: Option<DoseFailure>,
) -> Result<serde_json::Value, OperationError> {
    use super::super::medications::{forms, rendering};

    use sea_orm::sea_query::{Expr, ExprTrait};
    let tenant = &page.tenant;
    let medication_id = query.record_medication_id;
    let selected_source = if let Some(failure) = &failure {
        forms::field(&failure.draft, "source_id")
            .parse::<i64>()
            .ok()
            .filter(|id| id.to_string() == forms::field(&failure.draft, "source_id"))
            .and_then(|id| {
                dashboard::SourceKey::parse(forms::field(&failure.draft, "source_type"), id)
            })
    } else {
        query
            .record_source_type
            .as_deref()
            .zip(query.record_source_id)
            .and_then(|(kind, id)| dashboard::SourceKey::parse(kind, id))
    };
    if failure.is_none()
        && let Some(dashboard::SourceKey::Schedule(id)) = selected_source
    {
        let person_id = query.record_person_id.ok_or(OperationError::NotFound)?;
        let authorized_source = access::schedule_scope(tenant)
            .filter(schedule::Column::Id.eq(id))
            .filter(schedule::Column::PersonId.eq(person_id))
            .filter(schedule::Column::MedicationId.eq(medication_id))
            .one(tenant.transaction())
            .await?;
        let row = authorized_source.ok_or(OperationError::NotFound)?;
        access::require_person_access(tenant, person_id, access::PersonAccess::Record).await?;
        if crate::models::care::person_schedules::projection::dashboard_schedules(tenant, vec![row])
            .await?
            .is_empty()
        {
            return Err(OperationError::NotFound);
        }
    }
    let stock = access::medication_scope(tenant)
        .filter(medication::Column::Id.eq(medication_id))
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    let (mut assignments, disclosure) = if selected_source.is_some() {
        browser_query::dose_assignments(tenant, medication_id, zone, selected_source).await?
    } else {
        (Vec::new(), Expr::val(true))
    };
    assignments.retain(|source| {
        selected_source.is_some()
            && dashboard::SourceKey::parse(source.source_type, source.id) == selected_source
            && (failure.is_some() || Some(source.person_id) == query.record_person_id)
    });
    let mut choices = Vec::new();
    let mut as_needed = false;
    if let Some((key, source)) = selected_source
        .zip(assignments.first())
        .filter(|(_, source)| source.can_record)
    {
        (as_needed, choices) =
            treatments::projection::dose_form_stock(tenant, key, &stock, source.person_id).await?;
    }
    let mut draft = if let Some(failure) = &failure {
        failure.draft.clone()
    } else {
        let source = assignments
            .first()
            .filter(|source| source.can_record)
            .ok_or(OperationError::NotFound)?;
        let mut draft = forms::dose_for(source, medication_id, zone);
        if let Some(key) = query
            .record_occurrence_key
            .as_deref()
            .filter(|key| !key.is_empty())
        {
            validate_occurrence(
                tenant,
                zone,
                source,
                MedicationId::from_database(medication_id),
                key,
                query.record_occurrence_etag.as_deref(),
            )
            .await?;
            draft.insert("record_occurrence_key".into(), key.to_owned());
            if let Some(etag) = query.record_occurrence_etag {
                draft.insert("record_occurrence_etag".into(), etag);
            }
        } else if !as_needed || !source.available {
            return Err(OperationError::NotFound);
        }
        draft
    };
    if failure.is_some()
        && let Ok(preview) = forms::draft_preview(tenant, medication_id, &draft, zone).await
        && let (Some(amount), Some(unit)) = (preview.amount, preview.unit)
        && let Some(source) = assignments.first_mut()
    {
        source.amount = amount;
        source.unit = unit;
        source.available = preview.available;
    }
    let stock_ids: Vec<_> = choices
        .iter()
        .map(|choice| MedicationId::from_database(choice.id))
        .collect();
    let selected_stock = forms::field(&draft, "taken_from_medication_id")
        .parse::<i64>()
        .ok()
        .map(MedicationId::from_database);
    if !selected_stock.is_some_and(|id| stock_ids.contains(&id))
        && let Some(id) = stock_ids.first()
    {
        draft.insert("taken_from_medication_id".into(), id.get().to_string());
    }
    let error = failure.as_ref().map(|failure| &failure.error);
    let mut dose = rendering::dose_context(
        slug,
        &stock,
        &assignments,
        rendering::DosePresentation {
            zone,
            language: locale,
            draft: &draft,
            error,
            open: true,
            navigation: None,
        },
    )?;
    dose["can_record_any"] = json!(assignments.iter().any(|source| source.can_record));
    dose["dashboard_return"] = json!(true);
    dose["dashboard_save_rejected"] = json!(failure.is_some());
    dose["record_occurrence_key"] = json!(forms::field(&draft, "record_occurrence_key"));
    dose["record_occurrence_etag"] = json!(forms::field(&draft, "record_occurrence_etag"));
    if let Some(OperationError::Validation { details }) = error
        && details["errors"]["taken_at"] == json!(["does not match the occurrence window"])
    {
        dose["historical_record_url"] =
            json!(format!("/households/{slug}/medications/{medication_id}"));
    }
    let options = stock_options(tenant, &choices).await?;
    let stock_disclosure = crate::models::care::browser_treatments::dose_stock_disclosure(
        tenant,
        &stock,
        &choices,
        assignments.first().map(|row| row.person_id),
    )?;
    page.finish_query(disclosure.and(stock_disclosure)).await?;
    dose["stock_options"] = json!(options);
    dose["dose_i18n"]["stock_source"] =
        dose["labels"]["medications"]["take_action"]["stock_source"].clone();
    dose["as_needed"] = json!(as_needed);
    dose["dashboard_person_id"] = json!(query.dashboard_person_id.as_deref().unwrap_or("all"));
    dose["dashboard_grouping"] = json!(grouping(query.dashboard_grouping.as_deref()));
    Ok(dose)
}

async fn validate_occurrence(
    tenant: &access::TenantTransaction,
    zone: chrono_tz::Tz,
    source: &browser_query::Assignment,
    medication_id: MedicationId,
    key: &str,
    etag: Option<&str>,
) -> Result<(), OperationError> {
    let today = chrono::Utc::now().with_timezone(&zone).date_naive();
    let selected_source = dashboard::SourceKey::parse(source.source_type, source.id)
        .ok_or(OperationError::NotFound)?;
    let occurrences = dose_occurrences::with_dashboard_timezone(
        zone,
        dose_occurrences::projected_for_dashboard_source(
            tenant,
            source.person_id,
            today,
            selected_source,
        ),
    )
    .await?;
    let occurrence = occurrences
        .iter()
        .find(|row| {
            row.occurrence_key == key
                && row.person_id == crate::models::ids::PersonId::from_database(source.person_id)
                && row.medication_id == medication_id
        })
        .ok_or(OperationError::NotFound)?;
    if occurrence.outcome != dashboard::Outcome::Open
        || etag.filter(|value| !value.is_empty()) != occurrence.occurrence_etag.as_deref()
    {
        return Err(OperationError::Conflict {
            code: "sync_conflict".into(),
            details: json!({"error":"This scheduled dose has changed. Refresh the timeline to review its current outcome."}),
        });
    }
    Ok(())
}
