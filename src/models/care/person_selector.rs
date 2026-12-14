use crate::models::{
    access::TenantTransaction,
    entities::{account, active_storage_attachment, person},
    errors::OperationError,
    ids::PersonId,
    profile,
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Serialize)]
pub(crate) struct PersonOption {
    pub id: PersonId,
    pub name: String,
    pub initials: String,
    pub avatar_key: Option<&'static str>,
    pub avatar: bool,
    pub gravatar_url: Option<String>,
}

pub(crate) async fn options(
    tenant: &TenantTransaction,
    people: &[person::Model],
) -> Result<Vec<PersonOption>, OperationError> {
    let db = tenant.transaction();
    let household = tenant.scope().household_id;
    let linked_people = account::Entity::find()
        .filter(account::Column::PersonId.is_in(people.iter().map(|person| person.id)))
        .all(db)
        .await?
        .into_iter()
        .map(|account| account.person_id)
        .collect::<HashSet<_>>();
    let mut attachments: HashSet<i64> = active_storage_attachment::Entity::find()
        .filter(active_storage_attachment::Column::HouseholdId.eq(household))
        .filter(active_storage_attachment::Column::RecordType.eq("Person"))
        .filter(active_storage_attachment::Column::Name.eq("avatar"))
        .filter(
            active_storage_attachment::Column::RecordId.is_in(
                people
                    .iter()
                    .filter(|person| !linked_people.contains(&person.id))
                    .map(|person| person.id)
                    .collect::<Vec<_>>(),
            ),
        )
        .all(db)
        .await?
        .into_iter()
        .map(|row| row.record_id)
        .collect();
    attachments.extend(
        profile::avatar::account_avatar_people(
            tenant,
            &people.iter().map(|person| person.id).collect::<Vec<_>>(),
        )
        .await?,
    );
    let gravatars = profile::gravatar::for_visible_people(tenant, people, &attachments).await?;
    Ok(people
        .iter()
        .map(|person| PersonOption {
            id: PersonId::from_database(person.id),
            initials: initials(&person.name),
            name: person.name.clone(),
            avatar_key: profile::builtin_avatar::key(person.avatar_key),
            avatar: profile::avatar_choice::Source::from_code(person.avatar_source).shows_photo()
                && attachments.contains(&person.id),
            gravatar_url: gravatars.get(&person.id).cloned(),
        })
        .collect())
}

pub(crate) fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}
