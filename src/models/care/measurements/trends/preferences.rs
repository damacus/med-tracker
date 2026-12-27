use chrono::Utc;
use sea_orm::{ActiveModelTrait, EntityTrait, QuerySelect, Set, sea_query::LockType};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{Display, Period};
use crate::models::{access::TenantTransaction, entities::account, errors::OperationError};

const KEY: &str = "weight_trends";

pub(crate) enum Change {
    Display(Display),
    Period(Period),
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
struct SavedChoices {
    #[serde(flatten)]
    choices: Choices,
    #[serde(default)]
    implicit_display: bool,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Choices {
    pub display: Display,
    pub period: Period,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            display: Display::DirectionOnly,
            period: Period::Rolling,
        }
    }
}

impl Choices {
    pub(crate) fn stamp(self, tenant: &TenantTransaction, person: &str) -> String {
        let payload = (
            tenant.scope().actor.account_id,
            tenant.scope().household_id,
            person,
            self,
        );
        hex::encode(Sha256::digest(json!(payload).to_string()))
    }
}

fn saved(account: &account::Model, person: &str) -> SavedChoices {
    match account.preferences[KEY].get(format!("body_weight:{person}")) {
        None => SavedChoices {
            choices: Choices::default(),
            implicit_display: true,
        },
        Some(value) => SavedChoices::deserialize(value).unwrap_or(SavedChoices {
            choices: Choices::default(),
            implicit_display: false,
        }),
    }
}

pub(in crate::models::care) fn show_dashboard_weight(
    account: &account::Model,
    person: &str,
) -> bool {
    let saved = saved(account, person);
    saved.implicit_display || saved.choices.display == Display::ReadingsAndAverage
}

pub(in crate::models::care::measurements) fn read_from(
    account: &account::Model,
    person: &str,
) -> Choices {
    saved(account, person).choices
}

fn viewer(tenant: &TenantTransaction) -> i64 {
    tenant.scope().actor.account_id
}

pub(crate) async fn read(
    tenant: &TenantTransaction,
    person: &str,
) -> Result<Choices, OperationError> {
    super::super::store::authorize_view(tenant, person).await?;
    let account = account::Entity::find_by_id(viewer(tenant))
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::Unauthenticated)?;
    Ok(read_from(&account, person))
}

pub(crate) async fn write(
    tenant: &TenantTransaction,
    person: &str,
    expected: Choices,
    change: Change,
) -> Result<(), OperationError> {
    let mut account = account::Entity::find_by_id(viewer(tenant))
        .lock(LockType::NoKeyUpdate)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::Unauthenticated)?;
    super::super::store::authorize_view(tenant, person).await?;
    let current = saved(&account, person);
    if current.choices != expected {
        return Err(OperationError::Conflict {
            code: "stale_weight_trend_choices".into(),
            details: json!({}),
        });
    }
    let mut updated = current;
    match change {
        Change::Display(display) => {
            updated.choices.display = display;
            updated.implicit_display = false;
        }
        Change::Period(period) => updated.choices.period = period,
    }
    if current == updated {
        return Ok(());
    }
    let preferences = account
        .preferences
        .as_object_mut()
        .ok_or(OperationError::Unavailable)?;
    let values = preferences
        .entry(KEY)
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or(OperationError::Unavailable)?;
    values.insert(format!("body_weight:{person}"), json!(updated));
    let preferences = account.preferences.clone();
    let mut active: account::ActiveModel = account.into();
    active.preferences = Set(preferences);
    active.updated_at = Set(Utc::now());
    active.update(tenant.transaction()).await?;
    Ok(())
}

pub(crate) fn for_audit(preferences: &Value) -> Value {
    let mut public = preferences.clone();
    if let Some(fields) = public.as_object_mut() {
        fields.remove(KEY);
        fields.remove(crate::models::profile::health_timeline::WEIGHT_PREFERENCE);
    }
    public
}
