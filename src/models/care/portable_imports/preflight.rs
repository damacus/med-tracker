use super::links::{HEALTH_MEDICATION_TARGET, RecordLink, SourceKind, record_links, source_link};
use super::*;
use crate::models::care::{stock_identity::ExactProductIdentity, sync::PortableFormat};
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

fn alternate_product(row: &Value) -> Option<ExactProductIdentity<'_>> {
    ExactProductIdentity::from_parts(
        row["dmd_system"].as_str(),
        row["dmd_concept_class"].as_str(),
        row["dmd_code"].as_str(),
        row["dose_unit"].as_str(),
    )
}

fn alternate_stock_matches(plan: &ImportPlan, row: &Value, source: &str, stock: &str) -> bool {
    let product = |id: &str| plan.row("medications", id).and_then(alternate_product);
    product(source).is_some_and(|expected| {
        Some(expected) == product(stock)
            && row["recorded_alternate_stock"] == expected.recorded_alternate(source, stock)
            && row["historical_entry"] != true
    })
}

fn medication_name_conflicts(
    plan: &ImportPlan,
    index: &ExistingIndex,
    conflicts: &mut Vec<ImportConflict>,
) {
    let mut names = HashMap::new();
    for (id, name) in &index.medication_names {
        if plan.row("medications", id).is_none() {
            names.insert(
                (name.clone(), index.medication_location(plan, id)),
                id.as_str(),
            );
        }
    }
    for row in plan.rows("medications") {
        let Some(id) = row["portable_id"].as_str() else {
            continue;
        };
        let name = match row.get("name") {
            Some(value) => value.as_str().map(str::to_lowercase),
            None => index.medication_names.get(id).cloned(),
        };
        let Some(name) = name.filter(|name| !name.is_empty()) else {
            continue;
        };
        let key = (name, index.medication_location(plan, id));
        if let Some(other) = names.insert(key, id) {
            conflicts.push(ImportConflict {
                record_type: "medications",
                portable_id: id.to_owned(),
                field: "name",
                existing_portable_id: other.to_owned(),
            });
        }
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
    if !plan.measurements.is_empty() {
        let mut existing: HashMap<_, _> =
            crate::models::care::measurements::store::restore_candidates(
                tenant,
                plan.measurements.iter().map(|reading| reading.id),
            )
            .await?
            .into_iter()
            .map(|row| (row.id, row))
            .collect();
        for reading in &plan.measurements {
            if let Some(candidate) = existing.remove(&reading.id)
                && !reading.matches_current(candidate)?
            {
                conflicts.push(ImportConflict {
                    record_type: "measurements",
                    portable_id: reading.id.to_string(),
                    field: "portable_id",
                    existing_portable_id: reading.id.to_string(),
                });
            }
        }
    }
    for kind in BASE_TYPES.iter().chain(V2_TYPES).chain(V3_TYPES) {
        for (index, row) in plan.rows(kind).iter().enumerate() {
            errors.extend(validate_row(kind, index, row));
        }
    }
    for kind in ["locations", "people", "medications"] {
        if kind == "medications" && plan.format == PortableFormat::V6 {
            medication_name_conflicts(plan, index, &mut conflicts);
            continue;
        }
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
    for &kind in BASE_TYPES
        .iter()
        .chain(V2_TYPES)
        .chain(V3_TYPES)
        .chain(&["measurements"])
    {
        for &link in record_links(kind) {
            for (i, row) in plan.rows(kind).iter().enumerate() {
                let field = link.field();
                if let Some((target, _)) = link.foreign_key() {
                    reference(
                        plan,
                        index,
                        &mut errors,
                        (kind, i, field, target, link.required_for(kind)),
                    );
                } else if matches!(link, RecordLink::Source) {
                    if let Some(source) =
                        row[links::SOURCE_TYPE].as_str().and_then(SourceKind::parse)
                    {
                        reference(
                            plan,
                            index,
                            &mut errors,
                            (kind, i, field, source.target(), link.required_for(kind)),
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
        let stock = row[RecordLink::StockMedication.field()].as_str();
        if !row["recorded_alternate_stock"].is_null()
            && (stock.is_none() || stock == Some(source_medication))
        {
            errors.push(format!(
                "medication_takes[{i}].recorded_alternate_stock requires alternate stock"
            ));
        }
        if let Some(stock_medication) = stock {
            let replay = row["portable_id"]
                .as_str()
                .is_some_and(|id| index.get("medication_takes", id).is_some());
            if stock_medication != source_medication
                && !(plan.format == PortableFormat::V6
                    && (replay
                        || alternate_stock_matches(plan, row, source_medication, stock_medication)))
            {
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
            let fields = match mapped_row(kind, row, index, tenant) {
                Ok(fields) => fields,
                Err(message) => {
                    errors.push(format!("{kind}[{i}] {message}"));
                    continue;
                }
            };
            if let Err(error) = verify_immutable(db, kind, &fields, plan.format).await {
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
    preflight_med2(db, tenant, plan, index, &mut errors).await?;
    Ok(Preflight {
        counts: plan.counts.clone(),
        conflicts,
        errors,
    })
}

fn resolve_owner<'a>(
    plan: &'a ImportPlan,
    index: &'a ExistingIndex,
    kind: &str,
    portable_id: &str,
) -> Option<&'a str> {
    plan.row(kind, portable_id)
        .and_then(|row| row[RecordLink::Person.field()].as_str())
        .or_else(|| index.owner(kind, portable_id))
}

async fn source_is_prn(
    db: &DatabaseTransaction,
    household_id: i64,
    plan: &ImportPlan,
    index: &ExistingIndex,
    source: SourceKind,
    source_id: &str,
) -> Result<bool, OperationError> {
    if let Some(row) = plan.row(source.target(), source_id) {
        return Ok(match source {
            SourceKind::Schedule => row["schedule_type"].as_str() == Some("prn"),
            SourceKind::PersonMedication => {
                row["administration_kind"].as_str() == Some("as_needed")
            }
        });
    }
    let Some(db_id) = index.get(source.target(), source_id) else {
        return Ok(false);
    };
    use loco_rs::model::TenantQueryExt;
    use sea_orm::EntityTrait;
    Ok(match source {
        SourceKind::Schedule => crate::models::entities::schedule::Entity::find_by_id(db_id)
            .in_tenant(household_id)
            .one(db)
            .await?
            .is_some_and(|s| crate::models::care::dose_occurrences::schedule_as_needed(&s)),
        SourceKind::PersonMedication => {
            crate::models::entities::person_medication::Entity::find_by_id(db_id)
                .in_tenant(household_id)
                .one(db)
                .await?
                .is_some_and(|pm| pm.administration_kind == 1)
        }
    })
}

async fn preflight_med2(
    db: &DatabaseTransaction,
    tenant: &TenantTransaction,
    plan: &ImportPlan,
    index: &ExistingIndex,
    errors: &mut Vec<String>,
) -> Result<(), OperationError> {
    use loco_rs::model::TenantQueryExt;
    use sea_orm::EntityTrait;

    let household_id = tenant.scope().household_id;

    use crate::models::entities::health_event_entry;
    use sea_orm::{ColumnTrait, QueryFilter, QuerySelect};

    let changing_kind: Vec<_> = plan
        .rows("health_event_entries")
        .iter()
        .filter(|row| row["entry_kind"] != "care_contact" && row.get("care_action").is_none())
        .filter_map(|row| index.get("health_event_entries", row["portable_id"].as_str()?))
        .collect();
    if !changing_kind.is_empty()
        && health_event_entry::Entity::find()
            .in_tenant(household_id)
            .filter(health_event_entry::Column::Id.is_in(changing_kind))
            .filter(health_event_entry::Column::ActionCode.is_not_null())
            .select_only()
            .column(health_event_entry::Column::Id)
            .into_tuple::<i64>()
            .one(db)
            .await?
            .is_some()
    {
        errors.push("Clear the recorded care action before changing the entry type".to_owned());
    }

    for (i, row) in plan.rows("health_event_entries").iter().enumerate() {
        if let (Some(person), Some(he_id)) = (
            row[RecordLink::Person.field()].as_str(),
            row[RecordLink::HealthEvent.field()].as_str(),
        ) && let Some(he_owner) = resolve_owner(plan, index, "health_events", he_id)
            && he_owner != person
        {
            errors.push(format!(
                "health_event_entries[{i}].health_event_portable_id belongs to another person"
            ));
        }
    }

    for (i, row) in plan.rows("health_event_conditions").iter().enumerate() {
        let Some(person) = row[RecordLink::Person.field()].as_str() else {
            continue;
        };
        if let Some(he_id) = row[RecordLink::HealthEvent.field()].as_str()
            && let Some(he_owner) = resolve_owner(plan, index, "health_events", he_id)
            && he_owner != person
        {
            errors.push(format!(
                "health_event_conditions[{i}].health_event_portable_id belongs to another person"
            ));
        }
        if let Some(cond_id) = row[RecordLink::Condition.field()].as_str()
            && let Some(cond_owner) = resolve_owner(plan, index, "conditions", cond_id)
            && cond_owner != person
        {
            errors.push(format!(
                "health_event_conditions[{i}].condition_portable_id belongs to another person"
            ));
        }
    }

    for (i, row) in plan.rows("health_event_relations").iter().enumerate() {
        let Some(person) = row[RecordLink::Person.field()].as_str() else {
            continue;
        };
        for field in [
            RecordLink::HealthEvent.field(),
            RecordLink::RelatedHealthEvent.field(),
        ] {
            if let Some(he_id) = row[field].as_str()
                && let Some(he_owner) = resolve_owner(plan, index, "health_events", he_id)
                && he_owner != person
            {
                errors.push(format!(
                    "health_event_relations[{i}].{field} belongs to another person"
                ));
            }
        }
    }

    for (i, row) in plan.rows("health_event_dose_links").iter().enumerate() {
        let Some(person) = row[RecordLink::Person.field()].as_str() else {
            continue;
        };
        let he_id = row[RecordLink::HealthEvent.field()].as_str();
        if let Some(he_id) = he_id
            && let Some(he_owner) = resolve_owner(plan, index, "health_events", he_id)
            && he_owner != person
        {
            errors.push(format!(
                "health_event_dose_links[{i}].health_event_portable_id belongs to another person"
            ));
        }
        if let Some(entry_pid) = row[RecordLink::HealthEventEntry.field()].as_str() {
            if let Some(entry_row) = plan.row("health_event_entries", entry_pid) {
                if let Some(expected_he) = he_id
                    && entry_row[RecordLink::HealthEvent.field()].as_str() != Some(expected_he)
                {
                    errors.push(format!(
                        "health_event_dose_links[{i}].entry_portable_id belongs to another episode"
                    ));
                }
            } else if let Some(entry_db_id) = index.get("health_event_entries", entry_pid)
                && let Some(entry) =
                    crate::models::entities::health_event_entry::Entity::find_by_id(entry_db_id)
                        .in_tenant(household_id)
                        .one(db)
                        .await?
                && let Some(expected_he) = he_id
                && index.get("health_events", expected_he) != Some(entry.health_event_id)
            {
                errors.push(format!(
                    "health_event_dose_links[{i}].entry_portable_id belongs to another episode"
                ));
            }
        }
        if let Some(take_pid) = row[RecordLink::Take.field()].as_str() {
            if let Some(take_row) = plan.row("medication_takes", take_pid) {
                if take_row["taken_at"].is_null() {
                    errors.push(format!(
                        "health_event_dose_links[{i}].medication_take_portable_id must be completed"
                    ));
                }
                if let Some((source, source_id)) = source_link(take_row) {
                    let take_owner = resolve_owner(plan, index, source.target(), source_id);
                    if take_owner.is_some() && take_owner != Some(person) {
                        errors.push(format!(
                            "health_event_dose_links[{i}].medication_take_portable_id belongs to another person"
                        ));
                    }
                    if !source_is_prn(db, household_id, plan, index, source, source_id).await? {
                        errors.push(format!(
                            "health_event_dose_links[{i}].medication_take_portable_id must be an as-needed dose"
                        ));
                    }
                }
            } else if let Some(person_db_id) = index.get("people", person) {
                match crate::models::care::health_events::links::verify_prn_take_eligibility(
                    db,
                    household_id,
                    person_db_id,
                    take_pid,
                )
                .await
                {
                    Ok(_) => {}
                    Err(OperationError::Validation { .. } | OperationError::NotFound) => {
                        errors.push(format!(
                            "health_event_dose_links[{i}].medication_take_portable_id is not an eligible as-needed dose"
                        ));
                    }
                    Err(other) => return Err(other),
                }
            }
        }
    }

    Ok(())
}
