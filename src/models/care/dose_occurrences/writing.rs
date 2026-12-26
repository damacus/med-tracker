use super::*;
use crate::views::{
    DataResponse,
    dose_occurrences::{BrowserDoseOccurrence, DoseOccurrence},
};
use loco_rs::model::TenantQueryExt;
#[derive(Default, Deserialize)]
pub struct RangeQuery {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

impl RangeQuery {
    fn dates(&self) -> Result<(NaiveDate, NaiveDate), OperationError> {
        self.start_date
            .as_deref()
            .and_then(date)
            .zip(self.end_date.as_deref().and_then(date))
            .filter(|(start, end)| end >= start && (*end - *start).num_days() <= 30)
            .ok_or_else(|| invalid("date_range", "must contain at most 31 inclusive days"))
    }
}
async fn source(
    tenant: &TenantTransaction,
    kind: &str,
    id: &str,
    locked: bool,
) -> Result<Source, OperationError> {
    let kind = match kind {
        "schedule" => Kind::Schedule,
        "person_medication" => Kind::Assignment,
        _ => return Err(OperationError::NotFound),
    };
    if !valid_identifier(id) {
        return Err(OperationError::NotFound);
    }
    let source = match kind {
        Kind::Schedule => {
            let query = schedule::Entity::find()
                .in_tenant(tenant.scope().household_id)
                .filter(schedule::Column::RetiredAt.is_null());
            let query = if let Ok(id) = id.parse::<i64>() {
                query.filter(schedule::Column::Id.eq(id))
            } else {
                query.filter(schedule::Column::PortableId.eq(id))
            };
            let initial = query
                .clone()
                .one(tenant.transaction())
                .await?
                .ok_or(OperationError::NotFound)?;
            if locked {
                super::super::person_schedules::projection::refresh_one(tenant, initial.id).await?;
                query
                    .lock_exclusive()
                    .one(tenant.transaction())
                    .await?
                    .map(Source::Schedule)
            } else {
                super::super::person_schedules::projection::refresh_read(tenant, initial)
                    .await
                    .map(|row| Some(Source::Schedule(row)))?
            }
        }
        Kind::Assignment => {
            let query = person_medication::Entity::find()
                .in_tenant(tenant.scope().household_id)
                .filter(person_medication::Column::RetiredAt.is_null());
            let query = if let Ok(id) = id.parse::<i64>() {
                query.filter(person_medication::Column::Id.eq(id))
            } else {
                query.filter(person_medication::Column::PortableId.eq(id))
            };
            let query = if locked {
                query.lock_exclusive()
            } else {
                query
            };
            query
                .one(tenant.transaction())
                .await?
                .map(Source::Assignment)
        }
    }
    .ok_or(OperationError::NotFound)?;
    if !access::can_access_person(tenant, source.person_id(), PersonAccess::View).await? {
        return Err(OperationError::NotFound);
    }
    Ok(source)
}
pub async fn authorize(
    tenant: &TenantTransaction,
    kind: &str,
    id: &str,
    action: &str,
) -> Result<(), OperationError> {
    authorized_source(tenant, kind, id, action).await.map(drop)
}

async fn authorized_source(
    tenant: &TenantTransaction,
    kind: &str,
    id: &str,
    action: &str,
) -> Result<Source, OperationError> {
    if action != "index" {
        household::Entity::find_by_id(tenant.scope().household_id)
            .lock_exclusive()
            .one(tenant.transaction())
            .await?
            .ok_or(OperationError::NotFound)?;
    }
    access::recheck(tenant).await?;
    let source = source(tenant, kind, id, action != "index").await?;
    access::require_person_access(
        tenant,
        source.person_id(),
        if action == "reopen" {
            PersonAccess::Manage
        } else if action == "index" {
            PersonAccess::View
        } else {
            PersonAccess::Record
        },
    )
    .await?;
    Ok(source)
}

pub(crate) struct BrowserTake<'a> {
    pub source: (&'a str, &'a str),
    pub medication_id: i64,
    pub occurrence_key: Option<&'a str>,
    pub etag: Option<&'a str>,
    pub attempt: doses::TakeAttempt,
    pub zone: chrono_tz::Tz,
}

