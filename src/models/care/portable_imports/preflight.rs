use super::links::{HEALTH_MEDICATION_TARGET, RecordLink, SourceKind, record_links, source_link};
use super::*;
use crate::views::portable::{ImportConflict, ImportResult};

pub(crate) struct Preflight {
    counts: Map<String, Value>,
    pub(crate) conflicts: Vec<ImportConflict>,
    pub(crate) errors: Vec<String>,
}

impl Preflight {
    pub(crate) fn body(self, applied: bool) -> ImportResult {
        ImportResult {
            applied,
            counts: self.counts,
            conflicts: self.conflicts,
            errors: self.errors,
        }
    }
}

fn reference(
    plan: &ImportPlan,
    index: &ExistingIndex,
    errors: &mut Vec<String>,
    target_field: (&str, usize, &str, &str, bool),
) {
    let (kind, row_index, field, target, required) = target_field;
    let row = &plan.rows(kind)[row_index];
    let value = row[field].as_str().filter(|value| !value.is_empty());
    match value {
        Some(value) if index.has(plan, target, value) => {}
        None if !required && row[field].is_null() => {}
        _ => errors.push(format!(
            "{kind}[{row_index}].{field} references unknown {target} portable ID"
        )),
    }
}

pub(crate) async fn preflight(
    db: &DatabaseTransaction,
    tenant: &TenantTransaction,
    plan: &ImportPlan,
    index: &ExistingIndex,
) -> Result<Preflight, OperationError> {
    let mut errors = plan.errors.clone();
    errors.extend(entries::conflicts(tenant, plan, index).await?);
    errors.extend(
        super::person_schedules::conflicts(db, tenant, plan, index)
            .await?
            .into_iter()
            .map(|conflict| conflict.to_string()),
    );
    let mut conflicts = Vec::new();
    for kind in BASE_TYPES.iter().chain(V2_TYPES) {
        for (index, row) in plan.rows(kind).iter().enumerate() {
            errors.extend(validate_row(kind, index, row));
        }
    }
    for kind in ["locations", "people", "medications"] {
        let mut names = HashMap::new();
        let field = if kind == "people" { "email" } else { "name" };
        for row in plan.rows(kind) {
            let Some(value) = row[field].as_str().filter(|value| !value.is_empty()) else {
                continue;
            };
            let portable_id = row["portable_id"].as_str().unwrap_or_default();
            let lower = value.to_lowercase();
            let current = names.get(&lower).copied().or_else(|| {
                index
                    .names
                    .get(kind)
                    .and_then(|rows| rows.get(&lower).map(String::as_str))
            });
            if let Some(other) = current
                && other != portable_id
            {
                conflicts.push(ImportConflict {
                    record_type: kind,
                    portable_id: portable_id.to_owned(),
                    field,
                    existing_portable_id: other.to_owned(),
                });
            }
            names.insert(lower, portable_id);
        }
    }
    for (row_index, row) in plan.rows("people").iter().enumerate() {
        if row["person_type"]
            .as_str()
            .is_some_and(|kind| matches!(kind, "minor" | "dependent_adult"))
            && row["has_capacity"] == true
        {
            errors.push(format!(
                "people[{row_index}].has_capacity must be false for minors and dependent adults"
            ));
        }
    }
    for &kind in BASE_TYPES.iter().chain(V2_TYPES) {
        for &link in record_links(kind) {
            for (i, row) in plan.rows(kind).iter().enumerate() {
                let field = link.field();
                if let Some((target, _)) = link.foreign_key() {
                    reference(
                        plan,
                        index,
                        &mut errors,
                        (kind, i, field, target, link.required()),
                    );
                } else if matches!(link, RecordLink::Source) {
                    if let Some(source) =
                        row[links::SOURCE_TYPE].as_str().and_then(SourceKind::parse)
                    {
                        reference(
                            plan,
                            index,
                            &mut errors,
                            (kind, i, field, source.target(), link.required()),
                        );
                    } else {
                        errors.push(format!("{kind}[{i}].source_type is unsupported"));
                    }
                } else if matches!(link, RecordLink::HealthMedications) {
                    if let Some(medications) = row[field].as_array() {
                        for medication in medications {
                            if medication
                                .as_str()
                                .is_none_or(|id| !index.has(plan, HEALTH_MEDICATION_TARGET, id))
                            {
                                errors.push(format!("{kind}[{i}].{field} references unknown {HEALTH_MEDICATION_TARGET} portable ID"));
                            }
                        }
                    } else if !row[field].is_null() {
                        errors.push(format!("{kind}[{i}].{field} must be an array"));
                    }
                }
            }
        }
    }
    for kind in ["schedules", "person_medications"] {
        for (i, row) in plan.rows(kind).iter().enumerate() {
            let Some(medication_id) = row[RecordLink::Medication.field()].as_str() else {
                continue;
            };
            if let Some(dosage_id) = row[RecordLink::Dosage.field()].as_str() {
                if index.dosage_medication(plan, dosage_id) != Some(medication_id) {
                    errors.push(format!(
                        "{kind}[{i}].source_dosage_option_portable_id must belong to medication"
                    ));
                }
                if let Some((amount, unit)) = index.dosage_value(plan, dosage_id)
                    && (decimal(&row["dose_amount"]) != Some(amount)
                        || row["dose_unit"].as_str() != Some(unit))
                {
                    errors.push(format!("{kind}[{i}] dose must match source dosage option"));
                }
            }
        }
    }
    for (i, row) in plan.rows("medication_takes").iter().enumerate() {
        let Some((source, source_id)) = source_link(row) else {
            continue;
        };
        let Some(source_medication) = index.source_medication(plan, source.target(), source_id)
        else {
            continue;
        };
        if let Some(stock_medication) = row[RecordLink::StockMedication.field()].as_str() {
            if stock_medication != source_medication {
                errors.push(format!("medication_takes[{i}].taken_from_medication_portable_id does not match source medication"));
            }
            if RecordLink::stock_location_must_match_medication(plan.format)
                && let Some(stock_location) = row[RecordLink::StockLocation.field()].as_str()
                && index.medication_location(plan, stock_medication) != Some(stock_location)
            {
                errors.push(format!("medication_takes[{i}].taken_from_location_portable_id does not match medication location"));
            }
        }
    }
    for (i, row) in plan.rows("dose_occurrences").iter().enumerate() {
        if let Some(source) = source_link(row)
            && let Some(take_id) = row[RecordLink::Take.field()].as_str()
            && index.take_source(plan, take_id) != Some(source)
        {
            errors.push(format!(
                "dose_occurrences[{i}].medication_take_portable_id does not match source"
            ));
        }
    }
    for kind in ["medication_takes", "dose_occurrences"] {
        for (i, row) in plan.rows(kind).iter().enumerate() {
            let Some(portable_id) = row["portable_id"].as_str() else {
                continue;
            };
            if index.get(kind, portable_id).is_none() {
                continue;
            }
            if let Ok(fields) = mapped_row(kind, row, index, tenant)
                && let Err(error) = verify_immutable(db, kind, &fields).await
            {
                match error {
                    OperationError::Validation { details } => {
                        let message = details
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("is invalid");
                        errors.push(format!("{kind}[{i}] {message}"));
                    }
                    error => return Err(error),
                }
            }
        }
    }
    let open_periods = db.query_all_raw(Statement::from_sql_and_values(DbBackend::Postgres,
        "SELECT period.portable_id, CASE WHEN period.schedule_id IS NOT NULL THEN 'schedule' ELSE 'person_medication' END AS source_type, COALESCE(schedule.portable_id, assignment.portable_id) AS source_portable_id FROM medication_pause_periods period LEFT JOIN schedules schedule ON schedule.id = period.schedule_id AND schedule.household_id = period.household_id LEFT JOIN person_medications assignment ON assignment.id = period.person_medication_id AND assignment.household_id = period.household_id WHERE period.household_id = $1 AND period.ended_at IS NULL",
        [tenant.scope().household_id.into()])).await?;
    let mut open_by_source = HashMap::new();
    let mut open_period_sources = HashMap::new();
    for row in open_periods {
        let kind: String = row.try_get("", "source_type")?;
        let Some(kind) = SourceKind::parse(&kind) else {
            return Err(import_invalid("Unsupported medication source type"));
        };
        let id: String = row.try_get("", "source_portable_id")?;
        let period_id: String = row.try_get("", "portable_id")?;
        open_by_source.insert((kind, id.clone()), period_id.clone());
        open_period_sources.insert(period_id, (kind, id));
    }
    for (i, row) in plan.rows("medication_pause_periods").iter().enumerate() {
        if !row["ended_at"].is_null()
            && let Some(portable_id) = row["portable_id"].as_str()
            && let Some(source) = open_period_sources.get(portable_id)
        {
            open_by_source.remove(source);
        }
        if row["ended_at"].is_null()
            && let (Some((kind, source)), Some(portable_id)) =
                (source_link(row), row["portable_id"].as_str())
            && open_by_source
                .insert((kind, source.to_owned()), portable_id.to_owned())
                .is_some_and(|existing| existing != portable_id)
        {
            errors.push(format!(
                "medication_pause_periods[{i}] source already has an open pause period"
            ));
        }
        if let Some(portable_id) = row["portable_id"]
            .as_str()
            .filter(|id| index.get("medication_pause_periods", id).is_some())
            && let Ok(fields) = mapped_row("medication_pause_periods", row, index, tenant)
            && let Err(error) = verify_pause(db, tenant, portable_id, &fields).await
        {
            match error {
                OperationError::Validation { details } => {
                    let message = details
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("is invalid");
                    errors.push(format!("medication_pause_periods[{i}] {message}"));
                }
                error => return Err(error),
            }
        }
    }
    if plan.format.includes_extended_records() {
        for source_type in SourceKind::ALL {
            let kind = source_type.target();
            for (i, row) in plan.rows(kind).iter().enumerate() {
                let has_open = open_by_source.contains_key(&(
                    source_type,
                    row["portable_id"].as_str().unwrap_or_default().to_owned(),
                ));
                if row["active"] == false && row["retired_at"].is_null() && !has_open {
                    errors.push(format!(
                        "{kind}[{i}] inactive source requires an open pause period"
                    ));
                }
            }
        }
    }
    Ok(Preflight {
        counts: plan.counts.clone(),
        conflicts,
        errors,
    })
}
