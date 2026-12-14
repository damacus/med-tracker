use super::{avatar, builtin_avatar, gravatar};
use crate::models::{
    access::{Actor, person_queries},
    entities::{account, person, version},
    errors::OperationError,
    identity::credentials::CredentialProvenance,
    ids::AccountId,
};
use chrono::Utc;
use sea_orm::{ActiveModelTrait, DatabaseTransaction, EntityTrait, QuerySelect, Set};
use serde_json::{Map, Value, json};

pub(crate) mod managed;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Automatic = 0,
    BuiltIn = 1,
    Photo = 2,
    Gravatar = 3,
}

impl Source {
    pub(crate) fn from_code(code: i32) -> Self {
        match code {
            0 => Self::Automatic,
            2 => Self::Photo,
            3 => Self::Gravatar,
            _ => Self::BuiltIn,
        }
    }

    pub(crate) fn shows_photo(self) -> bool {
        matches!(self, Self::Automatic | Self::Photo)
    }

    pub(crate) fn can_show_gravatar(self, has_upload: bool) -> bool {
        self == Self::Gravatar || (self == Self::Automatic && !has_upload)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::BuiltIn => "built_in",
            Self::Photo => "photo",
            Self::Gravatar => "gravatar",
        }
    }
}

pub(crate) enum Choice {
    BuiltIn(builtin_avatar::BuiltInAvatar),
    Photo,
    Gravatar(bool),
    PhotoRemoved,
}

pub(super) enum ApiDisplayChange {
    Gravatar(bool),
    Upload,
}

pub(super) async fn apply_api_display_change(
    transaction: &DatabaseTransaction,
    account_id: AccountId,
    change: ApiDisplayChange,
) -> Result<Option<[&'static str; 2]>, OperationError> {
    let current = lock_self(transaction, account_id).await?;
    let previous = Source::from_code(current.avatar_source);
    let next = match (change, previous) {
        (ApiDisplayChange::Upload, _) | (ApiDisplayChange::Gravatar(true), Source::Photo) => {
            Source::Automatic
        }
        (ApiDisplayChange::Gravatar(true), Source::BuiltIn) => Source::Gravatar,
        (ApiDisplayChange::Gravatar(false), Source::Gravatar) => Source::BuiltIn,
        _ => previous,
    };
    if next == previous {
        return Ok(None);
    }
    let mut active: person::ActiveModel = current.into();
    active.avatar_source = Set(next as i32);
    active.update(transaction).await?;
    Ok(Some([previous.name(), next.name()]))
}

pub(crate) async fn lock_self(
    transaction: &DatabaseTransaction,
    account_id: AccountId,
) -> Result<person::Model, OperationError> {
    person_queries::account_person(Actor {
        account_id: account_id.get(),
    })
    .lock_exclusive()
    .one(transaction)
    .await?
    .ok_or(OperationError::Unauthenticated)
}

pub(crate) async fn write_self(
    transaction: &DatabaseTransaction,
    account_id: AccountId,
    current: person::Model,
    choice: Choice,
    request_id: &str,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    let previous = Source::from_code(current.avatar_source);
    let (key, source, consent) = match choice {
        Choice::BuiltIn(avatar) => (avatar.code(), Source::BuiltIn, false),
        Choice::Photo => {
            if avatar::account_attachment(transaction, account_id)
                .await?
                .is_none()
            {
                return Err(super::validation("avatar", "has no saved upload"));
            }
            (current.avatar_key, Source::Photo, false)
        }
        Choice::Gravatar(true) => (current.avatar_key, Source::Gravatar, true),
        Choice::Gravatar(false) if previous == Source::Gravatar => {
            (current.avatar_key, Source::BuiltIn, false)
        }
        Choice::Gravatar(false) => (current.avatar_key, previous, false),
        Choice::PhotoRemoved if previous == Source::Photo => {
            (current.avatar_key, Source::BuiltIn, false)
        }
        Choice::PhotoRemoved => return Ok(()),
    };
    let account = account::Entity::find_by_id(account_id.get())
        .one(transaction)
        .await?
        .filter(|account| account.person_id == current.id)
        .ok_or(OperationError::Unauthenticated)?;
    let consent_before = gravatar::enabled(&account.preferences);
    let mut before = Map::new();
    let mut changes = Map::new();
    let person_id = current.id;
    if current.avatar_key != key || previous != source {
        if current.avatar_key != key {
            let previous_key = builtin_avatar::key(current.avatar_key);
            before.insert("avatar_key".into(), json!(previous_key));
            changes.insert(
                "avatar_key".into(),
                json!([previous_key, builtin_avatar::key(key)]),
            );
        }
        if previous != source {
            before.insert("avatar_source".into(), json!(previous.name()));
            changes.insert(
                "avatar_source".into(),
                json!([previous.name(), source.name()]),
            );
        }
        update_display(transaction, current, key, source).await?;
    }
    if consent_before != consent {
        let mut preferences = account.preferences.clone();
        preferences
            .as_object_mut()
            .ok_or(OperationError::Unavailable)?
            .insert("gravatar_enabled".into(), json!(consent));
        let mut active: account::ActiveModel = account.into();
        active.preferences = Set(preferences);
        active.updated_at = Set(Utc::now());
        active.update(transaction).await?;
        before.insert("gravatar_enabled".into(), json!(consent_before));
        changes.insert("gravatar_enabled".into(), json!([consent_before, consent]));
    }
    if !changes.is_empty() {
        version::ActiveModel {
            item_type: Set("Person".into()),
            item_id: Set(person_id),
            event: Set("update".into()),
            object: Set(Some(Value::Object(before).to_string())),
            object_changes: Set(Some(Value::Object(changes).to_string())),
            whodunnit: Set(Some(account_id.get().to_string())),
            request_id: Set(Some(request_id.to_owned())),
            audit_context: Set(json!({
                "actor_account_id": account_id.get(), "actor_person_id": person_id,
                "request_id": request_id, "server_trace_id": uuid::Uuid::new_v4().to_string(),
                "authentication_method": provenance.method.label(),
                "session_reference": format!("{}:{}", provenance.method.reference_prefix(), provenance.reference),
                "policy_query": "update_own_avatar_choice",
            })),
            created_at: Set(Some(Utc::now().naive_utc())),
            ..Default::default()
        }.insert(transaction).await?;
    }
    Ok(())
}

async fn update_display(
    transaction: &DatabaseTransaction,
    current: person::Model,
    key: i32,
    source: Source,
) -> Result<(), OperationError> {
    let mut active: person::ActiveModel = current.into();
    active.avatar_key = Set(key);
    active.avatar_source = Set(source as i32);
    active.update(transaction).await?;
    Ok(())
}
