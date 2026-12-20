use chrono::Duration;
use std::collections::HashMap;

use super::*;

mod projection {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "follow_up_reminders")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub task_id: Uuid,
        pub owner_account_id: i64,
        pub person_id: i64,
        pub household_id: i64,
        pub due_at: DateTimeUtc,
    }

    #[derive(Clone, Copy, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub(super) async fn cancel(
    tenant: &TenantTransaction,
    subject: PersonId,
    task: Uuid,
) -> Result<(), OperationError> {
    projection::Entity::delete_many()
        .filter(projection::Column::TaskId.eq(task))
        .filter(projection::Column::OwnerAccountId.eq(tenant.scope().actor.account_id))
        .filter(projection::Column::PersonId.eq(subject.get()))
        .exec(tenant.transaction())
        .await?;
    Ok(())
}

pub(super) async fn set(
    tenant: &TenantTransaction,
    subject: PersonId,
    task: Uuid,
    due: DateTime<Utc>,
) -> Result<(), OperationError> {
    if due <= Utc::now() {
        return Err(OperationError::Validation {
            details: json!({"error":"Choose a reminder time in the future"}),
        });
    }
    cancel(tenant, subject, task).await?;
    projection::Entity::insert(projection::ActiveModel {
        task_id: Set(task),
        owner_account_id: Set(tenant.scope().actor.account_id),
        person_id: Set(subject.get()),
        household_id: Set(tenant.scope().household_id),
        due_at: Set(due),
    })
    .exec(tenant.transaction())
    .await?;
    Ok(())
}

fn own(tenant: &TenantTransaction, person: PersonId) -> sea_orm::Select<projection::Entity> {
    projection::Entity::find()
        .filter(projection::Column::OwnerAccountId.eq(tenant.scope().actor.account_id))
        .filter(projection::Column::PersonId.eq(person.get()))
}

pub(super) async fn for_plan(
    tenant: &TenantTransaction,
    person: PersonId,
) -> Result<HashMap<Uuid, DateTime<Utc>>, OperationError> {
    Ok(own(tenant, person)
        .all(tenant.transaction())
        .await?
        .into_iter()
        .map(|row| (row.task_id, row.due_at))
        .collect())
}

pub(crate) async fn due(
    tenant: &TenantTransaction,
    now: DateTime<Utc>,
) -> Result<Vec<(Uuid, DateTime<Utc>)>, OperationError> {
    let person = PersonId::from_database(tenant.membership().person_id);
    if !can_edit(tenant, person).await? {
        return Ok(Vec::new());
    }
    Ok(own(tenant, person)
        .filter(projection::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(projection::Column::DueAt.gt(now - Duration::hours(1)))
        .filter(projection::Column::DueAt.lte(now))
        .select_only()
        .column(projection::Column::TaskId)
        .column(projection::Column::DueAt)
        .into_tuple::<(Uuid, DateTime<Utc>)>()
        .all(tenant.transaction())
        .await?)
}

pub(crate) async fn has_due(
    tenant: &TenantTransaction,
    now: DateTime<Utc>,
) -> Result<bool, OperationError> {
    let person = PersonId::from_database(tenant.membership().person_id);
    Ok(own(tenant, person)
        .filter(projection::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(projection::Column::DueAt.lte(now))
        .select_only()
        .column(projection::Column::TaskId)
        .into_tuple::<Uuid>()
        .one(tenant.transaction())
        .await?
        .is_some())
}
