use super::*;
use sea_orm::EntityTrait;

async fn upsert(
    db: &DatabaseTransaction,
    kind: &str,
    fields: &Map<String, Value>,
) -> Result<Option<i64>, OperationError> {
    let table = table(kind);
    let columns: Vec<&str> = fields.keys().map(String::as_str).collect();
    let names = columns.join(", ");
    let updates = columns
        .iter()
        .filter(|column| !matches!(**column, "household_id" | "portable_id" | "created_at"))
        .map(|column| format!("{column} = EXCLUDED.{column}"))
        .collect::<Vec<_>>()
        .join(", ");
    let changed = columns
        .iter()
        .filter(|column| !matches!(**column, "household_id" | "portable_id" | "created_at"))
        .map(|column| format!("{table}.{column} IS DISTINCT FROM EXCLUDED.{column}"))
        .collect::<Vec<_>>()
        .join(" OR ");
    let conflict = format!("DO UPDATE SET {updates}, updated_at = NOW() WHERE {changed}");
    let created_column = if fields.contains_key("created_at") {
        ""
    } else {
        ", created_at"
    };
    let created_value = if fields.contains_key("created_at") {
        ""
    } else {
        ", NOW()"
    };
    let sql = format!(
        "INSERT INTO {table} ({names}{created_column}, updated_at) SELECT {names}{created_value}, NOW() FROM jsonb_populate_record(NULL::{table}, $1::jsonb) ON CONFLICT (household_id, portable_id) {conflict} RETURNING id"
    );
    let payload = Value::Object(fields.clone()).to_string();
    let result = db
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            sql,
            [payload.into()],
        ))
        .await?;
    result
        .map(|row| row.try_get("", "id").map_err(OperationError::from))
        .transpose()
}

async fn update_person(
    db: &DatabaseTransaction,
    tenant: &TenantTransaction,
    fields: &Map<String, Value>,
) -> Result<Option<i64>, OperationError> {
    let columns: Vec<&str> = fields
        .keys()
        .map(String::as_str)
        .filter(|column| !matches!(*column, "portable_id" | "created_at"))
        .collect();
    let updates = columns
        .iter()
        .map(|column| format!("{column}=incoming.{column}"))
        .collect::<Vec<_>>()
        .join(",");
    let changed = columns
        .iter()
        .map(|column| format!("record.{column} IS DISTINCT FROM incoming.{column}"))
        .collect::<Vec<_>>()
        .join(" OR ");
    let portable_id = fields
        .get("portable_id")
        .and_then(Value::as_str)
        .ok_or_else(|| import_invalid("Imported Person portable ID is unavailable"))?;
    let row = db.query_one_raw(Statement::from_sql_and_values(DbBackend::Postgres,
        format!("UPDATE public.people record SET {updates},updated_at=NOW() FROM jsonb_populate_record(NULL::public.people,$1::jsonb) incoming WHERE record.portable_id=$2 AND EXISTS(SELECT 1 FROM public.household_memberships m WHERE m.person_id=record.id AND m.household_id=$3 AND m.status='active' AND m.revoked_at IS NULL) AND ({changed}) RETURNING record.id"),
        [Value::Object(fields.clone()).to_string().into(),portable_id.into(),tenant.scope().household_id.into()],
    )).await?;
    row.map(|row| row.try_get("", "id").map_err(OperationError::from))
        .transpose()
}

async fn snapshot(
    db: &DatabaseTransaction,
    kind: &str,
    household_id: i64,
    portable_id: &str,
) -> Result<Option<Value>, OperationError> {
    let sql = if kind == "people" {
        "SELECT to_jsonb(record) AS value FROM public.people record JOIN public.household_memberships m ON m.person_id=record.id WHERE m.household_id=$1 AND m.status='active' AND m.revoked_at IS NULL AND record.portable_id=$2".to_owned()
    } else {
        format!(
            "SELECT to_jsonb(record) AS value FROM {} AS record WHERE household_id = $1 AND portable_id = $2",
            table(kind)
        )
    };
    db.query_one_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        sql,
        [household_id.into(), portable_id.into()],
    ))
    .await?
    .map(|row| row.try_get("", "value").map_err(OperationError::from))
    .transpose()
}

fn imported_schedule_is_historical<'a>(
    field: impl Fn(&str) -> Option<&'a Value>,
    fallback_zone: chrono_tz::Tz,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    if field("retired_at").is_some_and(|retired| !retired.is_null()) {
        return true;
    }
    let zone = field("origin_time_zone")
        .and_then(Value::as_str)
        .and_then(|zone| zone.parse::<chrono_tz::Tz>().ok())
        .unwrap_or(fallback_zone);
    field("end_date")
        .and_then(Value::as_str)
        .and_then(|date| date.parse::<chrono::NaiveDate>().ok())
        .is_some_and(|end| end < now.with_timezone(&zone).date_naive())
}

