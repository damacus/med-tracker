use super::links::{RecordLink, SourceKind, source_link};
use super::*;
use crate::models::entities::schedule;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

pub(crate) async fn authorized(
    tenant: &TenantTransaction,
    plan: &ImportPlan,
    index: &ExistingIndex,
    declarations: &PreparedDeclarations,
    today: NaiveDate,
) -> Result<bool, OperationError> {
    let manager = crate::models::access::can_manage_household(tenant);
    if !manager && !plan.rows("locations").is_empty() {
        return Ok(false);
    }
    let mut manageable_ids: HashSet<i64> = crate::models::access::people_with_access(
        tenant,
        crate::models::access::PersonAccess::Manage,
    )
    .await?
    .into_iter()
    .map(|person| person.id)
    .collect();
    manageable_ids.extend(
        crate::models::care::guardian_declarations::import_manageable_subjects(tenant, today)
            .await?,
    );
    let mut referenced_people = HashSet::new();
    for kind in [
        "people",
        "schedules",
        "person_medications",
        "notification_preferences",
        "health_events",
        "conditions",
        "measurements",
        "health_event_entries",
        "health_event_conditions",
        "health_event_relations",
        "health_event_dose_links",
    ] {
        for row in plan.rows(kind) {
            let field = if kind == "people" {
                "portable_id"
            } else {
                RecordLink::Person.field()
            };
            if let Some(person) = row[field].as_str() {
                referenced_people.insert(person.to_owned());
            }
            if let Some(person) = row["portable_id"]
                .as_str()
                .and_then(|id| index.owner(kind, id))
            {
                referenced_people.insert(person.to_owned());
            }
        }
    }
    for kind in [
        "medication_takes",
        "medication_pause_periods",
        "dose_occurrences",
    ] {
        for row in plan.rows(kind) {
            if let Some(person) = row["portable_id"]
                .as_str()
                .and_then(|id| index.owner(kind, id))
            {
                referenced_people.insert(person.to_owned());
            }
            let Some((source, source_id)) = source_link(row) else {
                return Ok(false);
            };
            let source_kind = source.target();
            if let Some(person) = index.owner(source_kind, source_id) {
                referenced_people.insert(person.to_owned());
            }
            if let Some(person) = plan
                .row(source_kind, source_id)
                .and_then(|source| source[RecordLink::Person.field()].as_str())
            {
                referenced_people.insert(person.to_owned());
            }
        }
    }
    if (!manager && referenced_people.is_empty())
        || referenced_people.iter().any(|portable_id| {
            !declarations.contains(portable_id)
                && index
                    .get("people", portable_id)
                    .is_none_or(|id| !manageable_ids.contains(&id))
        })
    {
        return Ok(false);
    }
    for reading in &plan.measurements {
        if index.get("people", &reading.person).is_some() {
            match crate::models::care::measurements::store::authorize_write(tenant, &reading.person)
                .await
            {
                Ok(()) => {}
                Err(OperationError::Forbidden | OperationError::NotFound) => return Ok(false),
                Err(error) => return Err(error),
            }
        }
    }
    // Every take restored onto a still-linked canonical source mints its
    // immutable evidence and safety index; that application requires the
    // current person/guardian clinical authority in addition to the household
    // import permission checked above.
    for row in plan.rows("medication_takes") {
        let Some((SourceKind::Schedule, source_id)) = source_link(row) else {
            continue;
        };
        let Some(schedule_id) = index.get(SourceKind::Schedule.target(), source_id) else {
            continue;
        };
        if let Some(source) = schedule::Entity::find_by_id(schedule_id)
            .filter(schedule::Column::HouseholdId.eq(tenant.scope().household_id))
            .filter(schedule::Column::PersonScheduleId.is_not_null())
            .filter(schedule::Column::CanonicalOrigin.eq(true))
            .filter(schedule::Column::ExecutionEndedAt.is_null())
            .one(tenant.transaction())
            .await?
            && !super::super::person_schedules::sharing::clinical_authority(
                tenant.transaction(),
                crate::models::ids::PersonId::from_database(source.person_id),
            )
            .await?
        {
            return Ok(false);
        }
    }
    if manager {
        return Ok(true);
    }
    let incoming_linked_medications: HashSet<String> = ["schedules", "person_medications"]
        .iter()
        .flat_map(|kind| {
            plan.rows(kind).iter().filter_map(|row| {
                let person_id = row[RecordLink::Person.field()].as_str()?;
                if !referenced_people.contains(person_id) {
                    return None;
                }
                row[RecordLink::Medication.field()]
                    .as_str()
                    .map(str::to_owned)
            })
        })
        .collect();
    let mut existing_authorized_medications = HashSet::new();
    for kind in ["schedules", "person_medications"] {
        if let (Some(owners), Some(medications)) =
            (index.owners.get(kind), index.source_medications.get(kind))
        {
            for (source_id, owner) in owners {
                if index
                    .get("people", owner)
                    .is_some_and(|id| manageable_ids.contains(&id))
                    && let Some(medication) = medications.get(source_id)
                {
                    existing_authorized_medications.insert(medication.clone());
                }
            }
        }
    }
    let existing_medications: HashSet<String> = index
        .ids
        .get("medications")
        .map(|ids| ids.keys().cloned().collect())
        .unwrap_or_default();
    let planned_new_medications: HashSet<String> = plan
        .rows("medications")
        .iter()
        .filter_map(|row| row["portable_id"].as_str())
        .filter(|id| {
            !existing_medications.contains(*id) && incoming_linked_medications.contains(*id)
        })
        .map(str::to_owned)
        .collect();
    let target_allowed = |id: &str| {
        delegated_medication_target_allowed(
            id,
            &existing_authorized_medications,
            &planned_new_medications,
            &existing_medications,
        )
    };
    let unauthorized = ["schedules", "person_medications"].iter().any(|kind| {
        plan.rows(kind).iter().any(|row| {
            row[RecordLink::Medication.field()]
                .as_str()
                .is_none_or(|id| !target_allowed(id))
        })
    }) || plan.rows("medications").iter().any(|row| {
        row["portable_id"]
            .as_str()
            .is_none_or(|id| !target_allowed(id))
    }) || plan.rows("dosage_options").iter().any(|row| {
        let Some(target) = row[RecordLink::Medication.field()].as_str() else {
            return true;
        };
        let existing_parent = row["portable_id"]
            .as_str()
            .and_then(|id| index.dosage_medications.get(id).map(String::as_str));
        !delegated_dosage_write_allowed(
            existing_parent,
            target,
            &existing_authorized_medications,
            &planned_new_medications,
            &existing_medications,
        )
    });
    Ok(!unauthorized)
}

