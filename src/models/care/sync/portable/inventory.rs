use super::*;
use crate::models::care::stock_identity::ExactProductIdentity;

pub(super) struct Inventory {
    pub(super) medications: HashSet<i64>,
    pub(super) verified_takes: HashSet<i64>,
}

pub(super) async fn references(
    tenant: &TenantTransaction,
    format: PortableFormat,
    scheduled: HashMap<i64, i64>,
    assigned: HashMap<i64, i64>,
    takes: &[medication_take::Model],
    events: &[i64],
) -> Result<Inventory, OperationError> {
    let db = tenant.transaction();
    let mut medications: HashSet<_> = scheduled
        .values()
        .chain(assigned.values())
        .copied()
        .collect();
    if !events.is_empty() {
        let links = health_event_medication::Entity::find()
            .in_tenant(tenant.scope().household_id)
            .filter(health_event_medication::Column::HealthEventId.is_in(events.iter().copied()))
            .all(db)
            .await?;
        medications.extend(links.into_iter().filter_map(|row| row.medication_id));
    }
    let mut verified_takes = HashSet::new();
    if format == PortableFormat::V6 {
        let manager = access::can_manage_household(tenant);
        let selected = takes
            .iter()
            .filter_map(|take| take.taken_from_medication_id)
            .filter(|id| manager || medications.contains(id));
        let relevant: HashSet<_> = medications.iter().copied().chain(selected).collect();
        let inventory: HashMap<_, _> = access::medication_scope(tenant)
            .filter(medication::Column::Id.is_in(relevant))
            .all(db)
            .await?
            .into_iter()
            .map(|medicine| (medicine.id, medicine))
            .collect();
        for take in takes {
            let source = take
                .schedule_id
                .and_then(|id| scheduled.get(&id))
                .or_else(|| take.person_medication_id.and_then(|id| assigned.get(&id)));
            let (Some(source), Some(stock)) = (source, take.taken_from_medication_id) else {
                continue;
            };
            if *source == stock && take.recorded_alternate_stock.is_none() {
                verified_takes.insert(take.id);
                continue;
            }
            if let (Some(original), Some(fulfilled), Some(recorded)) = (
                inventory.get(source),
                inventory.get(&stock),
                take.recorded_alternate_stock.as_ref(),
            ) && let Some(product) = ExactProductIdentity::from_stock(fulfilled)
                && ExactProductIdentity::from_stock(original) == Some(product)
                && *recorded
                    == product.recorded_alternate(&original.portable_id, &fulfilled.portable_id)
            {
                medications.insert(stock);
                verified_takes.insert(take.id);
            }
        }
    }
    Ok(Inventory {
        medications,
        verified_takes,
    })
}

pub(crate) async fn check_submission(
    tenant: &TenantTransaction,
    format: PortableFormat,
) -> Result<(), OperationError> {
    super::super::lock(tenant).await?;
    crate::models::care::person_schedules::projection::refresh(tenant).await?;
    let household_id = tenant.scope().household_id;
    let db = tenant.transaction();
    let people: Vec<_> = export_people(tenant)
        .await?
        .into_iter()
        .map(|person| person.id)
        .collect();
    let scheduled: Vec<(i64, i64)> = schedule::Entity::find()
        .in_tenant(household_id)
        .filter(schedule::Column::PersonId.is_in(people.iter().copied()))
        .select_only()
        .columns([schedule::Column::Id, schedule::Column::MedicationId])
        .into_tuple()
        .all(db)
        .await?;
    let assigned: Vec<(i64, i64)> = person_medication::Entity::find()
        .in_tenant(household_id)
        .filter(person_medication::Column::PersonId.is_in(people.iter().copied()))
        .select_only()
        .columns([
            person_medication::Column::Id,
            person_medication::Column::MedicationId,
        ])
        .into_tuple()
        .all(db)
        .await?;
    let mut takes = Vec::new();
    let mut events = Vec::new();
    if format == PortableFormat::V6 {
        takes = medication_take::Entity::find()
            .in_tenant(household_id)
            .filter(medication_take::Column::RecordedAlternateStock.is_not_null())
            .filter(
                Condition::any()
                    .add(
                        medication_take::Column::ScheduleId
                            .is_in(scheduled.iter().map(|(id, _)| *id)),
                    )
                    .add(
                        medication_take::Column::PersonMedicationId
                            .is_in(assigned.iter().map(|(id, _)| *id)),
                    ),
            )
            .all(db)
            .await?;
        events = health_event::Entity::find()
            .in_tenant(household_id)
            .filter(health_event::Column::PersonId.is_in(people))
            .select_only()
            .column(health_event::Column::Id)
            .into_tuple()
            .all(db)
            .await?;
    }
    let inventory = references(
        tenant,
        format,
        scheduled.into_iter().collect(),
        assigned.into_iter().collect(),
        &takes,
        &events,
    )
    .await?;
    crate::models::care::medications::allocations::ensure_exportable(tenant, &inventory.medications)
        .await
}
