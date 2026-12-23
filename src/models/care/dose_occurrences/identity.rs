use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Schedule,
    Assignment,
}

impl Kind {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Schedule => "schedule",
            Self::Assignment => "person_medication",
        }
    }
}

pub(in crate::models::care) enum Source {
    Schedule(schedule::Model),
    Assignment(person_medication::Model),
}

impl Source {
    pub(super) fn key(&self) -> SourceKey {
        match self {
            Self::Schedule(row) => SourceKey::Schedule(row.id),
            Self::Assignment(row) => SourceKey::Assignment(row.id),
        }
    }

    pub(super) fn calendar_settings(&self, settings: Option<&Value>) -> Option<Value> {
        let mut settings = settings.cloned().unwrap_or_else(|| json!({}));
        if let Self::Schedule(row) = self
            && let Some(zone) = row.origin_time_zone.as_ref()
        {
            settings["schedule_origin_time_zone"] = json!(zone);
        }
        Some(settings)
    }
    pub(super) fn kind(&self) -> Kind {
        match self {
            Self::Schedule(_) => Kind::Schedule,
            Self::Assignment(_) => Kind::Assignment,
        }
    }

    pub(super) fn id(&self) -> i64 {
        match self {
            Self::Schedule(row) => row.id,
            Self::Assignment(row) => row.id,
        }
    }

    pub(super) fn person_id(&self) -> i64 {
        match self {
            Self::Schedule(row) => row.person_id,
            Self::Assignment(row) => row.person_id,
        }
    }

    pub(super) fn portable_id(&self) -> &str {
        match self {
            Self::Schedule(row) => &row.portable_id,
            Self::Assignment(row) => &row.portable_id,
        }
    }

    pub(super) fn active(&self) -> bool {
        match self {
            Self::Schedule(row) => row.active,
            Self::Assignment(row) => row.active,
        }
    }

    pub(super) fn created_at(&self) -> NaiveDateTime {
        match self {
            Self::Schedule(row) => row.created_at,
            Self::Assignment(row) => row.created_at,
        }
    }

    pub(super) fn max_daily_doses(&self) -> i32 {
        match self {
            Self::Schedule(row) => row.max_daily_doses.unwrap_or(1),
            Self::Assignment(row) => row.max_daily_doses.unwrap_or(1),
        }
    }

    pub(super) fn dose_cycle(&self) -> i32 {
        match self {
            Self::Schedule(row) => row.dose_cycle.unwrap_or(0),
            Self::Assignment(row) => row.dose_cycle.unwrap_or(0),
        }
    }
}