fn delegated_medication_target_allowed(
    target: &str,
    existing_authorized: &HashSet<String>,
    planned_new: &HashSet<String>,
    existing: &HashSet<String>,
) -> bool {
    if existing.contains(target) {
        existing_authorized.contains(target)
    } else {
        planned_new.contains(target)
    }
}

fn delegated_dosage_write_allowed(
    current_parent: Option<&str>,
    target: &str,
    existing_authorized: &HashSet<String>,
    planned_new: &HashSet<String>,
    existing: &HashSet<String>,
) -> bool {
    current_parent.is_none_or(|parent| existing_authorized.contains(parent))
        && delegated_medication_target_allowed(target, existing_authorized, planned_new, existing)
}

#[cfg(test)]
mod tests {
    use super::{delegated_dosage_write_allowed, delegated_medication_target_allowed};
    use std::collections::HashSet;

    #[test]
    fn delegated_import_cannot_bootstrap_existing_medication_or_reparent_dosage() {
        let authorized: HashSet<String> = ["managed-med".to_owned()].into();
        let planned_new: HashSet<String> = ["new-med".to_owned()].into();
        let existing: HashSet<String> = ["managed-med".to_owned(), "other-med".to_owned()].into();

        assert!(!delegated_medication_target_allowed(
            "other-med",
            &authorized,
            &planned_new,
            &existing
        ));
        assert!(delegated_medication_target_allowed(
            "managed-med",
            &authorized,
            &planned_new,
            &existing
        ));
        assert!(delegated_medication_target_allowed(
            "new-med",
            &authorized,
            &planned_new,
            &existing
        ));
        assert!(!delegated_medication_target_allowed(
            "unplanned-new-med",
            &authorized,
            &planned_new,
            &existing
        ));
        assert!(!delegated_medication_target_allowed(
            "managed-med",
            &HashSet::new(),
            &planned_new,
            &existing
        ));
        assert!(!delegated_dosage_write_allowed(
            Some("other-med"),
            "managed-med",
            &authorized,
            &planned_new,
            &existing
        ));
        assert!(delegated_dosage_write_allowed(
            Some("managed-med"),
            "managed-med",
            &authorized,
            &planned_new,
            &existing
        ));
        assert!(!delegated_dosage_write_allowed(
            None,
            "other-med",
            &authorized,
            &planned_new,
            &existing
        ));
        assert!(delegated_dosage_write_allowed(
            None,
            "new-med",
            &authorized,
            &planned_new,
            &existing
        ));
    }
}
