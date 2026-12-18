use std::collections::HashMap;

use chrono::{Days, FixedOffset, NaiveDate, Utc};
use chrono_tz::Tz;
use sea_orm::{
    ActiveEnum, ActiveModelTrait, ColumnTrait, Condition, ConnectionTrait, DatabaseTransaction,
    EntityTrait, IntoActiveModel, QueryFilter, QueryOrder, QuerySelect, Set,
    sea_query::{Expr, Func, NullOrdering, Order, Query},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::care_history::{authorize_subject, entry, record};
use crate::models::{
    care::measurements::{Kind as MeasurementKind, store::measurement},
    entities::{account, person},
    errors::OperationError,
    identity::resource::HistoryActor,
    ids::PersonId,
};

pub(crate) const WEIGHT_PREFERENCE: &str = "health_timeline_weights";
const PAGE_SIZE: u64 = 30;

mod timeline {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "personal_timeline_rows")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: i64,
        #[sea_orm(primary_key, auto_increment = false)]
        pub kind: Kind,
        pub person_id: i64,
        pub day: Date,
        pub local_time: Option<Time>,
        pub sort_at: Option<DateTime>,
        pub zone: Option<String>,
        pub scheduled: bool,
        pub window_start: Option<Date>,
        pub window_end: Option<Date>,
        pub reading_id: Option<Uuid>,
    }

    #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, EnumIter, DeriveActiveEnum, Serialize)]
    #[sea_orm(rs_type = "i32", db_type = "Integer")]
    #[serde(rename_all = "snake_case")]
    pub enum Kind {
        #[sea_orm(num_value = 0)]
        EpisodeBegan,
        #[sea_orm(num_value = 1)]
        EpisodeEnded,
        #[sea_orm(num_value = 2)]
        Note,
        #[sea_orm(num_value = 3)]
        Administration,
        #[sea_orm(num_value = 4)]
        Outcome,
        #[sea_orm(num_value = 5)]
        Weight,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

mod calendar {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "personal_timeline_calendar")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: i64,
        pub person_id: i64,
        pub joined_at: DateTime,
        pub timezone: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

pub(crate) use timeline::Kind;

impl Kind {
    pub(crate) fn path(self) -> &'static str {
        match self {
            Self::EpisodeBegan => "episode-began",
            Self::EpisodeEnded => "episode-ended",
            Self::Note => "note",
            Self::Administration => "administration",
            Self::Outcome => "outcome",
            Self::Weight => "weight",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        [
            Self::EpisodeBegan,
            Self::EpisodeEnded,
            Self::Note,
            Self::Administration,
            Self::Outcome,
            Self::Weight,
        ]
        .into_iter()
        .find(|kind| kind.path() == value)
    }
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Filter {
    #[default]
    All,
    Episodes,
    Notes,
    Doses,
    Measurements,
}

impl Filter {
    fn kinds(self) -> &'static [Kind] {
        match self {
            Self::All => &[],
            Self::Episodes => &[Kind::EpisodeBegan, Kind::EpisodeEnded],
            Self::Notes => &[Kind::Note],
            Self::Doses => &[Kind::Administration, Kind::Outcome],
            Self::Measurements => &[Kind::Weight],
        }
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Filters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<NaiveDate>,
    #[serde(default)]
    pub kind: Filter,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

impl Filters {
    pub(crate) fn range(&self, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
        match (self.from, self.to) {
            (None, None) => Some((today.checked_sub_days(Days::new(6))?, today)),
            (Some(from), Some(to)) if from <= to => Some((from, to)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
pub(crate) struct WeightPreference {
    pub visible: bool,
    pub revision: Option<Uuid>,
}

pub(crate) struct Viewer {
    pub subject: PersonId,
    pub account_person: PersonId,
    pub name: String,
    pub zone: Tz,
    pub preference: WeightPreference,
    calendar_membership: Option<i64>,
}

impl Viewer {
    pub(crate) fn stamp(&self, actor: &HistoryActor) -> String {
        let mut hash = Sha256::new();
        hash.update(actor.account_id().get().to_be_bytes());
        hash.update(self.subject.get().to_be_bytes());
        hash.update(self.calendar_membership.unwrap_or_default().to_be_bytes());
        hash.update(self.preference.revision.unwrap_or_default().as_bytes());
        hash.update([u8::from(self.preference.visible)]);
        hash.update(self.zone.name().as_bytes());
        hash.update(actor.provenance().reference.as_bytes());
        hex::encode(hash.finalize())
    }
}

pub(crate) async fn viewer(
    db: &DatabaseTransaction,
    actor: &HistoryActor,
    subject: PersonId,
) -> Result<Viewer, OperationError> {
    authorize_subject(db, actor, subject).await?;
    let scope = Query::select()
        .expr(Func::cust("pg_catalog.set_config").args([
            Expr::val("med_tracker.sharing_subject_id"),
            Expr::val(subject.get().to_string()),
            Expr::val(true),
        ]))
        .to_owned();
    db.execute_raw(db.get_database_backend().build(&scope))
        .await?;
    let name = person::Entity::find_by_id(subject.get())
        .select_only()
        .column(person::Column::Name)
        .into_tuple::<String>()
        .one(db)
        .await?
        .ok_or(OperationError::Forbidden)?;
    let calendar = calendar::Entity::find()
        .filter(calendar::Column::PersonId.eq(subject.get()))
        .order_by_desc(calendar::Column::JoinedAt)
        .order_by_desc(calendar::Column::Id)
        .one(db)
        .await?;
    let zone = calendar.as_ref().map_or(Ok(chrono_tz::UTC), |row| {
        row.timezone
            .parse()
            .map_err(|_| OperationError::unavailable("care_calendar_zone"))
    })?;
    let account = account::Entity::find_by_id(actor.account_id().get())
        .one(db)
        .await?
        .ok_or(OperationError::Unauthenticated)?;
    Ok(Viewer {
        subject,
        account_person: PersonId::from_database(account.person_id),
        calendar_membership: calendar.map(|row| row.id),
        name,
        zone,
        preference: preference(&account, subject),
    })
}

fn preference(account: &account::Model, subject: PersonId) -> WeightPreference {
    account.preferences[WEIGHT_PREFERENCE]
        .get(subject.get().to_string())
        .and_then(|value| WeightPreference::deserialize(value).ok())
        .unwrap_or_default()
}

pub(crate) async fn set_visibility(
    db: &DatabaseTransaction,
    actor: &HistoryActor,
    subject: PersonId,
    expected: Option<Uuid>,
    visible: bool,
) -> Result<(), OperationError> {
    let mut account = account::Entity::find_by_id(actor.account_id().get())
        .one(db)
        .await?
        .ok_or(OperationError::Unauthenticated)?;
    let current = preference(&account, subject);
    if current.revision != expected {
        return Err(OperationError::Conflict {
            code: "stale_timeline_weight_preference".into(),
            details: json!({}),
        });
    }
    let values = account
        .preferences
        .as_object_mut()
        .ok_or(OperationError::Unavailable)?
        .entry(WEIGHT_PREFERENCE)
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or(OperationError::Unavailable)?;
    values.insert(
        subject.get().to_string(),
        json!(WeightPreference {
            visible,
            revision: Some(Uuid::new_v4())
        }),
    );
    let preferences = std::mem::take(&mut account.preferences);
    let mut model = account.into_active_model();
    model.preferences = Set(preferences);
    model.updated_at = Set(Utc::now());
    model.update(db).await?;
    Ok(())
}

#[derive(Serialize)]
pub(crate) struct Row {
    kind: Kind,
    id: String,
    day: NaiveDate,
    clock: Option<String>,
    clock_day: Option<NaiveDate>,
    zone: Option<String>,
    offset: Option<String>,
    scheduled: bool,
    window_start: Option<NaiveDate>,
    window_end: Option<NaiveDate>,
    weight: Option<String>,
    medicine: Option<String>,
}

impl Row {
    fn new(row: timeline::Model, weight: Option<String>, medicine: Option<String>) -> Self {
        let clock_day = row
            .sort_at
            .zip(row.zone.as_ref().and_then(|zone| zone.parse::<Tz>().ok()))
            .map(|(instant, zone)| instant.and_utc().with_timezone(&zone).date_naive())
            .filter(|date| row.kind == Kind::Outcome && row.scheduled && *date != row.day);
        let offset = row
            .sort_at
            .zip(row.local_time)
            .and_then(|(instant, clock)| {
                if row.kind == Kind::Weight {
                    let seconds = row
                        .day
                        .and_time(clock)
                        .signed_duration_since(instant)
                        .num_seconds();
                    FixedOffset::east_opt(i32::try_from(seconds).ok()?).map(|offset| {
                        instant
                            .and_utc()
                            .with_timezone(&offset)
                            .format("%:z")
                            .to_string()
                    })
                } else {
                    row.zone.as_ref()?.parse::<Tz>().ok().map(|zone| {
                        instant
                            .and_utc()
                            .with_timezone(&zone)
                            .format("%:z")
                            .to_string()
                    })
                }
            });
        Self {
            kind: row.kind,
            id: row
                .reading_id
                .map_or_else(|| row.id.to_string(), |id| id.to_string()),
            day: row.day,
            clock: row.local_time.map(|time| time.format("%H:%M").to_string()),
            clock_day,
            zone: row.zone,
            offset,
            scheduled: row.scheduled,
            window_start: row.window_start,
            window_end: row.window_end,
            weight,
            medicine,
        }
    }

    pub(crate) fn path(&self) -> String {
        format!("{}/{}", self.kind.path(), self.id)
    }

    pub(crate) fn anchor(&self) -> String {
        format!("row-{}-{}", self.kind.path(), self.id)
    }

    pub(crate) fn day(&self) -> NaiveDate {
        self.day
    }

    pub(crate) fn timed(&self) -> bool {
        self.clock.is_some()
    }
}

pub(crate) struct Page {
    pub rows: Vec<Row>,
    pub next: Option<String>,
}

fn key(row: &timeline::Model) -> String {
    format!("{}-{}", row.kind.to_value(), row.id)
}

fn older_than(row: timeline::Model) -> Condition {
    use timeline::Column as C;
    let ties = Condition::any().add(C::Kind.lt(row.kind.to_value())).add(
        Condition::all()
            .add(C::Kind.eq(row.kind.to_value()))
            .add(C::Id.lt(row.id)),
    );
    let same_day = row.sort_at.map_or_else(
        || Condition::all().add(C::SortAt.is_null()).add(ties.clone()),
        |stamp| {
            Condition::any()
                .add(C::SortAt.is_null())
                .add(C::SortAt.lt(stamp))
                .add(Condition::all().add(C::SortAt.eq(stamp)).add(ties.clone()))
        },
    );
    Condition::any()
        .add(C::Day.lt(row.day))
        .add(Condition::all().add(C::Day.eq(row.day)).add(same_day))
}

pub(crate) async fn page(
    db: &DatabaseTransaction,
    viewer: &Viewer,
    filters: &Filters,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Page, OperationError> {
    use timeline::Column as C;
    let mut query = timeline::Entity::find()
        .filter(C::PersonId.eq(viewer.subject.get()))
        .filter(C::Day.between(from, to));
    let kinds = filters.kind.kinds();
    if !kinds.is_empty() {
        query = query.filter(C::Kind.is_in(kinds.iter().map(ActiveEnum::to_value)));
    }
    if let Some((kind, id)) = filters
        .after
        .as_deref()
        .and_then(|key| key.split_once('-'))
        .and_then(|(kind, id)| Some((kind.parse::<i32>().ok()?, id.parse::<i64>().ok()?)))
        && let Some(anchor) = query
            .clone()
            .filter(C::Kind.eq(kind))
            .filter(C::Id.eq(id))
            .one(db)
            .await?
    {
        query = query.filter(older_than(anchor));
    }
    let mut rows = query
        .order_by_desc(C::Day)
        .order_by_with_nulls(C::SortAt, Order::Desc, NullOrdering::Last)
        .order_by_desc(C::Kind)
        .order_by_desc(C::Id)
        .limit(PAGE_SIZE + 1)
        .all(db)
        .await?;
    let next = (rows.len() as u64 > PAGE_SIZE)
        .then(|| {
            rows.pop();
            rows.last().map(key)
        })
        .flatten();
    let mut weights = if viewer.preference.visible {
        let ids = rows.iter().filter_map(|row| row.reading_id);
        visible_weights(db, viewer.subject, ids).await?
    } else {
        HashMap::new()
    };
    let mut medicines = medicine_names(db, viewer.subject, &rows).await?;
    let rows = rows
        .into_iter()
        .map(|row| {
            let weight = row.reading_id.and_then(|id| weights.remove(&id));
            let medicine = medicines.remove(&(row.kind, row.id));
            Row::new(row, weight, medicine)
        })
        .collect();
    Ok(Page { rows, next })
}

async fn medicine_names(
    db: &DatabaseTransaction,
    subject: PersonId,
    rows: &[timeline::Model],
) -> Result<HashMap<(Kind, i64), String>, OperationError> {
    use record::Column as C;
    let administrations = rows
        .iter()
        .filter(|row| row.kind == Kind::Administration)
        .map(|row| row.id);
    let outcomes = rows
        .iter()
        .filter(|row| row.kind == Kind::Outcome)
        .map(|row| row.id);
    let names = record::Entity::find()
        .filter(C::PersonId.eq(subject.get()))
        .filter(
            Condition::any()
                .add(
                    Condition::all()
                        .add(C::Kind.eq(record::Kind::Administration.to_value()))
                        .add(C::Id.is_in(administrations)),
                )
                .add(
                    Condition::all()
                        .add(C::Kind.eq(record::Kind::DoseOutcome.to_value()))
                        .add(C::Id.is_in(outcomes)),
                ),
        )
        .select_only()
        .columns([C::Kind, C::Id, C::Title])
        .into_tuple::<(record::Kind, i64, Option<String>)>()
        .all(db)
        .await?;
    Ok(names
        .into_iter()
        .filter_map(|(kind, id, name)| {
            let kind = match kind {
                record::Kind::Administration => Kind::Administration,
                record::Kind::DoseOutcome => Kind::Outcome,
                record::Kind::HealthEvent
                | record::Kind::HealthEventEntry
                | record::Kind::HealthEventDoseLink => return None,
            };
            name.map(|name| ((kind, id), name))
        })
        .collect())
}

async fn visible_weights(
    db: &DatabaseTransaction,
    subject: PersonId,
    ids: impl Iterator<Item = Uuid>,
) -> Result<HashMap<Uuid, String>, OperationError> {
    use measurement::Column as C;
    let rows = measurement::Entity::find()
        .filter(C::PersonId.eq(subject.get()))
        .filter(C::DeletedAt.is_null())
        .filter(C::Kind.eq(MeasurementKind::BodyWeight.as_str()))
        .filter(C::Id.is_in(ids))
        .select_only()
        .columns([C::Id, C::Value, C::Unit])
        .into_tuple::<(Uuid, sea_orm::prelude::Decimal, String)>()
        .all(db)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, value, unit)| (id, format!("{} {unit}", value.round_dp(2).normalize())))
        .collect())
}

#[derive(Serialize)]
pub(crate) struct Detail {
    pub row: Row,
    pub record: Option<record::Model>,
    pub journal: Vec<entry::Model>,
    pub entry_id: Option<i64>,
    pub weight_recorder: Option<String>,
}

pub(crate) async fn source(
    db: &DatabaseTransaction,
    viewer: &Viewer,
    kind: Kind,
    key: &str,
) -> Result<Detail, OperationError> {
    use timeline::Column as C;
    let id = if kind == Kind::Weight {
        C::ReadingId.eq(key.parse::<Uuid>().map_err(|_| OperationError::NotFound)?)
    } else {
        C::Id.eq(key.parse::<i64>().map_err(|_| OperationError::NotFound)?)
    };
    let row = timeline::Entity::find()
        .filter(C::PersonId.eq(viewer.subject.get()))
        .filter(C::Kind.eq(kind.to_value()))
        .filter(id)
        .one(db)
        .await?
        .ok_or(OperationError::NotFound)?;
    let mut weight = None;
    let mut weight_recorder = None;
    let mut journal = Vec::new();
    let mut entry_id = None;
    let record = match kind {
        Kind::Weight => {
            let id = row.reading_id.ok_or(OperationError::NotFound)?;
            if viewer.preference.visible {
                weight = visible_weights(db, viewer.subject, std::iter::once(id))
                    .await?
                    .remove(&id);
                if weight.is_none() {
                    return Err(OperationError::NotFound);
                }
            }
            weight_recorder = measurement::Entity::find()
                .filter(measurement::Column::PersonId.eq(viewer.subject.get()))
                .filter(measurement::Column::DeletedAt.is_null())
                .filter(measurement::Column::Kind.eq(MeasurementKind::BodyWeight.as_str()))
                .filter(measurement::Column::Id.eq(id))
                .select_only()
                .column(measurement::Column::CreatedBy)
                .into_tuple::<String>()
                .one(db)
                .await?;
            None
        }
        Kind::Administration | Kind::Outcome => Some(
            load_record(
                db,
                viewer.subject,
                row.id,
                if kind == Kind::Administration {
                    record::Kind::Administration
                } else {
                    record::Kind::DoseOutcome
                },
            )
            .await?,
        ),
        _ => {
            let entries =
                entry::Entity::find().filter(entry::Column::PersonId.eq(viewer.subject.get()));
            let episode = if kind == Kind::Note {
                entry_id = Some(row.id);
                entries
                    .clone()
                    .filter(entry::Column::Id.eq(row.id))
                    .select_only()
                    .column(entry::Column::HealthEventId)
                    .into_tuple::<i64>()
                    .one(db)
                    .await?
                    .ok_or(OperationError::NotFound)?
            } else {
                row.id
            };
            journal = entries
                .filter(entry::Column::HealthEventId.eq(episode))
                .order_by_asc(entry::Column::OccurredOn)
                .order_by_asc(entry::Column::OccurredTime)
                .order_by_asc(entry::Column::Id)
                .all(db)
                .await?;
            Some(load_record(db, viewer.subject, episode, record::Kind::HealthEvent).await?)
        }
    };
    Ok(Detail {
        row: Row::new(row, weight, None),
        record,
        journal,
        entry_id,
        weight_recorder,
    })
}

async fn load_record(
    db: &DatabaseTransaction,
    subject: PersonId,
    id: i64,
    kind: record::Kind,
) -> Result<record::Model, OperationError> {
    record::Entity::find_by_id((id, kind))
        .filter(record::Column::PersonId.eq(subject.get()))
        .one(db)
        .await?
        .ok_or(OperationError::NotFound)
}
