use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionActivityStatus {
    Active,
    InRemission,
    Resolved,
    RuledOut,
}

impl ConditionActivityStatus {
    pub fn from_db(value: i32) -> Self {
        match value {
            0 => Self::Active,
            1 => Self::InRemission,
            2 => Self::Resolved,
            _ => Self::RuledOut,
        }
    }

    pub fn to_db(self) -> i32 {
        match self {
            Self::Active => 0,
            Self::InRemission => 1,
            Self::Resolved => 2,
            Self::RuledOut => 3,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "in_remission" => Some(Self::InRemission),
            "resolved" => Some(Self::Resolved),
            "ruled_out" => Some(Self::RuledOut),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::InRemission => "in_remission",
            Self::Resolved => "resolved",
            Self::RuledOut => "ruled_out",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionCertainty {
    Suspected,
    Reported,
    Confirmed,
}

impl ConditionCertainty {
    pub fn from_db(value: i32) -> Self {
        match value {
            0 => Self::Suspected,
            1 => Self::Reported,
            _ => Self::Confirmed,
        }
    }

    pub fn to_db(self) -> i32 {
        match self {
            Self::Suspected => 0,
            Self::Reported => 1,
            Self::Confirmed => 2,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "suspected" => Some(Self::Suspected),
            "reported" => Some(Self::Reported),
            "confirmed" => Some(Self::Confirmed),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Suspected => "suspected",
            Self::Reported => "reported",
            Self::Confirmed => "confirmed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionProvenance {
    PatientReported,
    CarerReported,
    ClinicianDocumented,
    Imported,
}

impl ConditionProvenance {
    pub fn from_db(value: i32) -> Self {
        match value {
            0 => Self::PatientReported,
            1 => Self::CarerReported,
            2 => Self::ClinicianDocumented,
            _ => Self::Imported,
        }
    }

    pub fn to_db(self) -> i32 {
        match self {
            Self::PatientReported => 0,
            Self::CarerReported => 1,
            Self::ClinicianDocumented => 2,
            Self::Imported => 3,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "patient_reported" => Some(Self::PatientReported),
            "carer_reported" => Some(Self::CarerReported),
            "clinician_documented" => Some(Self::ClinicianDocumented),
            "imported" => Some(Self::Imported),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::PatientReported => "patient_reported",
            Self::CarerReported => "carer_reported",
            Self::ClinicianDocumented => "clinician_documented",
            Self::Imported => "imported",
        }
    }
}

#[derive(Serialize)]
pub struct Condition {
    pub id: i64,
    pub portable_id: String,
    pub person_id: i64,
    pub person_portable_id: Option<String>,
    pub title: String,
    pub activity_status: ConditionActivityStatus,
    pub certainty: ConditionCertainty,
    pub provenance: ConditionProvenance,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic_source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consulted_on: Option<chrono::NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_type: Option<String>,
    pub started_on: Option<String>,
    pub ended_on: Option<String>,
    pub clinician_name: Option<String>,
    pub practice_name: Option<String>,
    pub notes: Option<String>,
    pub linked_event_ids: Vec<i64>,
    pub linked_event_portable_ids: Vec<String>,
    pub updated_at: String,
}

pub type ConditionResponse = super::DataResponse<Condition>;

pub type ConditionCollectionResponse = super::PaginatedResponse<Condition>;
