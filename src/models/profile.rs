pub(crate) mod account_access;
pub mod avatar;
pub(crate) mod avatar_choice;
pub(crate) mod builtin_avatar;
pub mod gravatar;
pub(crate) mod health_timeline;
pub(crate) mod personal_history;
pub(crate) mod self_account;
pub(crate) mod shell_identity;

use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    care::people,
    entities::{account, active_storage_attachment, person, version},
    errors::OperationError,
    identity::credentials::CredentialProvenance,
};
use chrono::{NaiveDate, Utc};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, QuerySelect, Set};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

const SHORTCUTS: [&str; 9] = [
    "dashboard",
    "inventory",
    "locations",
    "people",
    "finder",
    "medicine_reviews",
    "reports",
    "profile",
    "administration",
];

#[derive(Clone, Serialize)]
pub struct Snapshot {
    pub person_id: i64,
    pub account_id: i64,
    pub date_of_birth: NaiveDate,
    pub time_zone: String,
    pub gravatar_enabled: bool,
    pub mobile_shortcuts: Vec<String>,
    pub avatar_attached: bool,
}

#[derive(Default)]
pub struct Changes {
    pub date_of_birth: Option<NaiveDate>,
    pub time_zone: Option<String>,
    pub gravatar_enabled: Option<bool>,
    pub mobile_shortcuts: Option<Vec<String>>,
}

pub fn supported_zones() -> Vec<(String, String)> {
    let retained: BTreeMap<String, String> =
        serde_json::from_str(include_str!("identity/rails_time_zones.json"))
            .expect("Retained Rails timezone mapping must be valid");
    let mut zones = retained.into_iter().collect::<Vec<_>>();
    for zone in ["UTC", "Europe/London"] {
        if !zones.iter().any(|(_, value)| value == zone) {
            zones.push((zone.to_owned(), zone.to_owned()));
        }
    }
    zones
}

fn valid_zone(value: &str) -> bool {
    value.is_empty()
        || value.parse::<chrono_tz::Tz>().is_ok()
        || supported_zones().iter().any(|(name, _)| name == value)
}

pub fn validate(changes: &Changes) -> Result<(), OperationError> {
    if changes
        .time_zone
        .as_deref()
        .is_some_and(|zone| !valid_zone(zone))
    {
        return Err(validation("time_zone", "is invalid"));
    }
    if let Some(shortcuts) = &changes.mobile_shortcuts {
        let unique = shortcuts.iter().collect::<HashSet<_>>();
        if !(1..=3).contains(&shortcuts.len())
            || unique.len() != shortcuts.len()
            || shortcuts
                .iter()
                .any(|item| !SHORTCUTS.contains(&item.as_str()))
        {
            return Err(validation(
                "mobile_shortcuts",
                "must contain one to three unique shortcuts",
            ));
        }
    }
    Ok(())
}

pub fn parse_date(value: &str) -> Result<NaiveDate, OperationError> {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes
            .iter()
            .enumerate()
            .any(|(index, byte)| index != 4 && index != 7 && !byte.is_ascii_digit())
    {
        return Err(validation("date_of_birth", "is invalid"));
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|_| validation("date_of_birth", "is invalid"))
}

pub fn validation(field: &str, message: &str) -> OperationError {
    OperationError::Validation {
        details: json!({field: [message]}),
    }
}

pub(crate) async fn linked_person(
    tenant: &TenantTransaction,
    account_id: i64,
    access_level: PersonAccess,
) -> Result<person::Model, OperationError> {
    linked_person_scoped(tenant, account_id, access_level, OperationError::Forbidden).await
}

pub(crate) async fn linked_person_scoped(
    tenant: &TenantTransaction,
    account_id: i64,
    access_level: PersonAccess,
    out_of_scope: OperationError,
) -> Result<person::Model, OperationError> {
    access::recheck(tenant).await?;
    let linked_account = account::Entity::find_by_id(account_id)
        .one(tenant.transaction())
        .await?
        .ok_or_else(|| out_of_scope.clone())?;
    let person_id = tenant.membership().person_id;
    if linked_account.person_id != person_id {
        return Err(out_of_scope);
    }
    let current = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.eq(person_id))
        .one(tenant.transaction())
        .await?
        .ok_or_else(|| out_of_scope.clone())?;
    if access::can_access_person(tenant, current.id, access_level).await? {
        Ok(current)
    } else {
        Err(out_of_scope)
    }
}

async fn snapshot(
    tenant: &TenantTransaction,
    current: &person::Model,
    account: &account::Model,
) -> Result<Snapshot, OperationError> {
    let preferences = &account.preferences;
    let avatar_attached = avatar::attachment(tenant, account.id, PersonAccess::View)
        .await?
        .is_some();
    let time_zone = preferences["time_zone"]
        .as_str()
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            crate::models::settings::text(tenant.settings(), &["time_zone"])
                .unwrap_or("UTC")
                .to_owned()
        });
    Ok(Snapshot {
        person_id: current.id,
        account_id: account.id,
        date_of_birth: current
            .date_of_birth
            .ok_or_else(|| validation("date_of_birth", "can't be blank"))?,
        time_zone,
        gravatar_enabled: gravatar::enabled(preferences),
        mobile_shortcuts: preferences["mobile_shortcuts"]
            .as_array()
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_else(|| vec!["dashboard".into(), "inventory".into(), "finder".into()]),
        avatar_attached,
    })
}

