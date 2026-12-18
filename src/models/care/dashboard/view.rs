use super::{Outcome, SourceKey};
use crate::models::{
    care::person_selector::PersonOption,
    entities::medication,
    ids::{MedicationId, PersonId},
};
use chrono::{DateTime, NaiveDateTime, Utc};
use sea_orm::prelude::Decimal;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashSet;

pub struct Snapshot {
    pub(crate) people: Vec<PersonOption>,
    pub(crate) rows: Vec<TimelineRow>,
    pub(super) medicines: Vec<medication::Model>,
    pub(super) selected: Option<PersonId>,
    pub(super) zone: chrono_tz::Tz,
    pub(super) now: DateTime<Utc>,
    pub(super) recent_take_ids: HashSet<i64>,
    pub(super) self_id: PersonId,
    pub(super) slug: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Available,
    Upcoming,
    Unavailable,
    Paused,
    OutOfStock,
    MaxReached,
    Cooldown(Option<i64>),
    Taken,
    NotTaken,
}

impl Status {
    fn name(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Upcoming => "upcoming",
            Self::Unavailable => "unavailable",
            Self::Paused => "paused",
            Self::OutOfStock => "out_of_stock",
            Self::MaxReached => "max_reached",
            Self::Cooldown(_) => "cooldown",
            Self::Taken => "taken",
            Self::NotTaken => "not_taken",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Period {
    Morning,
    Afternoon,
    Evening,
    Anytime,
}

impl Period {
    pub(super) fn for_hour(hour: Option<u32>) -> Self {
        match hour {
            Some(0..=11) => Self::Morning,
            Some(12..=17) => Self::Afternoon,
            Some(_) => Self::Evening,
            None => Self::Anytime,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Morning => "morning",
            Self::Afternoon => "afternoon",
            Self::Evening => "evening",
            Self::Anytime => "anytime",
        }
    }
}

pub(crate) struct TimelineRow {
    pub(super) id: String,
    pub(super) medication_take_id: Option<i64>,
    pub(super) position: Option<i32>,
    pub(crate) occurrence_key: Option<String>,
    pub(super) occurrence_etag: Option<String>,
    pub(super) scheduled_at: Option<NaiveDateTime>,
    pub(super) actual_taken_at: Option<NaiveDateTime>,
    pub(super) display_time: Option<DateTime<chrono_tz::Tz>>,
    pub(crate) person_id: PersonId,
    pub(super) medication: String,
    pub(super) icon: &'static str,
    pub(super) dose: String,
    pub(crate) source: SourceKey,
    pub(crate) medication_id: MedicationId,
    pub(crate) stock_ids: Vec<MedicationId>,
    pub(crate) as_needed: bool,
    pub(super) can_record_outcome: bool,
    pub(super) outcome: Outcome,
    pub(super) status: Status,
    pub(super) period: Period,
    pub(super) can_record: bool,
    pub(super) record_url: String,
    pub(super) history_url: String,
}

impl TimelineRow {
    pub(super) fn order(&self) -> (i64, PersonId, SourceKey, Option<i32>, &str) {
        (
            self.timestamp(),
            self.person_id,
            self.source,
            self.position,
            &self.id,
        )
    }

    fn timestamp(&self) -> i64 {
        self.display_time.map_or(i64::MAX, |time| time.timestamp())
    }

    fn open_as_needed(&self) -> bool {
        self.as_needed && self.outcome == Outcome::Open
    }

    fn routine(&self) -> bool {
        !self.as_needed && self.outcome == Outcome::Open && self.status != Status::MaxReached
    }

    fn time(&self, labels: &Value) -> String {
        self.display_time.map_or_else(
            || {
                labels["dashboard"]["routine"]["anytime"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned()
            },
            |time| time.format("%H:%M").to_string(),
        )
    }

    fn render(&self, person: Option<&PersonOption>, snapshot: &Snapshot, labels: &Value) -> Value {
        let status_label = match self.status {
            Status::Available => &labels["dashboard"]["stats"]["now"],
            Status::Unavailable => &labels["dose_records"]["unavailable"],
            Status::Paused => &labels["person_medications"]["card"]["paused"],
            Status::NotTaken => &labels["dashboard"]["outcomes"]["not_taken"],
            status => &labels["dashboard"]["statuses"][status.name()],
        };
        let status_label = if let Status::Cooldown(Some(minutes)) = self.status {
            let minutes = self.scheduled_at.map_or(minutes, |due| {
                let until_due = due.and_utc() - snapshot.now;
                let whole = until_due.num_minutes();
                minutes.max(whole + i64::from(until_due > chrono::Duration::minutes(whole)))
            });
            let units = &labels["schedules"]["frequency_phrase"]["durations"];
            let mut words = vec![status_label.as_str().unwrap_or_default().to_owned()];
            for (unit, count) in [("hours", minutes / 60), ("minutes", minutes % 60)] {
                if count > 0
                    && let Some(text) =
                        units[unit][if count == 1 { "one" } else { "other" }].as_str()
                {
                    words.push(text.replace("%{count}", &count.to_string()));
                }
            }
            Value::String(words.join(" "))
        } else {
            status_label.clone()
        };
        let action = if self.person_id == snapshot.self_id {
            "take"
        } else {
            "give"
        };
        json!({
            "id": self.id,
            "medication_take_id": self.medication_take_id,
            "position": self.position,
            "occurrence_key": self.occurrence_key,
            "occurrence_etag": self.occurrence_etag,
            "scheduled_at": self.scheduled_at.map(|time| time.and_utc().to_rfc3339()),
            "actual_taken_at": self.actual_taken_at.map(|time| time.and_utc().to_rfc3339()),
            "actual_time": self.actual_taken_at.map(|time| time.and_utc().with_timezone(&snapshot.zone).format("%H:%M").to_string()),
            "person_id": self.person_id,
            "person_name": person.map(|person| &person.name),
            "avatar_key": person.and_then(|person| person.avatar_key),
            "avatar": person.is_some_and(|person| person.avatar),
            "initials": person.map(|person| &person.initials),
            "gravatar_url": person.and_then(|person| person.gravatar_url.as_ref()),
            "medication": self.medication,
            "icon": self.icon,
            "dose": self.dose,
            "source_id": self.source.id(),
            "source_type": self.source.name(),
            "medication_id": self.medication_id,
            "stock_ids": self.stock_ids,
            "as_needed": self.as_needed,
            "can_record_outcome": self.can_record_outcome,
            "outcome": self.outcome.name(),
            "missed": self.outcome == Outcome::Open
                && self.status != Status::Unavailable
                && self.scheduled_at.is_some_and(|due| {
                    snapshot.now - due.and_utc() >= crate::models::care::dose_occurrences::MISSED_DOSE_GRACE
                }),
            "status": self.status.name(),
            "status_label": status_label,
            "period": self.period.name(),
            "time": self.time(labels),
            "order": self.timestamp(),
            "action_label": labels["person_medications"]["card"][action],
            "can_record": self.can_record,
            "record_url": self.record_url,
            "person_url": format!("/households/{}/people/{}", snapshot.slug, self.person_id.get()),
            "history_url": self.history_url,
        })
    }
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum StockLevel {
    Untracked,
    Empty,
    Low,
    InStock,
}

#[derive(Serialize)]
struct StockItem<'a> {
    id: i64,
    name: &'a str,
    supply: Option<String>,
    percentage: Option<String>,
    level: StockLevel,
}

impl<'a> From<&'a medication::Model> for StockItem<'a> {
    fn from(medicine: &'a medication::Model) -> Self {
        Self {
            id: medicine.id,
            name: medicine
                .friendly_name
                .as_deref()
                .filter(|name| !name.is_empty())
                .or(medicine.name.as_deref())
                .unwrap_or_default(),
            supply: medicine.current_supply.map(|value| {
                let unit = if medicine.dose_unit.as_deref() == Some("ml") {
                    "ml"
                } else if value == Decimal::ONE {
                    "unit"
                } else {
                    "units"
                };
                format!("{} {unit}", value.normalize())
            }),
            percentage: medicine
                .current_supply
                .zip(medicine.supply_at_last_restock)
                .filter(|(supply, baseline)| {
                    *baseline > Decimal::ZERO && (Decimal::ZERO..=*baseline).contains(supply)
                })
                .map(|(supply, baseline)| ((supply / baseline) * Decimal::from(100)).to_string()),
            level: match medicine.current_supply {
                None => StockLevel::Untracked,
                Some(value) if value <= Decimal::ZERO => StockLevel::Empty,
                Some(value) if value <= medicine.reorder_threshold => StockLevel::Low,
                Some(_) => StockLevel::InStock,
            },
        }
    }
}

impl Snapshot {
    pub fn render(&self, labels: &Value) -> Value {
        let people: std::collections::HashMap<_, _> = self
            .people
            .iter()
            .map(|person| (person.id, person))
            .collect();
        let render =
            |row: &TimelineRow| row.render(people.get(&row.person_id).copied(), self, labels);
        let mut data = self.render_panel(labels);
        let mut actionable: Vec<_> = self
            .rows
            .iter()
            .filter(|row| matches!(row.status, Status::Available | Status::Upcoming))
            .collect();
        actionable.sort_by(|left, right| {
            (left.status != Status::Available, left.order())
                .cmp(&(right.status != Status::Available, right.order()))
        });
        let routine: Vec<_> = self.rows.iter().filter(|row| row.routine()).collect();
        let due_now = routine
            .iter()
            .filter(|row| row.status == Status::Available)
            .count();
        let next_due = if due_now > 0 {
            labels["dashboard"]["stats"]["now"].clone()
        } else {
            routine
                .iter()
                .filter(|row| row.status == Status::Upcoming)
                .map(|row| row.time(labels))
                .min()
                .map_or_else(
                    || labels["dashboard"]["stats"]["no_upcoming_doses"].clone(),
                    |time| json!(time),
                )
        };
        let completed = self.rows.iter().filter(|row| {
            row.outcome == Outcome::Taken
                && row
                    .medication_take_id
                    .is_some_and(|id| self.recent_take_ids.contains(&id))
        });
        let lanes: Vec<_> = self
            .people
            .iter()
            .filter(|person| self.selected.is_none_or(|id| person.id == id))
            .map(|person| {
                let rows: Vec<_> = self
                    .rows
                    .iter()
                    .filter(|row| row.person_id == person.id)
                    .collect();
                let remaining = rows.iter().filter(|row| row.routine()).count();
                let routine_summary = if remaining == 0 {
                    labels["dashboard"]["routine"]["done_today"]
                        .as_str()
                        .unwrap_or("")
                        .to_owned()
                } else {
                    labels["dashboard"]["routine"]["left_today"]["other"]
                        .as_str()
                        .unwrap_or("")
                        .replace("%{count}", &remaining.to_string())
                };
                json!({
                    "id": person.id,
                    "name": person.name,
                    "avatar": person.avatar,
                    "initials": person.initials,
                    "gravatar_url": person.gravatar_url,
                    "rows": rows.iter().map(|row| render(row)).collect::<Vec<_>>(),
                    "has_as_needed": rows.iter().any(|row| row.open_as_needed()),
                    "remaining": remaining,
                    "routine_summary": routine_summary,
                })
            })
            .collect();
        let inventory: Vec<_> = self.medicines.iter().map(StockItem::from).collect();
        let stock = inventory
            .iter()
            .find(|medicine| matches!(medicine.level, StockLevel::Empty | StockLevel::Low))
            .or_else(|| inventory.first());
        let periods: Vec<_> = [
            Period::Morning,
            Period::Afternoon,
            Period::Evening,
            Period::Anytime,
        ]
        .into_iter()
        .filter(|period| self.rows.iter().any(|row| row.period == *period))
        .map(Period::name)
        .collect();
        let extra = json!({
            "periods": periods,
            "rows": self.rows.iter().map(render).collect::<Vec<_>>(),
            "lanes": lanes,
            "next": actionable.first().map(|row| render(row)),
            "following": actionable.iter().skip(1).take(4).map(|row| render(row)).collect::<Vec<_>>(),
            "completed": completed.map(render).collect::<Vec<_>>(),
            "inventory": inventory,
            "stock": stock,
            "tasks_left": routine.len(),
            "due_now": due_now,
            "next_due": next_due,
        });
        if let (Some(target), Value::Object(extra)) = (data.as_object_mut(), extra) {
            target.extend(extra);
        }
        data
    }

    pub(crate) fn render_panel(&self, labels: &Value) -> Value {
        let people: std::collections::HashMap<_, _> = self
            .people
            .iter()
            .map(|person| (person.id, person))
            .collect();
        let render =
            |row: &TimelineRow| row.render(people.get(&row.person_id).copied(), self, labels);
        let next_action = self
            .rows
            .iter()
            .find(|row| !row.as_needed && row.can_record)
            .or_else(|| {
                self.rows
                    .iter()
                    .find(|row| !row.as_needed && row.status == Status::Upcoming)
            });
        let selected = self.selected.and_then(|id| people.get(&id).copied());
        let inventory: Vec<_> = self.medicines.iter().take(3).map(StockItem::from).collect();
        let local_now = self.now.with_timezone(&self.zone);
        let (as_needed_rows, timeline_rows): (Vec<_>, Vec<_>) =
            self.rows.iter().partition(|row| row.open_as_needed());
        json!({
            "people": self.people,
            "selected": self.selected,
            "selected_name": selected.map_or_else(|| labels["dashboard"]["person_selector"]["all_family"].clone(), |person| json!(person.name)),
            "selected_initials": selected.map_or_else(|| labels["dashboard"]["person_selector"]["all_family_initials"].clone(), |person| json!(person.initials)),
            "selected_avatar_key": selected.and_then(|person| person.avatar_key),
            "selected_avatar": selected.is_some_and(|person| person.avatar),
            "selected_gravatar_url": selected.and_then(|person| person.gravatar_url.as_deref()),
            "inventory": inventory,
            "date": local_now.format("%A, %b %-d").to_string(),
            "next_action": next_action.map(render),
            "timeline_rows": timeline_rows.into_iter().map(render).collect::<Vec<_>>(),
            "as_needed_rows": as_needed_rows.into_iter().map(render).collect::<Vec<_>>(),
            "now_at": self.now.to_rfc3339(),
            "now_time": local_now.format("%H:%M").to_string(),
            "now_order": self.now.timestamp(),
        })
    }
}
