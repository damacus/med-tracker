use super::*;
use crate::models::care::conditions as condition_domain;
use crate::models::care::health_events::entries as entry_domain;
use crate::models::entities::{
    condition, health_event_condition, health_event_dose_link, health_event_entry,
    health_event_relation, location, membership, notification_preference,
};
use chrono::NaiveDateTime;
use loco_rs::model::TenantQueryExt;
use sea_orm::{Condition, QueryTrait};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PortableFormat {
    V1,
    V2,
    V3,
    V4,
    V5,
    V6,
}

impl PortableFormat {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "medtracker.portable.v1" => Some(Self::V1),
            "medtracker.portable.v2" => Some(Self::V2),
            "medtracker.portable.v3" => Some(Self::V3),
            "medtracker.portable.v4" => Some(Self::V4),
            "medtracker.portable.v5" => Some(Self::V5),
            "medtracker.portable.v6" => Some(Self::V6),
            _ => None,
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::V1 => "medtracker.portable.v1",
            Self::V2 => "medtracker.portable.v2",
            Self::V3 => "medtracker.portable.v3",
            Self::V4 => "medtracker.portable.v4",
            Self::V5 => "medtracker.portable.v5",
            Self::V6 => "medtracker.portable.v6",
        }
    }

    pub(crate) const fn includes_extended_records(self) -> bool {
        matches!(self, Self::V2 | Self::V3 | Self::V4 | Self::V5 | Self::V6)
    }

    pub(crate) const fn includes_episode_graph(self) -> bool {
        matches!(self, Self::V3 | Self::V4 | Self::V5 | Self::V6)
    }

    pub(crate) const fn includes_measurements(self) -> bool {
        matches!(self, Self::V4 | Self::V5 | Self::V6)
    }

    pub(crate) const fn includes_care_actions(self) -> bool {
        matches!(self, Self::V5 | Self::V6)
    }

    pub(crate) const fn includes_person_locations(self) -> bool {
        matches!(self, Self::V1 | Self::V2)
    }
}

fn representation_etag(value: &Value) -> String {
    let mut value = value.clone();
    value.sort_all_objects();
    format!(
        "\"{}\"",
        hex::encode(Sha256::digest(value.to_string().as_bytes()))
    )
}
fn timestamp(value: NaiveDateTime) -> String {
    value
        .and_utc()
        .to_rfc3339_opts(chrono::SecondsFormat::Micros, true)
}

fn identity(portable_id: &str, updated_at: NaiveDateTime) -> Value {
    let mut value = json!({"portable_id": portable_id, "updated_at": timestamp(updated_at)});
    value["etag"] = json!(representation_etag(&value));
    value
}

fn merge(mut identity: Value, fields: Value) -> Value {
    if let (Some(target), Some(source)) = (identity.as_object_mut(), fields.as_object()) {
        target.extend(source.clone());
    }
    identity
}

pub(super) fn occurrence_value(
    row: &dose_occurrence::Model,
    source_type: &str,
    source_portable_id: Option<&str>,
    take_portable_id: Option<&str>,
) -> Value {
    merge(
        identity(&row.portable_id, row.updated_at),
        json!({
            "source_type": source_type, "source_portable_id": source_portable_id,
            "window_starts_on": row.window_starts_on.to_string(),
            "window_ends_on": row.window_ends_on.map(|date| date.to_string()).unwrap_or_else(|| row.window_starts_on.to_string()),
            "position": row.position, "scheduled_at": row.scheduled_at.map(timestamp),
            "outcome": row.outcome, "reason": row.reason, "note": row.note,
            "resolved_at": row.resolved_at.map(timestamp),
            "medication_take_portable_id": take_portable_id,
        }),
    )
}

fn person_type(value: i32) -> &'static str {
    match value {
        1 => "minor",
        2 => "dependent_adult",
        _ => "adult",
    }
}

fn cycle(value: i32) -> &'static str {
    match value {
        1 => "weekly",
        2 => "monthly",
        _ => "daily",
    }
}

fn schedule_type(value: i32) -> &'static str {
    match value {
        1 => "multiple_daily",
        2 => "weekly",
        3 => "specific_dates",
        4 => "prn",
        5 => "tapering",
        6 => "every_other_day",
        _ => "daily",
    }
}

fn event_kind(value: i32) -> &'static str {
    if value == 1 {
        "suspected_side_effect"
    } else {
        "illness"
    }
}

fn severity(value: Option<i32>) -> Option<&'static str> {
    value.map(|value| match value {
        1 => "moderate",
        2 => "severe",
        _ => "mild",
    })
}