pub(crate) async fn write_records(
    db: &DatabaseTransaction,
    tenant: &TenantTransaction,
    provenance: &CredentialProvenance,
    plan: &ImportPlan,
    index: &mut ExistingIndex,
    request_id: &str,
    declarations: &mut PreparedDeclarations,
) -> Result<(), OperationError> {
    let conflicts = super::person_schedules::conflicts(db, tenant, plan, index).await?;
    if !conflicts.is_empty() {
        return Err(import_invalid(
            conflicts
                .into_iter()
                .map(|conflict| conflict.to_string())
                .collect::<Vec<_>>()
                .join("; "),
        ));
    }
    let now = chrono::Utc::now();
    for kind in [
        "locations",
        "people",
        "medications",
        "dosage_options",
        "schedules",
        "person_medications",
        "medication_pause_periods",
        "medication_takes",
        "notification_preferences",
        "dose_occurrences",
        "health_events",
    ] {
        let mut rows: Vec<&Value> = plan.rows(kind).iter().collect();
        if kind == "medication_pause_periods" {
            rows.sort_by_key(|row| row["ended_at"].is_null());
        }
        for row in rows {
            let portable_id = text(row, "portable_id").map_err(import_invalid)?;
            let existed = index.get(kind, &portable_id).is_some();
            let before = if existed {
                snapshot(db, kind, tenant.scope().household_id, &portable_id).await?
            } else {
                None
            };
            let mut fields = mapped_row(kind, row, index, tenant).map_err(import_invalid)?;
            if kind == "schedules"
                && let Some(before) = &before
            {
                super::person_schedules::preserve_v1_slot_binding(
                    plan.format,
                    &mut fields,
                    &before["schedule_config"],
                    &before["max_daily_doses"],
                );
            }
            let field = |name: &str| {
                fields
                    .get(name)
                    .or_else(|| before.as_ref().and_then(|row| row.get(name)))
            };
            if kind == "schedules"
                && let Some(config) = field("schedule_config")
                && config.get("dose_slots").is_some()
            {
                let historical = imported_schedule_is_historical(
                    field,
                    crate::models::care::doses::app_zone(tenant.settings()),
                    now,
                );
                let maximum = field("max_daily_doses")
                    .and_then(Value::as_i64)
                    .and_then(|value| i32::try_from(value).ok());
                if !historical && crate::models::care::dose_slots::exceeds_maximum(config, maximum)
                {
                    return Err(import_invalid(
                        "The imported daily maximum must allow every selected dose slot",
                    ));
                }
                let person = field("person_id")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| import_invalid("Named schedule has no person"))?;
                let schedule_type = field("schedule_type")
                    .and_then(Value::as_i64)
                    .and_then(|v| i32::try_from(v).ok())
                    .ok_or_else(|| import_invalid("Named schedule has no schedule type"))?;
                crate::models::care::dose_slots::reconcile_import(
                    db,
                    person,
                    schedule_type,
                    config,
                    historical,
                )
                .await?;
            }
            if existed && matches!(kind, "medication_takes" | "dose_occurrences") {
                verify_immutable(db, kind, &fields).await?;
                if kind == "medication_takes" {
                    let id = index
                        .get(kind, &portable_id)
                        .ok_or_else(|| OperationError::unavailable("invariant"))?;
                    index_restored_take(db, tenant, provenance, id).await?;
                }
                continue;
            }
            let id = if !existed && kind == "people" {
                declarations
                    .create(tenant, &portable_id, provenance)
                    .await?
            } else if kind == "people" {
                update_person(db, tenant, &fields)
                    .await?
                    .or_else(|| index.get(kind, &portable_id))
                    .ok_or_else(|| OperationError::unavailable("invariant"))?
            } else if existed && kind == "medication_pause_periods" {
                if verify_pause(db, tenant, &portable_id, &fields).await? {
                    resume_pause(db, tenant, &portable_id, &fields["ended_at"]).await?;
                }
                index
                    .get(kind, &portable_id)
                    .ok_or_else(|| OperationError::unavailable("invariant"))?
            } else {
                upsert(db, kind, &fields)
                    .await?
                    .or_else(|| index.get(kind, &portable_id))
                    .ok_or_else(|| OperationError::unavailable("invariant"))?
            };
            index.put(kind, portable_id.clone(), id);
            if kind == "people"
                && let Some(slots) = row.get("dose_slot_times")
            {
                crate::models::care::dose_slots::portable::restore_profile(db, id, slots).await?;
            }
            if kind == "schedules"
                && let Some(history) = row.get("slot_timing_history")
            {
                crate::models::care::dose_slots::portable::restore_history(
                    db,
                    tenant.scope().household_id,
                    id,
                    existed,
                    history,
                )
                .await?;
            }
            let mut entries_added = false;
            if kind == "health_events" {
                if row.get("medication_portable_ids").is_some() {
                    write_health_links(db, tenant, row, index, id).await?;
                }
                if let Some(incoming) = plan.entries.get(&portable_id) {
                    let person_id = fields
                        .get("person_id")
                        .and_then(Value::as_i64)
                        .ok_or_else(|| import_invalid("Episode owner unavailable"))?;
                    entries_added =
                        entries::restore(tenant, id, person_id, incoming, provenance).await?;
                }
            }
            let after = snapshot(db, kind, tenant.scope().household_id, &portable_id).await?;
            if before == after && !entries_added {
                continue;
            }
            let record_type = match kind {
                "people" => "Person",
                "locations" => "Location",
                "medications" => "Medication",
                "dosage_options" => "MedicationDosageOption",
                "schedules" => "Schedule",
                "person_medications" => "PersonMedication",
                "medication_pause_periods" => "MedicationPausePeriod",
                "medication_takes" => "MedicationTake",
                "notification_preferences" => "NotificationPreference",
                "dose_occurrences" => "MedicationDoseOccurrence",
                "health_events" => "HealthEvent",
                _ => unreachable!(),
            };
            administration::persistence::record_version_as(
                tenant,
                record_type,
                id,
                if existed { "update" } else { "create" },
                before,
                after.ok_or_else(|| OperationError::unavailable("invariant"))?,
                Some(provenance),
            )
            .await?;
            record_change(
                db,
                tenant,
                request_id,
                SyncRecord {
                    record_type,
                    record_id: id,
                    portable_id: &portable_id,
                    action: if existed { "update" } else { "create" },
                    person_portable_id: record_person(kind, row, plan, index),
                },
            )
            .await?;
            if kind == "medication_takes" {
                index_restored_take(db, tenant, provenance, id).await?;
            }
        }
        if kind == "medication_pause_periods" && plan.format.includes_extended_records() {
            reconcile_pauses(db, tenant, provenance, plan, index, request_id).await?;
        }
    }
    Ok(())
}

