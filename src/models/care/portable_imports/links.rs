use super::*;
use crate::models::care::sync::PortableFormat;

#[derive(Clone, Copy)]
pub(super) enum RecordLink {
    Location,
    Medication,
    Person,
    Dosage,
    StockMedication,
    StockLocation,
    Take,
    Source,
    HealthMedications,
    LegacyLocations,
    Preference,
    RecordedBy,
    ResumedBy,
    HealthEvent,
    RelatedHealthEvent,
    Condition,
    HealthEventEntry,
}

pub(super) fn record_links(kind: &str) -> &'static [RecordLink] {
    use RecordLink::*;
    match kind {
        "people" => &[LegacyLocations, Preference],
        "medications" => &[Location],
        "dosage_options" => &[Medication],
        "schedules" => &[Person, Medication, Dosage],
        "person_medications" => &[Person, Medication, Dosage],
        "medication_takes" => &[Source, StockMedication, StockLocation],
        "notification_preferences" | "measurements" => &[Person],
        "medication_pause_periods" => &[Source, RecordedBy, ResumedBy],
        "dose_occurrences" => &[Source, Take],
        "health_events" => &[Person, HealthMedications],
        "conditions" => &[Person],
        "health_event_entries" => &[Person, HealthEvent],
        "health_event_conditions" => &[Person, HealthEvent, Condition],
        "health_event_relations" => &[Person, HealthEvent, RelatedHealthEvent],
        "health_event_dose_links" => &[Person, HealthEvent, Take, HealthEventEntry],
        _ => &[],
    }
}

impl RecordLink {
    pub(super) const fn field(self) -> &'static str {
        match self {
            Self::Location => "location_portable_id",
            Self::Medication => "medication_portable_id",
            Self::Person => "person_portable_id",
            Self::Dosage => "source_dosage_option_portable_id",
            Self::StockMedication => "taken_from_medication_portable_id",
            Self::StockLocation => "taken_from_location_portable_id",
            Self::Take => "medication_take_portable_id",
            Self::Source => "source_portable_id",
            Self::HealthMedications => "medication_portable_ids",
            Self::LegacyLocations => "location_portable_ids",
            Self::Preference => "notification_preference_portable_id",
            Self::RecordedBy => "recorded_by_person_portable_id",
            Self::ResumedBy => "resumed_by_person_portable_id",
            Self::HealthEvent => "health_event_portable_id",
            Self::RelatedHealthEvent => "related_health_event_portable_id",
            Self::Condition => "condition_portable_id",
            Self::HealthEventEntry => "entry_portable_id",
        }
    }

    pub(super) const fn foreign_key(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Location => Some(("locations", "location_id")),
            Self::Medication => Some(("medications", "medication_id")),
            Self::Person => Some(("people", "person_id")),
            Self::Dosage => Some(("dosage_options", "source_dosage_option_id")),
            Self::StockMedication => Some(("medications", "taken_from_medication_id")),
            Self::StockLocation => Some(("locations", "taken_from_location_id")),
            Self::Take => Some(("medication_takes", "medication_take_id")),
            Self::HealthEvent => Some(("health_events", "health_event_id")),
            Self::RelatedHealthEvent => Some(("health_events", "related_health_event_id")),
            Self::Condition => Some(("conditions", "condition_id")),
            Self::HealthEventEntry => Some(("health_event_entries", "entry_id")),
            _ => None,
        }
    }

    pub(super) const fn accepts_legacy_locations(format: PortableFormat) -> bool {
        format.includes_person_locations()
    }

    pub(super) const fn stock_location_must_match_medication(format: PortableFormat) -> bool {
        !format.includes_episode_graph()
    }

    pub(super) fn required_for_occurrence(self, outcome: &str) -> bool {
        matches!(self, Self::Take) && outcome == "taken"
    }

    pub(super) fn required_for(self, kind: &str) -> bool {
        self.required()
            || matches!(
                self,
                Self::HealthEvent | Self::RelatedHealthEvent | Self::Condition
            )
            || (matches!(self, Self::Take) && kind == "health_event_dose_links")
    }

    pub(super) const fn required(self) -> bool {
        matches!(
            self,
            Self::Location | Self::Medication | Self::Person | Self::Source
        )
    }
}

