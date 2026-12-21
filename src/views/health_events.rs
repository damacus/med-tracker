use super::conditions::{ConditionActivityStatus, ConditionCertainty, ConditionProvenance};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct HealthEvent {
    pub id: i64,
    pub portable_id: String,
    pub person_id: i64,
    pub person_portable_id: Option<String>,
    pub event_kind: HealthEventKind,
    pub severity: Option<HealthEventSeverity>,
    pub title: String,
    pub notes: Option<String>,
    pub started_on: String,
    pub ended_on: Option<String>,
    pub updated_at: String,
    pub medication_ids: Vec<i64>,
    pub medication_portable_ids: Vec<String>,
    pub started_time: Option<String>,
    pub ended_time: Option<String>,
    pub time_zone: Option<String>,
    pub ongoing: bool,
    pub tags: Vec<String>,
    pub clinician_name: Option<String>,
    pub practice_name: Option<String>,
    pub source: Option<HealthEventSource>,
    pub action_taken: Option<String>,
    pub medical_help_sought: bool,
    pub entry_count: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<HealthEventEntry>,
    pub conditions: Vec<HealthEventConditionLink>,
    pub related_episodes: Vec<HealthEventRelationLink>,
    pub dose_links: Vec<HealthEventDoseLink>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum ApiHealthEvent {
    Legacy(Box<LegacyHealthEvent>),
    Detailed(Box<HealthEvent>),
}

#[derive(Serialize)]
pub(crate) struct LegacyHealthEvent {
    id: i64,
    portable_id: String,
    person_id: i64,
    person_portable_id: Option<String>,
    event_kind: HealthEventKind,
    severity: Option<HealthEventSeverity>,
    title: String,
    notes: Option<String>,
    started_on: String,
    ended_on: Option<String>,
    updated_at: String,
    medication_ids: Vec<i64>,
    medication_portable_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    entries: Vec<LegacyJournalEntry>,
}

#[derive(Serialize)]
pub(crate) struct LegacyJournalEntry {
    portable_id: String,
    occurred_on: String,
    occurred_time: Option<String>,
    time_zone: Option<String>,
    body: String,
    created_at: String,
}

impl HealthEvent {
    pub(crate) fn for_api(
        mut self,
        include_entries: bool,
        include_details: bool,
        include_care_actions: bool,
    ) -> ApiHealthEvent {
        if include_details {
            if !include_entries {
                self.entries.clear();
            } else if !include_care_actions {
                for entry in &mut self.entries {
                    entry.care_action = None;
                }
            }
            return ApiHealthEvent::Detailed(Box::new(self));
        }
        let entries = if include_entries {
            self.legacy_journal()
        } else {
            Vec::new()
        };
        ApiHealthEvent::Legacy(Box::new(LegacyHealthEvent {
            id: self.id,
            portable_id: self.portable_id,
            person_id: self.person_id,
            person_portable_id: self.person_portable_id,
            event_kind: self.event_kind,
            severity: self.severity,
            title: self.title,
            notes: self.notes,
            started_on: self.started_on,
            ended_on: self.ended_on,
            updated_at: self.updated_at,
            medication_ids: self.medication_ids,
            medication_portable_ids: self.medication_portable_ids,
            entries,
        }))
    }

    pub(crate) fn legacy_journal(&self) -> Vec<LegacyJournalEntry> {
        let mut notes: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| entry.entry_kind == HealthEventEntryKind::Note)
            .collect();
        notes.sort_by(|first, second| {
            let first_time = first.occurred_time.as_deref();
            let second_time = second.occurred_time.as_deref();
            (
                &first.occurred_on,
                first_time.is_none(),
                first_time,
                first.id,
            )
                .cmp(&(
                    &second.occurred_on,
                    second_time.is_none(),
                    second_time,
                    second.id,
                ))
        });
        notes
            .into_iter()
            .filter_map(|entry| {
                Some(LegacyJournalEntry {
                    portable_id: entry.portable_id.clone(),
                    occurred_on: entry.occurred_on.clone(),
                    occurred_time: entry.occurred_time.clone(),
                    time_zone: entry.time_zone.clone(),
                    body: entry.body.clone().or_else(|| entry.title.clone())?,
                    created_at: entry.created_at.clone(),
                })
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthEventKind {
    Illness,
    SuspectedSideEffect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthEventSeverity {
    Mild,
    Moderate,
    Severe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthEventSource {
    Patient,
    Carer,
    Clinician,
    Pharmacy,
    Imported,
}

impl HealthEventSource {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "patient" => Some(Self::Patient),
            "carer" => Some(Self::Carer),
            "clinician" => Some(Self::Clinician),
            "pharmacy" => Some(Self::Pharmacy),
            "imported" => Some(Self::Imported),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Patient => "patient",
            Self::Carer => "carer",
            Self::Clinician => "clinician",
            Self::Pharmacy => "pharmacy",
            Self::Imported => "imported",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthEventEntryKind {
    Note,
    Observation,
    CareContact,
}

impl HealthEventEntryKind {
    pub fn from_db(value: i32) -> Self {
        match value {
            0 => Self::Note,
            1 => Self::Observation,
            _ => Self::CareContact,
        }
    }

    pub fn to_db(self) -> i32 {
        match self {
            Self::Note => 0,
            Self::Observation => 1,
            Self::CareContact => 2,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "note" => Some(Self::Note),
            "observation" => Some(Self::Observation),
            "care_contact" => Some(Self::CareContact),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Observation => "observation",
            Self::CareContact => "care_contact",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthEventRelationKind {
    PreviousEpisode,
    FollowUp,
    Related,
}

impl HealthEventRelationKind {
    pub fn from_db(value: i32) -> Self {
        match value {
            0 => Self::PreviousEpisode,
            1 => Self::FollowUp,
            _ => Self::Related,
        }
    }

    pub fn to_db(self) -> i32 {
        match self {
            Self::PreviousEpisode => 0,
            Self::FollowUp => 1,
            Self::Related => 2,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "previous_episode" => Some(Self::PreviousEpisode),
            "follow_up" => Some(Self::FollowUp),
            "related" => Some(Self::Related),
            _ => None,
        }
    }

    pub fn invert(self) -> Self {
        match self {
            Self::PreviousEpisode => Self::FollowUp,
            Self::FollowUp => Self::PreviousEpisode,
            Self::Related => Self::Related,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::PreviousEpisode => "previous_episode",
            Self::FollowUp => "follow_up",
            Self::Related => "related",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CareAction {
    pub jurisdiction: String,
    pub code: String,
    pub display: String,
}

#[derive(Serialize)]
pub struct HealthEventEntry {
    pub id: i64,
    pub portable_id: String,
    pub health_event_id: i64,
    pub health_event_portable_id: String,
    pub person_id: i64,
    pub person_portable_id: Option<String>,
    pub entry_kind: HealthEventEntryKind,
    pub occurred_on: String,
    pub occurred_time: Option<String>,
    pub time_zone: Option<String>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub severity: Option<HealthEventSeverity>,
    pub measurement_kind: Option<String>,
    pub measurement_value: Option<String>,
    pub measurement_unit: Option<String>,
    pub measurement_source: Option<String>,
    pub contact_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub care_action: Option<CareAction>,
    pub clinician_name: Option<String>,
    pub practice_name: Option<String>,
    pub action_taken: Option<String>,
    pub source: Option<String>,
    pub tags: Vec<String>,
    pub recorded_by_membership_id: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Serialize)]
pub struct HealthEventConditionLink {
    pub id: i64,
    pub condition_id: i64,
    pub condition_portable_id: String,
    pub title: String,
    pub activity_status: ConditionActivityStatus,
    pub certainty: ConditionCertainty,
    pub provenance: ConditionProvenance,
    pub notes: Option<String>,
}

#[derive(Serialize)]
pub struct HealthEventDoseLink {
    pub id: i64,
    pub health_event_id: i64,
    pub medication_take_id: i64,
    pub medication_take_portable_id: String,
    pub medication_id: Option<i64>,
    pub medication_name: Option<String>,
    pub dose_amount: Option<String>,
    pub dose_unit: Option<String>,
    pub taken_at: String,
    pub entry_id: Option<i64>,
    pub reason: Option<String>,
}

#[derive(Serialize)]
pub struct HealthEventRelationLink {
    pub id: i64,
    pub related_health_event_id: i64,
    pub related_health_event_portable_id: String,
    pub title: String,
    pub event_kind: HealthEventKind,
    pub started_on: String,
    pub ended_on: Option<String>,
    pub relation_kind: HealthEventRelationKind,
}

#[derive(Serialize)]
pub struct HealthEventAiSummary {
    pub id: i64,
    pub health_event_id: i64,
    pub is_ai_generated: bool,
    pub label: String,
    pub summary_text: String,
    pub source_entry_ids: Vec<i64>,
    pub source_dose_link_ids: Vec<i64>,
    pub model_name: String,
    pub content_etag: String,
    pub generated_at: String,
}

pub type HealthEventResponse = super::DataResponse<HealthEvent>;

pub type HealthEventCollectionResponse = super::PaginatedResponse<HealthEvent>;

pub type HealthEventEntryResponse = super::DataResponse<HealthEventEntry>;

pub type HealthEventEntryCollectionResponse = super::DataResponse<Vec<HealthEventEntry>>;

pub type HealthEventDoseLinkResponse = super::DataResponse<HealthEventDoseLink>;

pub type HealthEventConditionLinkResponse = super::DataResponse<HealthEventConditionLink>;

pub type HealthEventRelationLinkResponse = super::DataResponse<HealthEventRelationLink>;

pub type HealthEventAiSummaryResponse = super::DataResponse<HealthEventAiSummary>;