pub(super) async fn visible_people(
    tenant: &TenantTransaction,
) -> Result<Vec<person::Model>, OperationError> {
    let query =
        crate::models::access::person_queries::household_participants(tenant.scope().household_id)
            .order_by_asc(person::Column::Id);
    let query = if access::can_manage_household(tenant) {
        query
    } else {
        query.filter(
            person::Column::Id.in_subquery(access::participating_people(tenant.membership())),
        )
    };
    Ok(query.all(tenant.transaction()).await?)
}
pub(super) fn occurrence_etag(row: &dose_occurrence::Model) -> String {
    crate::models::care::dose_occurrences::record_etag(row)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum HealthEventContent {
    Legacy,
    Journal,
    Detailed { care_actions: bool },
}

pub(super) async fn payload(
    tenant: &TenantTransaction,
    zone: chrono_tz::Tz,
    include_details: bool,
    include_care_actions: bool,
) -> Result<AppliedBatch, OperationError> {
    scoped_payload(
        tenant,
        zone,
        false,
        false,
        PortableFormat::V2,
        Some(if include_details {
            HealthEventContent::Detailed {
                care_actions: include_care_actions,
            }
        } else {
            HealthEventContent::Legacy
        }),
        false,
    )
    .await
}

pub(crate) async fn export_payload(
    tenant: &TenantTransaction,
    zone: chrono_tz::Tz,
) -> Result<AppliedBatch, OperationError> {
    scoped_payload(
        tenant,
        zone,
        true,
        true,
        PortableFormat::V2,
        Some(HealthEventContent::Journal),
        true,
    )
    .await
}

pub(crate) async fn api_export_payload(
    tenant: &TenantTransaction,
    zone: chrono_tz::Tz,
    format: PortableFormat,
    include_health_events: bool,
) -> Result<AppliedBatch, OperationError> {
    scoped_payload(
        tenant,
        zone,
        true,
        false,
        format,
        include_health_events.then_some(HealthEventContent::Journal),
        true,
    )
    .await
}

pub(crate) async fn mobile_payload(
    tenant: &TenantTransaction,
    zone: chrono_tz::Tz,
) -> Result<AppliedBatch, OperationError> {
    scoped_payload(
        tenant,
        zone,
        true,
        false,
        PortableFormat::V1,
        Some(HealthEventContent::Legacy),
        false,
    )
    .await
}

pub(crate) async fn bundle_payload(
    tenant: &TenantTransaction,
    zone: chrono_tz::Tz,
    format: PortableFormat,
) -> Result<AppliedBatch, OperationError> {
    api_export_payload(tenant, zone, format, format.includes_episode_graph()).await
}

pub(crate) async fn ensure_bundle_stock_exportable(
    tenant: &TenantTransaction,
) -> Result<(), OperationError> {
    super::lock(tenant).await?;
    super::super::person_schedules::projection::refresh(tenant).await?;
    let household_id = tenant.scope().household_id;
    let db = tenant.transaction();
    let people: Vec<i64> = export_people(tenant)
        .await?
        .into_iter()
        .map(|person| person.id)
        .collect();
    let scheduled: Vec<i64> = schedule::Entity::find()
        .in_tenant(household_id)
        .filter(schedule::Column::PersonId.is_in(people.iter().copied()))
        .select_only()
        .column(schedule::Column::MedicationId)
        .into_tuple()
        .all(db)
        .await?;
    let assigned: Vec<i64> = person_medication::Entity::find()
        .in_tenant(household_id)
        .filter(person_medication::Column::PersonId.is_in(people))
        .select_only()
        .column(person_medication::Column::MedicationId)
        .into_tuple()
        .all(db)
        .await?;
    super::super::medications::allocations::ensure_exportable(
        tenant,
        &scheduled.into_iter().chain(assigned).collect(),
    )
    .await
}

async fn scoped_payload(
    tenant: &TenantTransaction,
    zone: chrono_tz::Tz,
    exporting: bool,
    household_wide: bool,
    format: PortableFormat,
    health_event_content: Option<HealthEventContent>,
    require_exportable_stock: bool,
) -> Result<AppliedBatch, OperationError> {
    super::super::person_schedules::projection::refresh(tenant).await?;
    let db = tenant.transaction();
    let household_id = tenant.scope().household_id;
    let people = if exporting {
        export_people(tenant).await?
    } else {
        visible_people(tenant).await?
    };
    let person_ids: Vec<i64> = people.iter().map(|person| person.id).collect();
    let schedules = schedule::Entity::find()
        .in_tenant(household_id)
        .filter(schedule::Column::PersonId.is_in(person_ids.clone()))
        .order_by_asc(schedule::Column::Id)
        .all(db)
        .await?;
    let assignments = person_medication::Entity::find()
        .in_tenant(household_id)
        .filter(person_medication::Column::PersonId.is_in(person_ids.clone()))
        .order_by_asc(person_medication::Column::Id)
        .all(db)
        .await?;
    let schedule_ids: HashSet<i64> = schedules.iter().map(|row| row.id).collect();
    let assignment_ids: HashSet<i64> = assignments.iter().map(|row| row.id).collect();
    let sources = Condition::any()
        .add(
            medication_take::Column::ScheduleId
                .is_in(schedule_ids.iter().copied().collect::<Vec<_>>()),
        )
        .add(
            medication_take::Column::PersonMedicationId
                .is_in(assignment_ids.iter().copied().collect::<Vec<_>>()),
        );
    let takes = medication_take::Entity::find()
        .in_tenant(household_id)
        .filter(sources)
        .order_by_asc(medication_take::Column::Id)
        .all(db)
        .await?;
    let health = if health_event_content.is_some() {
        health_event::Entity::find()
            .in_tenant(household_id)
            .filter(health_event::Column::PersonId.is_in(person_ids.clone()))
            .order_by_asc(health_event::Column::Id)
            .all(db)
            .await?
    } else {
        Vec::new()
    };
    let include_med2 = format.includes_episode_graph()
        || matches!(
            health_event_content,
            Some(HealthEventContent::Detailed { .. })
        );
    let conditions_rows = if include_med2 {
        condition::Entity::find()
            .in_tenant(household_id)
            .filter(condition::Column::PersonId.is_in(person_ids.clone()))
            .order_by_asc(condition::Column::Id)
            .all(db)
            .await?
    } else {
        Vec::new()
    };
    let health_ids: Vec<i64> = health.iter().map(|h| h.id).collect();
    let entry_rows = if include_med2 && !health_ids.is_empty() {
        health_event_entry::Entity::find()
            .in_tenant(household_id)
            .filter(health_event_entry::Column::HealthEventId.is_in(health_ids.clone()))
            .order_by_asc(health_event_entry::Column::Id)
            .all(db)
            .await?
    } else {
        Vec::new()
    };
    let event_cond_rows = if include_med2 && !health_ids.is_empty() {
        health_event_condition::Entity::find()
            .in_tenant(household_id)
            .filter(health_event_condition::Column::HealthEventId.is_in(health_ids.clone()))
            .order_by_asc(health_event_condition::Column::Id)
            .all(db)
            .await?
    } else {
        Vec::new()
    };
    let event_rel_rows = if include_med2 && !health_ids.is_empty() {
        health_event_relation::Entity::find()
            .in_tenant(household_id)
            .filter(health_event_relation::Column::HealthEventId.is_in(health_ids.clone()))
            .filter(health_event_relation::Column::RelatedHealthEventId.is_in(health_ids.clone()))
            .order_by_asc(health_event_relation::Column::Id)
            .all(db)
            .await?
    } else {
        Vec::new()
    };
    let event_dose_link_rows = if include_med2 && !health_ids.is_empty() {
        health_event_dose_link::Entity::find()
            .in_tenant(household_id)
            .filter(health_event_dose_link::Column::HealthEventId.is_in(health_ids))
            .order_by_asc(health_event_dose_link::Column::Id)
            .all(db)
            .await?
    } else {
        Vec::new()
    };
    let medication_ids = if exporting && !(household_wide && access::can_manage_household(tenant)) {
        let mut referenced: HashSet<i64> = schedules
            .iter()
            .map(|row| row.medication_id)
            .chain(assignments.iter().map(|row| row.medication_id))
            .collect();
        if format == PortableFormat::V6 && access::can_manage_household(tenant) {
            let fulfilled = takes.iter().filter_map(|row| row.taken_from_medication_id);
            let visible: Vec<i64> = access::medication_scope(tenant)
                .filter(medication::Column::Id.is_in(fulfilled))
                .select_only()
                .column(medication::Column::Id)
                .into_tuple()
                .all(db)
                .await?;
            referenced.extend(visible);
        }
        if health_event_content.is_some() {
            let health_links = health_event_medication::Entity::find()
                .in_tenant(household_id)
                .filter(
                    health_event_medication::Column::HealthEventId
                        .is_in(health.iter().map(|row| row.id).collect::<Vec<_>>()),
                )
                .all(db)
                .await?;
            referenced.extend(health_links.iter().filter_map(|row| row.medication_id));
        }
        referenced
    } else {
        super::reading::visible_medication_ids(db, tenant).await?
    };
    if require_exportable_stock {
        super::super::medications::allocations::ensure_exportable(tenant, &medication_ids).await?;
    }
    let medications = medication::Entity::find()
        .in_tenant(household_id)
        .filter(medication::Column::Id.is_in(medication_ids.iter().copied().collect::<Vec<_>>()))
        .order_by_asc(medication::Column::Id)
        .all(db)
        .await?;
    let dosages = dosage::Entity::find()
        .in_tenant(household_id)
        .filter(
            dosage::Column::MedicationId.is_in(medication_ids.iter().copied().collect::<Vec<_>>()),
        )
        .order_by_asc(dosage::Column::Id)
        .all(db)
        .await?;
    let mut location_ids: HashSet<i64> = medications
        .iter()
        .map(|row| row.location_id)
        .chain(takes.iter().filter_map(|row| row.taken_from_location_id))
        .collect();
    location_ids.retain(|id| *id > 0);
    let locations_query = location::Entity::find().in_tenant(household_id);
    let locations_query = if exporting && household_wide && access::can_manage_household(tenant) {
        locations_query
    } else {
        locations_query
            .filter(location::Column::Id.is_in(location_ids.iter().copied().collect::<Vec<_>>()))
    };
    let locations = locations_query
        .order_by_asc(location::Column::Id)
        .all(db)
        .await?;
    let preferences = notification_preference::Entity::find()
        .in_tenant(household_id)
        .filter(notification_preference::Column::PersonId.is_in(person_ids.iter().copied()))
        .order_by_asc(notification_preference::Column::Id)
        .all(db)
        .await?;
    let v2 = format.includes_extended_records();
    let periods = if v2 {
        pause_period::Entity::find()
            .in_tenant(household_id)
            .filter(
                Condition::any()
                    .add(
                        pause_period::Column::ScheduleId
                            .is_in(schedule_ids.iter().copied().collect::<Vec<_>>()),
                    )
                    .add(
                        pause_period::Column::PersonMedicationId
                            .is_in(assignment_ids.iter().copied().collect::<Vec<_>>()),
                    ),
            )
            .order_by_asc(pause_period::Column::Id)
            .all(db)
            .await?
    } else {
        Vec::new()
    };
    let occurrences = if v2 {
        dose_occurrence::Entity::find()
            .in_tenant(household_id)
            .filter(
                Condition::any()
                    .add(
                        dose_occurrence::Column::ScheduleId
                            .is_in(schedule_ids.iter().copied().collect::<Vec<_>>()),
                    )
                    .add(
                        dose_occurrence::Column::PersonMedicationId
                            .is_in(assignment_ids.iter().copied().collect::<Vec<_>>()),
                    ),
            )
            .order_by_asc(dose_occurrence::Column::Id)
            .all(db)
            .await?
    } else {
        Vec::new()
    };
    let actor_membership_ids: HashSet<i64> = periods
        .iter()
        .flat_map(|row| [row.recorded_by_membership_id, row.resumed_by_membership_id])
        .flatten()
        .collect();
    let actor_memberships = membership::Entity::find()
        .in_tenant(household_id)
        .filter(membership::Column::Id.is_in(actor_membership_ids.into_iter().collect::<Vec<_>>()))
        .all(db)
        .await?;
    let actor_person_ids: HashSet<i64> =
        actor_memberships.iter().map(|row| row.person_id).collect();
    let actor_people = crate::models::access::person_queries::household_participants(household_id)
        .filter(person::Column::Id.is_in(actor_person_ids.into_iter().collect::<Vec<_>>()))
        .all(db)
        .await?;
    let actor_person_ids_by_id: HashMap<i64, &str> = actor_people
        .iter()
        .map(|row| (row.id, row.portable_id.as_str()))
        .collect();
    let actor_by_membership: HashMap<i64, &str> = actor_memberships
        .iter()
        .filter_map(|row| Some((row.id, actor_person_ids_by_id.get(&row.person_id).copied()?)))
        .collect();

    let person_ids_by_id: HashMap<i64, &str> = people
        .iter()
        .map(|row| (row.id, row.portable_id.as_str()))
        .collect();
    let medication_ids_by_id: HashMap<i64, &str> = medications
        .iter()
        .map(|row| (row.id, row.portable_id.as_str()))
        .collect();
    let location_ids_by_id: HashMap<i64, &str> = locations
        .iter()
        .map(|row| (row.id, row.portable_id.as_str()))
        .collect();
    let dosage_ids_by_id: HashMap<i64, &str> = dosages
        .iter()
        .map(|row| (row.id, row.portable_id.as_str()))
        .collect();
    let source_ids: HashMap<i64, &str> = schedules
        .iter()
        .map(|row| (row.id, row.portable_id.as_str()))
        .collect();
    let assignment_source_ids: HashMap<i64, &str> = assignments
        .iter()
        .map(|row| (row.id, row.portable_id.as_str()))
        .collect();
    let take_ids_by_id: HashMap<i64, &str> = takes
        .iter()
        .map(|row| (row.id, row.portable_id.as_str()))
        .collect();
    let preference_ids: HashMap<i64, &str> = preferences
        .iter()
        .map(|row| (row.person_id, row.portable_id.as_str()))
        .collect();
    let canonical_health = health_events::values(db, &health).await?;

    let slot_profiles = if format.includes_extended_records() {
        super::super::dose_slots::portable::profiles(db, &person_ids).await?
    } else {
        HashMap::new()
    };
    let people_values: Vec<Value> = people.iter().map(|row| {
        let mut fields = json!({
        "name": row.name, "email": row.email, "date_of_birth": row.date_of_birth.map(|date| date.to_string()),
        "person_type": person_type(row.person_type), "has_capacity": row.has_capacity,
        "notification_preference_portable_id": preference_ids.get(&row.id),
        });
        if format.includes_person_locations() {
            fields["location_portable_ids"] = json!([]);
        }
        if let Some(slots)=slot_profiles.get(&row.id) { fields["dose_slot_times"]=slots.clone(); }
        merge(identity(&row.portable_id, row.updated_at), fields)
    }).collect();
    let location_values: Vec<Value> = locations
        .iter()
        .map(|row| {
            merge(
                identity(&row.portable_id, row.updated_at),
                json!({
                    "name": row.name, "description": row.description,
                }),
            )
        })
        .collect();
    let medication_values: Vec<Value> = medications.iter().map(|row| merge(identity(&row.portable_id, row.updated_at), json!({
        "location_portable_id": location_ids_by_id.get(&row.location_id), "name": row.name,
        "friendly_name": row.friendly_name, "category": row.category, "description": row.description,
        "dose_amount": row.dose_amount, "dose_unit": row.dose_unit,
        "default_schedule_type": schedule_type(row.default_schedule_type),
        "current_supply": row.current_supply.map(|value| medications::decimal_string(value.to_string())),
        "reorder_threshold": medications::decimal_string(row.reorder_threshold.to_string()),
        "barcode": row.barcode, "dmd_code": row.dmd_code, "dmd_system": row.dmd_system,
        "dmd_concept_class": row.dmd_concept_class,
    }))).collect();
    let dosage_values: Vec<Value> = dosages.iter().map(|row| merge(identity(&row.portable_id, row.updated_at), json!({
        "medication_portable_id": medication_ids_by_id.get(&row.medication_id),
        "amount": medications::decimal_string(row.amount.to_string()),
        "unit": row.unit, "frequency": row.frequency, "description": row.description,
        "default_for_adults": row.default_for_adults, "default_for_children": row.default_for_children,
        "default_max_daily_doses": row.default_max_daily_doses,
        "default_min_hours_between_doses": medications::decimal_string(row.default_min_hours_between_doses.to_string()),
        "default_dose_cycle": cycle(row.default_dose_cycle),
        "current_supply": row.current_supply.map(|value| medications::decimal_string(value.to_string())),
        "reorder_threshold": row.reorder_threshold.map(|value| medications::decimal_string(value.to_string())),
    }))).collect();
    let mut schedule_values: Vec<Value> = schedules.iter().map(|row| merge(identity(&row.portable_id, row.updated_at), json!({
        "source_dosage_option_portable_id": row.source_dosage_option_id.and_then(|id| dosage_ids_by_id.get(&id)),
        "retired_at": row.retired_at.map(timestamp), "person_portable_id": person_ids_by_id.get(&row.person_id),
        "medication_portable_id": medication_ids_by_id.get(&row.medication_id),
        "dose_amount": row.dose_amount.map(|value| medications::decimal_string(value.to_string())),
        "dose_unit": row.dose_unit, "frequency": row.frequency, "dose_cycle": row.dose_cycle.map(cycle),
        "max_daily_doses": row.max_daily_doses, "min_hours_between_doses": row.min_hours_between_doses,
        "schedule_type": schedule_type(row.schedule_type), "schedule_config": row.schedule_config,
        "start_date": row.start_date.map(|date| date.to_string()), "end_date": row.end_date.map(|date| date.to_string()),
        "active": row.active, "notes": row.notes,
    }))).collect();
    if format.includes_extended_records() {
        let timing = super::super::dose_slots::history::History::load(
            db,
            &schedules.iter().collect::<Vec<_>>(),
        )
        .await?;
        for (fields, row) in schedule_values.iter_mut().zip(&schedules) {
            let history = timing.snapshots(row)?;
            if !history.is_empty() || row.schedule_config.get("dose_slots").is_some() {
                fields["origin_time_zone"] = json!(
                    super::super::person_schedules::execution_zone(
                        row,
                        super::super::doses::app_zone(tenant.settings())
                    )
                    .name()
                );
            }
            if !history.is_empty() {
                fields["slot_timing_history"] = json!(history);
            }
        }
    } else {
        for fields in &mut schedule_values {
            if let Some((config, maximum)) =
                super::super::dose_slots::portable::v1_schedule_projection(
                    &fields["schedule_config"],
                    &fields["max_daily_doses"],
                )
            {
                fields["schedule_config"] = config;
                fields["max_daily_doses"] = maximum;
            }
        }
    }
    let assignment_values: Vec<Value> = assignments.iter().map(|row| merge(identity(&row.portable_id, row.updated_at), json!({
        "source_dosage_option_portable_id": row.source_dosage_option_id.and_then(|id| dosage_ids_by_id.get(&id)),
        "retired_at": row.retired_at.map(timestamp), "person_portable_id": person_ids_by_id.get(&row.person_id),
        "medication_portable_id": medication_ids_by_id.get(&row.medication_id),
        "dose_amount": row.dose_amount.map(|value| medications::decimal_string(value.to_string())),
        "dose_unit": row.dose_unit, "dose_cycle": row.dose_cycle.map(cycle),
        "max_daily_doses": row.max_daily_doses, "min_hours_between_doses": row.min_hours_between_doses,
        "administration_kind": if row.administration_kind == 1 { "as_needed" } else { "routine" },
        "active": row.active, "notes": row.notes, "position": row.position,
    }))).collect();
    let take_values: Vec<Value> = takes.iter().map(|row| {
        let (source_type, source_id) = if let Some(id) = row.schedule_id {
            ("schedule", source_ids.get(&id))
        } else { ("person_medication", row.person_medication_id.and_then(|id| assignment_source_ids.get(&id))) };
        let mut fields = identity(&row.portable_id, row.updated_at);
        if exporting && format == PortableFormat::V6 {
            fields["recorded_medication_name"] = json!(row.recorded_medication_name);
        }
        merge(fields, json!({
            "client_uuid": row.client_uuid, "source_type": source_type, "source_portable_id": source_id,
            "taken_at": row.taken_at.map(timestamp),
            "dose_amount": row.dose_amount.map(|value| medications::decimal_string(value.to_string())),
            "dose_unit": row.dose_unit,
            "historical_entry": row.historical_entry,
            "taken_from_medication_portable_id": row.taken_from_medication_id.and_then(|id| medication_ids_by_id.get(&id)),
            "taken_from_location_portable_id": row.taken_from_location_id.and_then(|id| location_ids_by_id.get(&id)),
        }))
    }).collect();
    let preference_values: Vec<Value> = preferences.iter().map(|row| merge(identity(&row.portable_id, row.updated_at), json!({
        "person_portable_id": person_ids_by_id.get(&row.person_id), "enabled": row.enabled,
        "dose_due_enabled": row.dose_due_enabled, "missed_dose_enabled": row.missed_dose_enabled,
        "low_stock_enabled": row.low_stock_enabled, "private_text_enabled": row.private_text_enabled,
        "morning_time": row.morning_time.map(|time| time.format("%H:%M:%S").to_string()),
        "afternoon_time": row.afternoon_time.map(|time| time.format("%H:%M:%S").to_string()),
        "evening_time": row.evening_time.map(|time| time.format("%H:%M:%S").to_string()),
        "night_time": row.night_time.map(|time| time.format("%H:%M:%S").to_string()),
        "schedule_reminder_overrides": row.schedule_reminder_overrides,
    }))).collect();
    let mut records = json!({
        "people": people_values, "locations": location_values, "medications": medication_values,
        "dosage_options": dosage_values, "schedules": schedule_values,
        "person_medications": assignment_values, "medication_takes": take_values,
        "notification_preferences": preference_values,
    });
    if health_event_content.is_some() {
        records["health_events"] = Value::Array(health.iter().zip(&canonical_health).map(|(row, event)| {
            let mut fields = json!({
                "person_portable_id": person_ids_by_id.get(&row.person_id), "event_kind": event_kind(row.event_kind),
                "severity": severity(row.severity), "title": row.title, "notes": row.notes,
                "started_on": row.started_on.to_string(), "ended_on": row.ended_on.map(|date| date.to_string()),
                "medication_portable_ids": event.medication_portable_ids,
            });
            if include_med2 {
                fields["started_time"] = json!(event.started_time);
                fields["ended_time"] = json!(event.ended_time);
                fields["time_zone"] = json!(event.time_zone);
                fields["ongoing"] = json!(event.ongoing);
                fields["tags"] = json!(event.tags);
                fields["clinician_name"] = json!(event.clinician_name);
                fields["practice_name"] = json!(event.practice_name);
                fields["source"] = json!(event.source);
                fields["action_taken"] = json!(event.action_taken);
                fields["medical_help_sought"] = json!(event.medical_help_sought);
            } else if health_event_content == Some(HealthEventContent::Journal) {
                let entries = event.legacy_journal();
                if !entries.is_empty() {
                    fields["entries"] = json!(entries);
                }
            }
            merge(identity(&row.portable_id, row.updated_at), fields)
        }).collect());
    }
    let condition_views = if include_med2 {
        condition_domain::values(db, &conditions_rows).await?
    } else {
        Vec::new()
    };
    let entry_views = if include_med2 {
        entry_domain::values(db, &entry_rows).await?
    } else {
        Vec::new()
    };
    if include_med2 {
        let health_pid_by_id: HashMap<i64, &str> = health
            .iter()
            .map(|h| (h.id, h.portable_id.as_str()))
            .collect();
        let cond_pid_by_id: HashMap<i64, &str> = conditions_rows
            .iter()
            .map(|c| (c.id, c.portable_id.as_str()))
            .collect();
        let entry_pid_by_id: HashMap<i64, &str> = entry_rows
            .iter()
            .map(|e| (e.id, e.portable_id.as_str()))
            .collect();

        records["conditions"] = json!(conditions_rows.iter().map(|row| {
            let mut fields = identity(&row.portable_id, row.updated_at);
            if exporting || row.diagnostic_source.is_some() {
                fields["diagnostic_source"] = json!(row.diagnostic_source);
            }
            if exporting || row.consulted_on.is_some() {
                fields["consulted_on"] = json!(row.consulted_on);
            }
            if exporting || row.service_type.is_some() {
                fields["service_type"] = json!(row.service_type);
            }
            merge(fields, json!({
            "person_portable_id": person_ids_by_id.get(&row.person_id),
            "title": row.title,
            "activity_status": crate::views::conditions::ConditionActivityStatus::from_db(row.activity_status).as_str(),
            "certainty": crate::views::conditions::ConditionCertainty::from_db(row.certainty).as_str(),
            "provenance": crate::views::conditions::ConditionProvenance::from_db(row.provenance).as_str(),
            "started_on": row.started_on.map(|d| d.to_string()),
            "ended_on": row.ended_on.map(|d| d.to_string()),
            "clinician_name": row.clinician_name,
            "practice_name": row.practice_name,
            "notes": row.notes,
        }))}).collect::<Vec<_>>());

        let actions = format.includes_care_actions()
            || health_event_content == Some(HealthEventContent::Detailed { care_actions: true });
        records["health_event_entries"] = json!(entry_rows.iter().map(|row| {
            let mut fields = identity(&row.portable_id, row.updated_at);
            if actions {
                let snapshot = crate::models::care::health_events::care_actions::snapshot(row);
                if exporting || snapshot.is_some() {
                    fields["care_action"] = json!(snapshot);
                }
            }
            merge(fields, json!({
            "health_event_portable_id": health_pid_by_id.get(&row.health_event_id),
            "person_portable_id": person_ids_by_id.get(&row.person_id),
            "entry_kind": crate::views::health_events::HealthEventEntryKind::from_db(row.entry_kind).as_str(),
            "occurred_on": row.occurred_on.to_string(),
            "occurred_time": row.occurred_time.map(|t| t.format("%H:%M:%S").to_string()),
            "time_zone": row.time_zone,
            "title": row.title,
            "body": (!row.body.is_empty()).then_some(&row.body),
            "severity": severity(row.severity),
            "measurement_kind": row.measurement_kind,
            "measurement_value": row.measurement_value,
            "measurement_unit": row.measurement_unit,
            "measurement_source": row.measurement_source,
            "contact_kind": row.contact_kind,
            "clinician_name": row.clinician_name,
            "practice_name": row.practice_name,
            "action_taken": row.action_taken,
            "source": row.source,
            "tags": entry_domain::tags_from_json(&row.tags),
            "created_at": row.created_at.to_utc().to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
        }))}).collect::<Vec<_>>());

        records["health_event_conditions"] = json!(
            event_cond_rows
                .iter()
                .map(|row| {
                    let health_pid = health_pid_by_id.get(&row.health_event_id).copied().unwrap_or_default();
                    let cond_pid = cond_pid_by_id.get(&row.condition_id).copied().unwrap_or_default();
                    json!({
                        "portable_id": if exporting { format!("hec:{health_pid}:{cond_pid}") } else { row.id.to_string() },
                        "health_event_portable_id": health_pid_by_id.get(&row.health_event_id),
                        "condition_portable_id": cond_pid_by_id.get(&row.condition_id),
                        "person_portable_id": person_ids_by_id.get(&row.person_id),
                        "notes": row.notes,
                        "updated_at": timestamp(row.updated_at),
                    })
                })
                .collect::<Vec<_>>()
        );

        records["health_event_relations"] = json!(event_rel_rows.iter().map(|row| {
            let health_pid = health_pid_by_id.get(&row.health_event_id).copied().unwrap_or_default();
            let rel_pid = health_pid_by_id.get(&row.related_health_event_id).copied().unwrap_or_default();
            let kind_str = crate::views::health_events::HealthEventRelationKind::from_db(row.relation_kind).as_str();
            json!({
                "portable_id": if exporting { format!("her:{health_pid}:{rel_pid}:{kind_str}") } else { row.id.to_string() },
                "health_event_portable_id": health_pid_by_id.get(&row.health_event_id),
                "related_health_event_portable_id": health_pid_by_id.get(&row.related_health_event_id),
                "person_portable_id": person_ids_by_id.get(&row.person_id),
                "relation_kind": kind_str,
                "updated_at": timestamp(row.updated_at),
            })
        }).collect::<Vec<_>>());

        records["health_event_dose_links"] = json!(event_dose_link_rows.iter().map(|row| {
            let health_pid = health_pid_by_id.get(&row.health_event_id).copied().unwrap_or_default();
            let take_pid = take_ids_by_id.get(&row.medication_take_id).copied().unwrap_or_default();
            json!({
                "portable_id": if exporting { format!("hedl:{health_pid}:{take_pid}") } else { row.id.to_string() },
                "health_event_portable_id": health_pid_by_id.get(&row.health_event_id),
                "medication_take_portable_id": take_ids_by_id.get(&row.medication_take_id),
                "person_portable_id": person_ids_by_id.get(&row.person_id),
                "entry_portable_id": row.entry_id.and_then(|eid| entry_pid_by_id.get(&eid).copied()),
                "reason": row.reason,
                "updated_at": timestamp(row.updated_at),
            })
        }).collect::<Vec<_>>());
    }
    if v2 {
        records["medication_pause_periods"] = json!(periods.iter().map(|row| {
            let (source_type, source_id) = if let Some(id) = row.schedule_id {
                ("schedule", source_ids.get(&id))
            } else { ("person_medication", row.person_medication_id.and_then(|id| assignment_source_ids.get(&id))) };
            merge(identity(&row.portable_id, row.updated_at), json!({
                "source_type": source_type, "source_portable_id": source_id,
                "reason": row.reason, "note": row.note, "started_at": row.started_at.map(timestamp),
                "ended_at": row.ended_at.map(timestamp), "created_at": timestamp(row.created_at),
                "legacy_context": row.legacy_context, "imported_context": row.imported_context,
                "recorded_by_person_portable_id": row.recorded_by_membership_id
                    .and_then(|id| actor_by_membership.get(&id).copied())
                    .map(Value::from)
                    .or_else(|| row.imported_actor_references.get("recorded_by_person_portable_id").cloned()),
                "resumed_by_person_portable_id": row.resumed_by_membership_id
                    .and_then(|id| actor_by_membership.get(&id).copied())
                    .map(Value::from)
                    .or_else(|| row.imported_actor_references.get("resumed_by_person_portable_id").cloned()),
            }))
        }).collect::<Vec<_>>());
        records["dose_occurrences"] = json!(
            occurrences
                .iter()
                .map(|row| {
                    let (source_type, source_id) = if let Some(id) = row.schedule_id {
                        ("schedule", source_ids.get(&id).copied())
                    } else {
                        (
                            "person_medication",
                            row.person_medication_id
                                .and_then(|id| assignment_source_ids.get(&id).copied()),
                        )
                    };
                    occurrence_value(
                        row,
                        source_type,
                        source_id,
                        row.medication_take_id
                            .and_then(|id| take_ids_by_id.get(&id).copied()),
                    )
                })
                .collect::<Vec<_>>()
        );
    }
    let mut etags = HashMap::new();
    for row in &locations {
        let (_, etag) = locations::representation(row);
        etags.insert(row.portable_id.clone(), etag);
    }
    for person in people::values(tenant, &people, zone).await? {
        let response = crate::views::people::PersonResponse { data: person };
        let etag = crate::views::canonical_etag(&response)?;
        etags.insert(response.data.portable_id, etag);
    }
    for schedule in
        treatments::projection::serialize_schedules(db, tenant, schedules.clone()).await?
    {
        let response = crate::views::treatments::ScheduleResponse { data: schedule };
        let etag = crate::views::canonical_etag(&response)?;
        etags.insert(response.data.source.portable_id, etag);
    }
    for assignment in
        treatments::projection::serialize_assignments(db, tenant, assignments.clone()).await?
    {
        let response = crate::views::treatments::AssignmentResponse { data: assignment };
        let etag = crate::views::canonical_etag(&response)?;
        etags.insert(response.data.source.portable_id, etag);
    }
    for medication in
        medications::serialize_many(db, medications.clone(), tenant.settings()).await?
    {
        let response = crate::views::medications::MedicationResponse { data: medication };
        let etag = crate::views::canonical_etag(&response)?;
        etags.insert(response.data.portable_id, etag);
    }
    for row in &dosages {
        let parent = medication_ids_by_id
            .get(&row.medication_id)
            .ok_or(OperationError::Unavailable)?;
        let dto = dosages::value(row, parent)?;
        etags.insert(
            row.portable_id.clone(),
            representation_etag(&json!({"data":dto})),
        );
    }
    for event in canonical_health {
        let response = crate::views::health_events::HealthEventResponse { data: event };
        let etag = health_events::response_etag(&response)?;
        etags.insert(response.data.portable_id, etag);
    }
    for cond in condition_views {
        let response = crate::views::conditions::ConditionResponse { data: cond };
        let etag = condition_domain::response_etag(&response)?;
        etags.insert(response.data.portable_id, etag);
    }
    for entry in entry_views {
        let response = crate::views::health_events::HealthEventEntryResponse { data: entry };
        let etag = entry_domain::response_etag(&response)?;
        etags.insert(response.data.portable_id, etag);
    }
    let schedules_by_id = schedules.iter().cloned().map(|row| (row.id, row)).collect();
    let assignments_by_id = assignments
        .iter()
        .cloned()
        .map(|row| (row.id, row))
        .collect();
    for (row, (_, etag)) in periods.iter().zip(
        pause_periods::period_values(db, &periods, &schedules_by_id, &assignments_by_id).await?,
    ) {
        etags.insert(row.portable_id.clone(), etag);
    }
    for row in &preferences {
        let owner = person_ids_by_id
            .get(&row.person_id)
            .ok_or(OperationError::Unavailable)?;
        let canonical = serde_json::to_value(crate::views::DataResponse {
            data: crate::models::notification_preferences::response_data(row, owner),
        })
        .map_err(|_| OperationError::Unavailable)?;
        etags.insert(row.portable_id.clone(), representation_etag(&canonical));
    }
    for row in &occurrences {
        etags.insert(row.portable_id.clone(), occurrence_etag(row));
    }
    if let Some(collections) = records.as_object_mut() {
        for rows in collections.values_mut() {
            if let Some(rows) = rows.as_array_mut() {
                for row in rows {
                    if let Some(etag) = row["portable_id"].as_str().and_then(|id| etags.get(id)) {
                        row["etag"] = json!(etag);
                    }
                }
            }
        }
    }
    if format.includes_measurements() {
        records["measurements"] = measurement_records(tenant, &people).await?;
    }
    Ok(AppliedBatch {
        body: json!({"format":format.label(),"scope":"single_person","exported_at":Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs,true),"source_instance_id":"hosted:rust","records":records}),
        takes,
    })
}
async fn measurement_records(
    tenant: &TenantTransaction,
    people: &[person::Model],
) -> Result<Value, OperationError> {
    use crate::models::care::measurements::{Reading, store};
    let visible = store::household_visible_people(tenant).await?;
    let selected = people
        .iter()
        .filter(|person| visible.contains(&person.portable_id))
        .map(|person| person.portable_id.clone())
        .collect();
    let rows = store::household_snapshot(tenant, selected, true).await?;
    let records = rows
        .into_iter()
        .map(|row| {
            let reading = Reading::try_from(row)?;
            let mut exported =
                serde_json::to_value(reading).map_err(|_| OperationError::Unavailable)?;
            let object = exported
                .as_object_mut()
                .ok_or(OperationError::Unavailable)?;
            let person = object
                .remove("person_id")
                .ok_or(OperationError::Unavailable)?;
            object.insert("person_portable_id".into(), person);
            Ok(exported)
        })
        .collect::<Result<Vec<Value>, OperationError>>()?;
    Ok(json!(records))
}

pub(in crate::models::care) async fn export_people(
    tenant: &TenantTransaction,
) -> Result<Vec<person::Model>, OperationError> {
    let db = tenant.transaction();
    let household_id = tenant.scope().household_id;
    Ok(if !access::can_manage_household(tenant) {
        let dependent_ids =
            crate::models::care::guardian_declarations::manageable_subjects(tenant).await?;
        let own = access::person_queries::account_person(tenant.scope().actor)
            .select_only()
            .column(person::Column::Id)
            .into_query();
        access::person_queries::household_participants(household_id)
            .filter(
                Condition::any()
                    .add(person::Column::Id.in_subquery(own))
                    .add(person::Column::Id.is_in(dependent_ids)),
            )
            .order_by_asc(person::Column::Id)
            .all(db)
            .await?
    } else {
        visible_people(tenant).await?
    })
}
