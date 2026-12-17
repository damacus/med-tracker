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
    pub entries: Vec<HealthEventEntry>,
    pub conditions: Vec<HealthEventConditionLink>,
    pub related_episodes: Vec<HealthEventRelationLink>,
    pub dose_links: Vec<HealthEventDoseLink>,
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