pub(crate) async fn browser_take(
    tenant: &TenantTransaction,
    input: BrowserTake<'_>,
    secret: &Arc<[u8]>,
    provenance: &CredentialProvenance,
) -> Result<Option<i64>, OperationError> {
    let BrowserTake {
        source: (kind, id),
        medication_id,
        occurrence_key,
        etag,
        attempt,
        zone,
    } = input;
    let source = authorized_source(tenant, kind, id, "take").await?;
    let (source_medication_id, as_needed) = match &source {
        Source::Schedule(row) => (row.medication_id, schedule_as_needed(row)),
        Source::Assignment(row) => (row.medication_id, row.administration_kind == 1),
    };
    if source_medication_id != medication_id {
        return Err(OperationError::NotFound);
    }
    let occurrence_key = occurrence_key.filter(|value| !value.is_empty());
    if as_needed {
        if occurrence_key.is_some() {
            return Err(invalid_occurrence());
        }
        return match doses::execute_locked_attempt(
            tenant,
            attempt,
            zone,
            Some(provenance),
            source.key(),
        )
        .await?
        {
            doses::Outcome::Created(record) | doses::Outcome::Replayed(record) => {
                Ok(Some(record.id))
            }
        };
    }
    let key = occurrence_key
        .ok_or_else(|| invalid("key", "Choose the scheduled dose from today's timeline."))?;
    let input = ChangeInput::browser_take(key, attempt)?;
    Ok(change_authorized(
        AuthContext {
            tenant,
            provenance: Some(provenance),
        },
        source,
        "take",
        input,
        etag,
        secret,
        None,
    )
    .await?
    .row
    .medication_take_id)
}

pub(crate) async fn list(
    tenant: &TenantTransaction,
    kind: &str,
    id: &str,
    query: RangeQuery,
    secret: &Arc<[u8]>,
) -> Result<DataResponse<Vec<DoseOccurrence>>, OperationError> {
    list_with_projection(
        tenant,
        kind,
        id,
        query,
        secret,
        true,
        |secret, source, row| row_value(secret, source, row, tenant.settings()),
    )
    .await
}

pub(crate) async fn key_for_row(
    tenant: &TenantTransaction,
    row: &dose_occurrence::Model,
    secret: &Arc<[u8]>,
) -> Result<String, OperationError> {
    let (kind, id) = if let Some(id) = row.schedule_id {
        ("schedule", id)
    } else {
        (
            "person_medication",
            row.person_medication_id.ok_or_else(invalid_occurrence)?,
        )
    };
    let source = source(tenant, kind, &id.to_string(), false).await?;
    Ok(key(secret, &source, row.window_starts_on, row.position))
}

pub(in crate::models::care) async fn browser_list_for_source(
    tenant: &TenantTransaction,
    source: &Source,
    query: RangeQuery,
    secret: &Arc<[u8]>,
) -> Result<DataResponse<Vec<BrowserDoseOccurrence>>, OperationError> {
    project_list(
        tenant,
        source,
        query,
        secret,
        true,
        |secret, source, row| {
            let (amount, unit) = match source {
                Source::Schedule(schedule) => {
                    let preview =
                        doses::browser_schedule_preview(schedule.clone(), row.window_start);
                    (preview.amount, preview.unit)
                }
                Source::Assignment(assignment) => (
                    assignment
                        .dose_amount
                        .map(|amount| amount.normalize().to_string()),
                    assignment.dose_unit.clone(),
                ),
            };
            BrowserDoseOccurrence {
                occurrence: row_value(secret, source, row, tenant.settings()),
                prescribed_amount: amount,
                prescribed_unit: unit,
            }
        },
    )
    .await
}

async fn list_with_projection<T>(
    tenant: &TenantTransaction,
    kind: &str,
    id: &str,
    query: RangeQuery,
    secret: &Arc<[u8]>,
    execution: bool,
    project: impl Fn(&Arc<[u8]>, &Source, &Occurrence) -> T,
) -> Result<DataResponse<Vec<T>>, OperationError> {
    access::recheck(tenant).await?;
    let source = source(tenant, kind, id, false).await?;
    project_list(tenant, &source, query, secret, execution, project).await
}