pub(super) const SOURCE_TYPE: &str = "source_type";
pub(super) const HEALTH_MEDICATION_TARGET: &str = "medications";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum SourceKind {
    Schedule,
    PersonMedication,
}

impl SourceKind {
    pub(super) const ALL: [Self; 2] = [Self::Schedule, Self::PersonMedication];

    pub(super) fn parse(value: &str) -> Option<Self> {
        match value {
            "schedule" => Some(Self::Schedule),
            "person_medication" => Some(Self::PersonMedication),
            _ => None,
        }
    }

    pub(super) const fn target(self) -> &'static str {
        match self {
            Self::Schedule => "schedules",
            Self::PersonMedication => "person_medications",
        }
    }

    pub(super) const fn column(self) -> &'static str {
        match self {
            Self::Schedule => "schedule_id",
            Self::PersonMedication => "person_medication_id",
        }
    }
}

pub(super) fn source_link(row: &Value) -> Option<(SourceKind, &str)> {
    Some((
        SourceKind::parse(row[SOURCE_TYPE].as_str()?)?,
        row[RecordLink::Source.field()].as_str()?,
    ))
}

pub(super) async fn write_health_links(
    db: &DatabaseTransaction,
    tenant: &TenantTransaction,
    row: &Value,
    index: &ExistingIndex,
    event_id: i64,
) -> Result<(), OperationError> {
    use crate::models::entities::{health_event_medication as link, medication};
    use loco_rs::model::TenantQueryExt;
    use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

    let Some(medications) = row[RecordLink::HealthMedications.field()].as_array() else {
        return Ok(());
    };
    let household_id = tenant.scope().household_id;
    let requested = medications
        .iter()
        .map(|value| {
            value
                .as_str()
                .and_then(|id| index.get(HEALTH_MEDICATION_TARGET, id))
                .ok_or_else(|| import_invalid("Health event medication is unavailable"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut pending = requested.iter().copied().collect::<HashSet<_>>();
    let current = link::Entity::find()
        .in_tenant(household_id)
        .filter(link::Column::HealthEventId.eq(event_id))
        .filter(link::Column::MedicationId.is_not_null())
        .all(db)
        .await?;
    let removed = current
        .into_iter()
        .filter_map(|item| (!pending.remove(&item.medication_id?)).then_some(item.id))
        .collect::<Vec<_>>();
    if !removed.is_empty() {
        link::Entity::delete_many()
            .filter(link::Column::HouseholdId.eq(household_id))
            .filter(link::Column::HealthEventId.eq(event_id))
            .filter(link::Column::Id.is_in(removed))
            .exec(db)
            .await?;
    }
    if pending.is_empty() {
        return Ok(());
    }
    let mut available = medication::Entity::find()
        .in_tenant(household_id)
        .filter(medication::Column::Id.is_in(pending.iter().copied()))
        .all(db)
        .await?
        .into_iter()
        .map(|m| (m.id, m))
        .collect::<HashMap<_, _>>();
    if available.len() != pending.len() {
        return Err(import_invalid("Health event medication is unavailable"));
    }
    let now = Utc::now().naive_utc();
    let additions = requested
        .into_iter()
        .filter_map(|id| available.remove(&id))
        .map(|medication| link::ActiveModel {
            household_id: Set(household_id),
            health_event_id: Set(event_id),
            medication_id: Set(Some(medication.id)),
            medication_name: Set(medication
                .name
                .or(medication.friendly_name)
                .unwrap_or_else(|| "Medication".to_owned())),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        });
    link::Entity::insert_many(additions).exec(db).await?;
    Ok(())
}