pub async fn read(tenant: &TenantTransaction, account_id: i64) -> Result<Snapshot, OperationError> {
    let current = linked_person_scoped(
        tenant,
        account_id,
        PersonAccess::View,
        OperationError::NotFound,
    )
    .await?;
    let account = account::Entity::find_by_id(account_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::Unauthenticated)?;
    snapshot(tenant, &current, &account).await
}

pub async fn update(
    tenant: &TenantTransaction,
    account_id: i64,
    changes: Changes,
    today: NaiveDate,
    provenance: Option<&CredentialProvenance>,
) -> Result<Snapshot, OperationError> {
    validate(&changes)?;
    let account = account::Entity::find_by_id(account_id)
        .lock(sea_orm::sea_query::LockType::NoKeyUpdate)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::Unauthenticated)?;
    let current = linked_person(tenant, account_id, PersonAccess::Manage).await?;
    let person = if let Some(date) = changes.date_of_birth {
        people::update(
            tenant,
            &current.id.to_string(),
            people::PersonUpdateInput {
                date_of_birth: people::UpdateField::Value(date),
                ..Default::default()
            },
            today,
            provenance,
        )
        .await?
    } else {
        current
    };
    let account = save_preferences(tenant, account, changes).await?;
    snapshot(tenant, &person, &account).await
}

pub async fn update_preferences(
    tenant: &TenantTransaction,
    account_id: i64,
    changes: Changes,
) -> Result<(), OperationError> {
    validate(&changes)?;
    if changes.date_of_birth.is_some() {
        return Err(validation("profile", "contains an unsupported field"));
    }
    linked_person(tenant, account_id, PersonAccess::Manage).await?;
    let account = account::Entity::find_by_id(account_id)
        .lock(sea_orm::sea_query::LockType::NoKeyUpdate)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::Unauthenticated)?;
    save_preferences(tenant, account, changes).await?;
    Ok(())
}

async fn save_preferences(
    tenant: &TenantTransaction,
    mut account: account::Model,
    changes: Changes,
) -> Result<account::Model, OperationError> {
    let account_id = account.id;
    let mut preferences = account.preferences.as_object().cloned().unwrap_or_default();
    if let Some(zone) = changes.time_zone {
        preferences.insert("time_zone".into(), json!(zone));
    }
    let source_change = if let Some(enabled) = changes.gravatar_enabled {
        preferences.insert("gravatar_enabled".into(), json!(enabled));
        avatar_choice::apply_api_display_change(
            tenant.transaction(),
            crate::models::ids::AccountId::from_database(account_id),
            avatar_choice::ApiDisplayChange::Gravatar(enabled),
        )
        .await?
    } else {
        None
    };
    if let Some(shortcuts) = changes.mobile_shortcuts {
        preferences.insert("mobile_shortcuts".into(), json!(shortcuts));
    }
    if Value::Object(preferences.clone()) != account.preferences || source_change.is_some() {
        let before =
            crate::models::care::measurements::trends::preferences::for_audit(&account.preferences);
        let mut active: account::ActiveModel = account.into();
        active.preferences = Set(Value::Object(preferences));
        active.updated_at = Set(Utc::now());
        account = active.update(tenant.transaction()).await?;
        let mut object = json!({"preferences":before});
        let after =
            crate::models::care::measurements::trends::preferences::for_audit(&account.preferences);
        let mut object_changes = json!({"preferences":[before,after]});
        if let Some(change) = source_change {
            object["avatar_source"] = json!(change[0]);
            object_changes["avatar_source"] = json!(change);
        }
        version::ActiveModel {
            item_type: Set("Account".into()),
            item_id: Set(account.id),
            event: Set("update".into()),
            object: Set(Some(object.to_string())),
            object_changes: Set(Some(object_changes.to_string())),
        whodunnit: Set(Some(tenant.scope().actor.account_id.to_string())),
            request_id: Set(Some(tenant.scope().request_id.clone())),
            household_id: Set(Some(tenant.scope().household_id)),
            actor_membership_id: Set(Some(tenant.membership().id)),
            audit_context: Set(json!({"policy_class":"PersonPolicy","policy_query":"update?","actor_account_id":account_id,"household_id":tenant.scope().household_id,"request_id":tenant.scope().request_id})),
            created_at: Set(Some(Utc::now().naive_utc())),
            ..Default::default()
        }.insert(tenant.transaction()).await?;
    }
    Ok(account)
}
pub(crate) mod care_history;