async fn project_list<T>(
    tenant: &TenantTransaction,
    source: &Source,
    query: RangeQuery,
    secret: &Arc<[u8]>,
    execution: bool,
    project: impl Fn(&Arc<[u8]>, &Source, &Occurrence) -> T,
) -> Result<DataResponse<Vec<T>>, OperationError> {
    let (start, end) = query.dates()?;
    let rows = if execution {
        projection::projected_execution(tenant.transaction(), source, start, end, tenant.settings())
            .await?
    } else {
        projected(tenant.transaction(), source, start, end, tenant.settings()).await?
    };
    let data = rows
        .iter()
        .map(|row| project(secret, source, row))
        .collect();
    Ok(DataResponse { data })
}

pub(crate) struct BrowserChange<'a> {
    pub source: (&'a str, &'a str),
    pub person: &'a str,
    pub action: &'a str,
    pub range: &'a RangeQuery,
    pub input: Result<ChangeInput, OperationError>,
    pub etag: Option<&'a str>,
}

pub(crate) async fn browser_change(
    tenant: &TenantTransaction,
    request: BrowserChange<'_>,
    secret: &Arc<[u8]>,
    provenance: &CredentialProvenance,
) -> Result<OccurrenceWritten, OperationError> {
    let (kind, id) = request.source;
    let source = authorized_source(tenant, kind, id, request.action).await?;
    let subject_matches = super::super::people::selected_query(tenant, request.person)
        .filter(crate::models::entities::person::Column::Id.eq(source.person_id()))
        .one(tenant.transaction())
        .await?
        .is_some();
    if !subject_matches {
        return Err(OperationError::NotFound);
    }
    let history_range = request.range.dates()?;
    change_authorized(
        AuthContext {
            tenant,
            provenance: Some(provenance),
        },
        source,
        request.action,
        request.input?,
        request.etag,
        secret,
        Some(history_range),
    )
    .await
}

pub async fn change(
    tenant: &TenantTransaction,
    source_path: (&str, &str),
    action: &str,
    input: ChangeInput,
    etag: Option<&str>,
    secret: &Arc<[u8]>,
    provenance: Option<&CredentialProvenance>,
) -> Result<OccurrenceWritten, OperationError> {
    let (kind, id) = source_path;
    let source = authorized_source(tenant, kind, id, action).await?;
    change_authorized(
        AuthContext { tenant, provenance },
        source,
        action,
        input,
        etag,
        secret,
        None,
    )
    .await
}

