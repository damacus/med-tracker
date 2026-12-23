use crate::models::{entities::notification_preference, errors::OperationError};
use chrono::NaiveTime;
use sea_orm::{ColumnTrait, DatabaseTransaction, EntityTrait, QueryFilter, QuerySelect, Set};
use serde::Serialize;
use serde_json::{Value, json};

pub(crate) fn validation(field: &str, message: &str) -> OperationError {
    OperationError::Validation {
        details: json!({"errors":{field:[message]}}),
    }
}

pub(super) mod editing;
pub(super) mod history;
pub(super) mod portable;

pub(super) mod profile {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "person_dose_slots")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub person_id: i64,
        pub revision: i64,
        pub breakfast: Option<Time>,
        pub lunch: Option<Time>,
        pub tea_time: Option<Time>,
        pub bedtime: Option<Time>,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

pub(crate) use editing::update;
pub(crate) const NAMES: [&str; 4] = ["breakfast", "lunch", "tea_time", "bedtime"];
const LABELS: [&str; 4] = ["Breakfast", "Lunch", "Tea time", "Bedtime"];

#[derive(Serialize)]
pub(crate) struct Choice {
    pub(crate) name: &'static str,
    pub(crate) label: &'static str,
    pub(crate) time: Option<String>,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Times(pub(crate) [Option<NaiveTime>; 4]);

impl Times {
    pub(crate) fn choices(self) -> Vec<Choice> {
        NAMES
            .into_iter()
            .zip(LABELS)
            .zip(self.0)
            .map(|((name, label), time)| Choice {
                name,
                label,
                time: time.map(|v| v.format("%H:%M").to_string()),
            })
            .collect()
    }