/// After a take row is applied, mint its immutable restore receipt and seed
/// the minimal safety index when its source is a still-linked canonical
/// person-owned schedule. Runs inside the same transaction as the upsert so a
/// rejected receipt rolls the whole import back; unlinked, ended or
/// non-canonical sources leave the row as ordinary restored history.
async fn index_restored_take(
    db: &DatabaseTransaction,
    tenant: &TenantTransaction,
    provenance: &CredentialProvenance,
    take_id: i64,
) -> Result<(), OperationError> {
    let take = crate::models::entities::medication_take::Entity::find_by_id(take_id)
        .one(db)
        .await?
        .ok_or_else(|| OperationError::unavailable("invariant"))?;
    crate::models::care::person_schedules::index_restored(tenant, &take, Some(provenance))
        .await
        .map(|_| ())
        .map_err(|error| match error {
            OperationError::Forbidden => {
                import_invalid("medication_takes history requires current clinical authority")
            }
            error => error,
        })
}

pub(super) async fn verify_immutable(
    db: &DatabaseTransaction,
    kind: &str,
    fields: &Map<String, Value>,
) -> Result<(), OperationError> {
    let table = table(kind);
    let columns = if kind == "medication_takes" {
        &[
            "client_uuid",
            "schedule_id",
            "person_medication_id",
            "taken_at",
            "dose_amount",
            "dose_unit",
            "historical_entry",
            "taken_from_medication_id",
            "taken_from_location_id",
        ][..]
    } else {
        &[
            "schedule_id",
            "person_medication_id",
            "window_starts_on",
            "window_ends_on",
            "position",
            "scheduled_at",
            "outcome",
            "reason",
            "note",
            "resolved_at",
            "medication_take_id",
        ][..]
    };
    let comparison = columns
        .iter()
        .map(|column| {
            if *column == "window_ends_on" {
                "(existing.window_ends_on IS NULL OR existing.window_ends_on IS NOT DISTINCT FROM incoming.window_ends_on)".to_owned()
            } else {
                format!("existing.{column} IS NOT DISTINCT FROM incoming.{column}")
            }
        })
        .collect::<Vec<_>>()
        .join(" AND ");
    let sql = format!(
        "SELECT ({comparison}) AS same FROM {table} AS existing CROSS JOIN jsonb_populate_record(NULL::{table}, $1::jsonb) AS incoming WHERE existing.household_id = $2 AND existing.portable_id = $3"
    );
    let household_id = fields["household_id"]
        .as_i64()
        .ok_or_else(|| import_invalid("household_id is invalid"))?;
    let portable_id = fields["portable_id"]
        .as_str()
        .ok_or_else(|| import_invalid("portable_id is invalid"))?;
    let payload = Value::Object(fields.clone()).to_string();
    let existing = db
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            sql,
            [payload.into(), household_id.into(), portable_id.into()],
        ))
        .await?
        .ok_or_else(|| OperationError::unavailable("invariant"))?;
    let same: bool = existing.try_get("", "same")?;
    if !same {
        return Err(import_invalid(format!(
            "{kind} conflicts with existing history"
        )));
    }
    Ok(())
}