async fn change_authorized(
    context: AuthContext<'_>,
    source: Source,
    action: &str,
    input: ChangeInput,
    etag: Option<&str>,
    secret: &Arc<[u8]>,
    history_range: Option<(NaiveDate, NaiveDate)>,
) -> Result<OccurrenceWritten, OperationError> {
    let AuthContext { tenant, provenance } = context;
    let source_settings = source.calendar_settings(tenant.settings());
    let settings = source_settings.as_ref();
    let fields = input.fields()?;
    let mut row = find_row(
        tenant.transaction(),
        secret,
        &source,
        &fields.key,
        settings,
        history_range,
    )
    .await?
    .ok_or_else(invalid_occurrence)?;
    match fields.action {
        ActionInput::NotTaken(values) if action == "not_taken" => {
            let (reason, note) = values.map_err(OperationError::from)?;
            if let Some(record) = row.record.as_ref()
                && record.outcome == "not_taken"
                && record.reason == reason
                && record.note == note
            {
                let body = DataResponse {
                    data: row_value(secret, &source, &row, settings),
                };
                return Ok(OccurrenceWritten {
                    row: record.clone(),
                    body,
                    etag: record_etag(record),
                });
            }
            if row
                .record
                .as_ref()
                .is_some_and(|record| record.outcome != "open")
                || row.legacy_take_id.is_some()
            {
                return Err(conflict("already_resolved"));
            }
            if !actionable(&source, &row, settings) {
                return Err(invalid_occurrence());
            }
            row.record = Some(
                save_decision(
                    tenant.transaction(),
                    &context,
                    &source,
                    &row,
                    reason,
                    note,
                    &tenant.scope().request_id,
                )
                .await?,
            );
        }
        ActionInput::Reopen if action == "reopen" => {
            let record = row
                .record
                .as_ref()
                .filter(|record| record.outcome == "not_taken")
                .ok_or_else(invalid_occurrence)?;
            let etag =
                etag.filter(|value| !value.is_empty())
                    .ok_or_else(|| OperationError::Conflict {
                        code: "precondition_required".into(),
                        details: json!({"error":"A current outcome version is required"}),
                    })?;
            if etag != record_etag(record) {
                return Err(conflict("sync_conflict"));
            }
            row.record = Some(
                reopen_decision(
                    tenant.transaction(),
                    &context,
                    &source,
                    record,
                    &tenant.scope().request_id,
                )
                .await?,
            );
        }
        ActionInput::Take {
            taken_at,
            attempt,
            client_uuid,
        } if action == "take" => {
            let taken_at = taken_at.map_err(OperationError::from)?;
            if row.legacy_take_id.is_some() {
                return Err(conflict("already_resolved"));
            }
            if row
                .record
                .as_ref()
                .is_none_or(|record| record.outcome != "taken")
            {
                if row
                    .record
                    .as_ref()
                    .is_some_and(|record| record.outcome == "not_taken")
                    && etag.is_none_or(str::is_empty)
                {
                    return Err(OperationError::Conflict {
                        code: "precondition_required".into(),
                        details: json!({"error":"A current version is required"}),
                    });
                }
                if let Some(etag) = etag.filter(|value| !value.is_empty())
                    && row
                        .record
                        .as_ref()
                        .is_none_or(|record| etag != record_etag(record))
                {
                    return Err(conflict("sync_conflict"));
                }
            }
            if let Some(record) = row.record.as_ref()
                && record.outcome == "taken"
            {
                let supplied = client_uuid.as_deref();
                let stored = if let Some(id) = record.medication_take_id {
                    medication_take::Entity::find_by_id(id)
                        .one(tenant.transaction())
                        .await?
                        .and_then(|take| take.client_uuid)
                } else {
                    None
                };
                if supplied.is_none() || supplied != stored.as_deref() {
                    return Err(conflict("already_resolved"));
                }
            }
            if row
                .record
                .as_ref()
                .is_none_or(|record| record.outcome != "taken")
            {
                if !actionable(&source, &row, settings) {
                    return Err(invalid_occurrence());
                }
                let day = local_date(taken_at, settings);
                if day < row.window_start
                    || day > row.window_end
                    || (source.kind() == Kind::Assignment && taken_at < source.created_at())
                {
                    return Err(invalid("taken_at", "does not match the occurrence window"));
                }
            }
            let attempt = attempt.ok_or(OperationError::Unavailable)??;
            let outcome = doses::execute_locked_attempt(
                tenant,
                attempt,
                calendar::current_zone(settings),
                provenance,
                source.key(),
            )
            .await?;
            let take = match outcome {
                doses::Outcome::Created(take) => take,
                doses::Outcome::Replayed(take) => {
                    if row
                        .record
                        .as_ref()
                        .is_none_or(|record| record.medication_take_id != Some(take.id))
                    {
                        return Err(conflict("already_resolved"));
                    }
                    take
                }
            };
            if let Some(linked) = dose_occurrence::Entity::find()
                .in_tenant(tenant.scope().household_id)
                .filter(dose_occurrence::Column::MedicationTakeId.eq(take.id))
                .one(tenant.transaction())
                .await?
                && row
                    .record
                    .as_ref()
                    .is_none_or(|record| record.id != linked.id)
            {
                return Err(conflict("already_resolved"));
            }
            if row
                .record
                .as_ref()
                .is_none_or(|record| record.medication_take_id != Some(take.id))
            {
                row.record = Some(
                    link_take(
                        tenant.transaction(),
                        &context,
                        &source,
                        &row,
                        &take,
                        &tenant.scope().request_id,
                    )
                    .await?,
                );
            }
        }
        _ => return Err(invalid("action", "is invalid")),
    }
    let etag = row
        .record
        .as_ref()
        .map(record_etag)
        .ok_or(OperationError::Unavailable)?;
    let body = DataResponse {
        data: row_value(secret, &source, &row, settings),
    };
    let record = row.record.ok_or(OperationError::Unavailable)?;
    Ok(OccurrenceWritten {
        body,
        row: record,
        etag,
    })
}