    fn resolve(self, slots: &[usize]) -> Result<Vec<String>, OperationError> {
        slots
            .iter()
            .map(|&i| {
                self.0[i]
                    .map(|v| v.format("%H:%M").to_string())
                    .ok_or_else(|| {
                        validation("dose_slots", "Set a time for each selected dose slot")
                    })
            })
            .collect()
    }
}

pub(super) fn selected(value: &Value) -> Option<Vec<usize>> {
    let values = value.as_array()?;
    if !(1..=4).contains(&values.len()) {
        return None;
    }
    let mut result = Vec::new();
    for value in values {
        let name = value.as_str()?;
        let index = NAMES.iter().position(|&candidate| candidate == name)?;
        if result.contains(&index) {
            return None;
        }
        result.push(index);
    }
    Some(result)
}

pub(super) fn count(config: &Value) -> Option<i32> {
    let slots = selected(config.get("dose_slots")?)?;
    i32::try_from(slots.len()).ok()
}

pub(super) fn exceeds_maximum(config: &Value, maximum: Option<i32>) -> bool {
    count(config)
        .zip(maximum)
        .is_some_and(|(count, maximum)| count > maximum)
}

fn valid_count(kind: i32, count: usize) -> bool {
    (kind == 0 && count == 1) || (kind == 1 && (2..=4).contains(&count))
}

fn from_profile(row: profile::Model) -> (Times, i64) {
    (
        Times([row.breakfast, row.lunch, row.tea_time, row.bedtime]),
        row.revision,
    )
}

pub(crate) async fn read(
    db: &DatabaseTransaction,
    person: i64,
) -> Result<(Times, i64), OperationError> {
    if let Some(row) = profile::Entity::find_by_id(person).one(db).await? {
        return Ok(from_profile(row));
    }
    let prefs = notification_preference::Entity::find()
        .filter(notification_preference::Column::PersonId.eq(person))
        .one(db)
        .await?;
    Ok((
        prefs.map_or_else(Times::default, |row| {
            Times([
                row.morning_time,
                row.afternoon_time,
                row.evening_time,
                row.night_time,
            ])
        }),
        0,
    ))
}

pub(crate) async fn wizard_profiles(
    tenant: &crate::models::access::TenantTransaction,
) -> Result<std::collections::HashMap<i64, (Times, i64)>, OperationError> {
    let mut ids = super::guardian_declarations::manageable_subjects(tenant).await?;
    ids.push(tenant.membership().person_id);
    authorized_profiles(tenant, ids).await
}

pub(super) async fn authorized_profiles(
    tenant: &crate::models::access::TenantTransaction,
    ids: Vec<i64>,
) -> Result<std::collections::HashMap<i64, (Times, i64)>, OperationError> {
    let mut result: std::collections::HashMap<_, _> =
        ids.iter().map(|&id| (id, (Times::default(), 0))).collect();
    for row in notification_preference::Entity::find()
        .filter(notification_preference::Column::PersonId.is_in(ids.clone()))
        .all(tenant.transaction())
        .await?
    {
        result.insert(
            row.person_id,
            (
                Times([
                    row.morning_time,
                    row.afternoon_time,
                    row.evening_time,
                    row.night_time,
                ]),
                0,
            ),
        );
    }
    for row in profile::Entity::find()
        .filter(profile::Column::PersonId.is_in(ids))
        .all(tenant.transaction())
        .await?
    {
        result.insert(row.person_id, from_profile(row));
    }
    Ok(result)
}

pub(crate) async fn locked(
    db: &DatabaseTransaction,
    person: i64,
) -> Result<(Times, i64), OperationError> {
    if let Some(row) = profile::Entity::find_by_id(person)
        .lock_exclusive()
        .one(db)
        .await?
    {
        return Ok(from_profile(row));
    }
    let (seed, _) = read(db, person).await?;
    let [breakfast, lunch, tea_time, bedtime] = seed.0;
    profile::Entity::insert(profile::ActiveModel {
        person_id: Set(person),
        revision: Set(0),
        breakfast: Set(breakfast),
        lunch: Set(lunch),
        tea_time: Set(tea_time),
        bedtime: Set(bedtime),
    })
    .on_conflict(
        sea_orm::sea_query::OnConflict::column(profile::Column::PersonId)
            .do_nothing()
            .to_owned(),
    )
    .exec_without_returning(db)
    .await?;
    profile::Entity::find_by_id(person)
        .lock_exclusive()
        .one(db)
        .await?
        .map(from_profile)
        .ok_or(OperationError::Forbidden)
}

pub(super) async fn resolve_config(
    db: &DatabaseTransaction,
    person: i64,
    kind: i32,
    config: &mut Value,
) -> Result<(), OperationError> {
    if config.get("dose_slots").is_none() {
        return Ok(());
    }
    let (times, _) = locked(db, person).await?;
    apply(times, kind, config)
}

fn apply(times: Times, kind: i32, config: &mut Value) -> Result<(), OperationError> {
    let slots = if let Some(value) = config.get("dose_slots") {
        selected(value)
            .filter(|slots| valid_count(kind, slots.len()))
            .ok_or_else(|| {
                validation(
                    "dose_slots",
                    "Choose one slot for daily or two to four for multiple daily",
                )
            })?
    } else {
        return Ok(());
    };
    config["times"] = json!(times.resolve(&slots)?);
    Ok(())
}

pub(super) async fn reconcile_import(
    db: &DatabaseTransaction,
    person: i64,
    kind: i32,
    config: &Value,
    historical: bool,
) -> Result<(), OperationError> {
    use sea_orm::ActiveModelTrait;
    let invalid = || {
        validation(
            "dose_slots",
            "The imported schedule must include a resolved time for each selected dose slot",
        )
    };
    let subject = crate::models::ids::PersonId::from_database(person);
    if !super::person_schedules::sharing::clinical_authority(db, subject).await? {
        return Err(OperationError::Forbidden);
    }
    let slots = selected(&config["dose_slots"])
        .filter(|slots| valid_count(kind, slots.len()))
        .ok_or_else(invalid)?;
    let times = config["times"]
        .as_array()
        .filter(|times| times.len() == slots.len())
        .ok_or_else(invalid)?;
    let times = times
        .iter()
        .map(|value| {
            NaiveTime::parse_from_str(value.as_str().ok_or_else(invalid)?, "%H:%M")
                .map_err(|_| invalid())
        })
        .collect::<Result<Vec<_>, _>>()?;
    if historical {
        return Ok(());
    }
    let (before, revision) = locked(db, person).await?;
    let mut after = before;
    for (slot, time) in slots.into_iter().zip(times) {
        if after.0[slot].is_some_and(|existing| existing != time) {
            return Err(validation(
                "dose_slots",
                "The imported time conflicts with the person's current dose slot",
            ));
        }
        after.0[slot] = Some(time);
    }
    if before != after {
        let [breakfast, lunch, tea_time, bedtime] = after.0;
        profile::ActiveModel {
            person_id: Set(person),
            revision: Set(revision + 1),
            breakfast: Set(breakfast),
            lunch: Set(lunch),
            tea_time: Set(tea_time),
            bedtime: Set(bedtime),
        }
        .update(db)
        .await?;
    }
    Ok(())
}
