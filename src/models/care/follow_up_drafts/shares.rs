use sea_orm::{
    Condition, QueryTrait,
    sea_query::{Alias, Expr, ExprTrait, Query},
};

use super::*;
use crate::models::entities::{account, carer_relationship, grant, membership, person};

mod projection {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "follow_up_task_shares")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub task_id: Uuid,
        pub owner_account_id: i64,
        pub person_id: i64,
        pub household_id: i64,
        pub recipient_id: i64,
        pub grant_id: i64,
        pub recipient_joined_at: DateTime,
        pub grant_updated_at: DateTime,
        pub relationship_updated_at: DateTime,
        pub wording: String,
    }

    #[derive(Clone, Copy, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

#[derive(Serialize)]
pub(crate) struct Carer {
    id: i64,
    name: String,
}

#[derive(Serialize)]
pub(crate) struct SharedTask {
    person: String,
    wording: String,
}

#[derive(Serialize)]
pub(crate) struct SharePage {
    revision: i64,
    wording: String,
    carers: Vec<Carer>,
    shared_with: Vec<Carer>,
}

struct Eligible {
    grant: grant::Model,
    care: carer_relationship::Model,
    member: membership::Model,
}

fn live_grants(household_id: i64, subject: PersonId) -> sea_orm::Select<grant::Entity> {
    use sea_orm::sea_query::Func;
    let now = Func::cust("timezone").args([Expr::val("UTC"), Func::cust("clock_timestamp").into()]);
    grant::Entity::find()
        .filter(grant::Column::HouseholdId.eq(household_id))
        .filter(grant::Column::PersonId.eq(subject.get()))
        .filter(grant::Column::RevokedAt.is_null())
        .filter(grant::Column::AccessLevel.is_in(["view", "record", "manage"]))
        .filter(grant::Column::CarerRelationshipId.is_not_null())
        .filter(
            Condition::any()
                .add(grant::Column::ExpiresAt.is_null())
                .add(Expr::col(grant::Column::ExpiresAt.as_column_ref()).gt(now)),
        )
}

fn live_relationships(
    household_id: i64,
    subject: PersonId,
) -> sea_orm::Select<carer_relationship::Entity> {
    let declaration = Alias::new("declaration");
    let current_declaration = Query::select()
        .expr(1)
        .from_as(
            (Alias::new("public"), Alias::new("guardian_declarations")),
            declaration.clone(),
        )
        .and_where(Expr::col((declaration.clone(), "id")).equals((
            carer_relationship::Entity,
            carer_relationship::Column::GuardianDeclarationId,
        )))
        .and_where(
            Expr::col((declaration.clone(), "guardian_person_id")).equals((
                carer_relationship::Entity,
                carer_relationship::Column::CarerId,
            )),
        )
        .and_where(
            Expr::col((declaration.clone(), "subject_person_id")).equals((
                carer_relationship::Entity,
                carer_relationship::Column::PatientId,
            )),
        )
        .and_where(Expr::col((declaration.clone(), "withdrawn_at")).is_null())
        .and_where(Expr::col((declaration, "superseded_at")).is_null())
        .to_owned();
    carer_relationship::Entity::find()
        .filter(
            Condition::any()
                .add(carer_relationship::Column::GuardianDeclarationId.is_null())
                .add(Expr::exists(current_declaration)),
        )
        .filter(carer_relationship::Column::HouseholdId.eq(household_id))
        .filter(carer_relationship::Column::Active.eq(true))
        .filter(carer_relationship::Column::PatientId.eq(subject.get()))
        .filter(carer_relationship::Column::CarerId.ne(subject.get()))
}

fn live_members(household_id: i64) -> sea_orm::Select<membership::Entity> {
    membership::Entity::find()
        .filter(membership::Column::HouseholdId.eq(household_id))
        .filter(membership::Column::Status.eq("active"))
        .filter(membership::Column::RevokedAt.is_null())
        .filter(
            membership::Column::PersonId.in_subquery(
                account::Entity::find()
                    .select_only()
                    .column(account::Column::PersonId)
                    .filter(account::Column::Active.eq(true))
                    .filter(account::Column::Status.eq(2))
                    .into_query(),
            ),
        )
}

fn recipient_current(household_id: i64, subject: PersonId, recipient: &Eligible) -> Expr {
    let member = &recipient.member;
    let care = &recipient.care;
    let grant = &recipient.grant;
    let membership = live_members(household_id)
        .filter(membership::Column::Id.eq(member.id))
        .filter(membership::Column::PersonId.eq(member.person_id))
        .filter(membership::Column::JoinedAt.eq(member.joined_at))
        .select_only()
        .column(membership::Column::Id)
        .into_query();
    let relationship = live_relationships(household_id, subject)
        .filter(carer_relationship::Column::Id.eq(care.id))
        .filter(carer_relationship::Column::CarerId.eq(member.person_id))
        .filter(carer_relationship::Column::UpdatedAt.eq(care.updated_at))
        .select_only()
        .column(carer_relationship::Column::Id)
        .into_query();
    Expr::exists(
        live_grants(household_id, subject)
            .filter(grant::Column::Id.eq(grant.id))
            .filter(grant::Column::UpdatedAt.eq(grant.updated_at))
            .filter(grant::Column::HouseholdMembershipId.in_subquery(membership))
            .filter(grant::Column::CarerRelationshipId.in_subquery(relationship))
            .select_only()
            .column(grant::Column::Id)
            .into_query(),
    )
}

async fn eligible(
    tenant: &TenantTransaction,
    subject: PersonId,
) -> Result<Vec<Eligible>, OperationError> {
    let household_id = tenant.scope().household_id;
    let grants = live_grants(household_id, subject)
        .all(tenant.transaction())
        .await?;
    let relationships = live_relationships(household_id, subject)
        .filter(
            carer_relationship::Column::Id.is_in(
                grants
                    .iter()
                    .filter_map(|grant| grant.carer_relationship_id),
            ),
        )
        .all(tenant.transaction())
        .await?;
    let members = live_members(household_id)
        .filter(
            membership::Column::Id.is_in(grants.iter().map(|grant| grant.household_membership_id)),
        )
        .all(tenant.transaction())
        .await?;
    Ok(grants
        .into_iter()
        .filter_map(|grant| {
            let member = members
                .iter()
                .find(|member| member.id == grant.household_membership_id)?;
            let care = relationships.iter().find(|care| {
                Some(care.id) == grant.carer_relationship_id && care.carer_id == member.person_id
            })?;
            Some(Eligible {
                grant,
                care: care.clone(),
                member: member.clone(),
            })
        })
        .collect())
}

async fn reviewed_task(
    tenant: &TenantTransaction,
    subject: PersonId,
    task_id: Uuid,
    lock: bool,
) -> Result<(i64, ReviewedItem), OperationError> {
    authorize(tenant, subject).await?;
    let query = scoped(tenant, subject);
    let query = if lock { query.lock_exclusive() } else { query };
    let draft = query
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    let task = decode::<Vec<ReviewedItem>>(draft.reviewed)?
        .into_iter()
        .find(|item| item.id == task_id && !matches!(item.kind, Kind::Question))
        .ok_or(OperationError::NotFound)?;
    Ok((draft.revision, task))
}

pub(crate) async fn picker(
    tenant: &TenantTransaction,
    subject: PersonId,
    task: Uuid,
) -> Result<(SharePage, Expr), OperationError> {
    let (revision, item) = reviewed_task(tenant, subject, task, false).await?;
    let relationships = eligible(tenant, subject).await?;
    let shares = projection::Entity::find()
        .filter(projection::Column::OwnerAccountId.eq(tenant.scope().actor.account_id))
        .filter(projection::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(projection::Column::TaskId.eq(task))
        .all(tenant.transaction())
        .await?;
    let people = access::person_queries::household_people(tenant.scope())
        .filter(
            person::Column::Id.is_in(
                relationships
                    .iter()
                    .map(|recipient| recipient.care.carer_id),
            ),
        )
        .all(tenant.transaction())
        .await?;
    let mut carers = Vec::new();
    let mut shared_with = Vec::new();
    let mut disclosure = current(tenant, subject, revision);
    for recipient in relationships {
        let Eligible {
            grant,
            care: relationship,
            member,
        } = &recipient;
        let Some(person) = people
            .iter()
            .find(|person| person.id == relationship.carer_id)
        else {
            continue;
        };
        disclosure = disclosure.and(recipient_current(
            tenant.scope().household_id,
            subject,
            &recipient,
        ));
        let carer = Carer {
            id: grant.household_membership_id,
            name: person.name.clone(),
        };
        if shares.iter().any(|share| {
            share.recipient_id == carer.id
                && share.recipient_joined_at == member.joined_at
                && share.grant_id == grant.id
                && share.grant_updated_at == grant.updated_at
                && share.relationship_updated_at == relationship.updated_at
        }) {
            shared_with.push(carer);
        } else {
            carers.push(carer);
        }
    }
    carers.sort_by(|left, right| left.name.cmp(&right.name));
    shared_with.sort_by(|left, right| left.name.cmp(&right.name));
    Ok((
        SharePage {
            revision,
            wording: item.evidence.wording,
            carers,
            shared_with,
        },
        disclosure,
    ))
}

pub(crate) async fn share(
    tenant: &TenantTransaction,
    subject: PersonId,
    task: Uuid,
    recipient: i64,
    revision: i64,
) -> Result<(), OperationError> {
    let (current, item) = reviewed_task(tenant, subject, task, true).await?;
    if current != revision {
        return Err(stale());
    }
    let Eligible {
        grant,
        care: relationship,
        member,
    } = eligible(tenant, subject)
        .await?
        .into_iter()
        .find(|candidate| candidate.member.id == recipient)
        .ok_or(OperationError::NotFound)?;
    stop(tenant, subject, task, recipient).await?;
    projection::Entity::insert(projection::ActiveModel {
        id: Set(Uuid::new_v4()),
        task_id: Set(task),
        owner_account_id: Set(tenant.scope().actor.account_id),
        person_id: Set(subject.get()),
        household_id: Set(tenant.scope().household_id),
        recipient_id: Set(recipient),
        grant_id: Set(grant.id),
        recipient_joined_at: Set(member.joined_at),
        grant_updated_at: Set(grant.updated_at),
        relationship_updated_at: Set(relationship.updated_at),
        wording: Set(item.evidence.wording),
    })
    .exec(tenant.transaction())
    .await?;
    bump_revision(tenant, subject, current).await
}

async fn stop(
    tenant: &TenantTransaction,
    subject: PersonId,
    task: Uuid,
    recipient: i64,
) -> Result<(), OperationError> {
    authorize(tenant, subject).await?;
    projection::Entity::delete_many()
        .filter(projection::Column::OwnerAccountId.eq(tenant.scope().actor.account_id))
        .filter(projection::Column::PersonId.eq(subject.get()))
        .filter(projection::Column::TaskId.eq(task))
        .filter(projection::Column::RecipientId.eq(recipient))
        .exec(tenant.transaction())
        .await?;
    Ok(())
}

async fn bump_revision(
    tenant: &TenantTransaction,
    subject: PersonId,
    revision: i64,
) -> Result<(), OperationError> {
    let next = revision.checked_add(1).ok_or_else(stale)?;
    draft::Entity::update_many()
        .col_expr(draft::Column::Revision, Expr::val(next))
        .filter(draft::Column::OwnerAccountId.eq(tenant.scope().actor.account_id))
        .filter(draft::Column::PersonId.eq(subject.get()))
        .filter(draft::Column::Revision.eq(revision))
        .exec(tenant.transaction())
        .await?;
    Ok(())
}

pub(crate) async fn stop_sharing(
    tenant: &TenantTransaction,
    subject: PersonId,
    task: Uuid,
    recipient: i64,
    revision: i64,
) -> Result<(), OperationError> {
    let (current, _) = reviewed_task(tenant, subject, task, true).await?;
    if current != revision {
        return Err(stale());
    }
    stop(tenant, subject, task, recipient).await?;
    bump_revision(tenant, subject, current).await
}

pub(super) async fn stop_all(
    tenant: &TenantTransaction,
    subject: PersonId,
    task: Uuid,
) -> Result<(), OperationError> {
    projection::Entity::delete_many()
        .filter(projection::Column::OwnerAccountId.eq(tenant.scope().actor.account_id))
        .filter(projection::Column::PersonId.eq(subject.get()))
        .filter(projection::Column::TaskId.eq(task))
        .exec(tenant.transaction())
        .await?;
    Ok(())
}

fn received(tenant: &TenantTransaction) -> sea_orm::Select<projection::Entity> {
    projection::Entity::find()
        .filter(projection::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(projection::Column::RecipientId.eq(tenant.membership().id))
}

pub(crate) async fn has_received(tenant: &TenantTransaction) -> Result<bool, OperationError> {
    Ok(received(tenant)
        .select_only()
        .column(projection::Column::Id)
        .into_tuple::<Uuid>()
        .one(tenant.transaction())
        .await?
        .is_some())
}

pub(crate) async fn received_tasks(
    tenant: &TenantTransaction,
) -> Result<(Vec<SharedTask>, Expr), OperationError> {
    let received_people = received(tenant)
        .select_only()
        .column(projection::Column::PersonId);
    let people = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.in_subquery(received_people.into_query()))
        .all(tenant.transaction())
        .await?;
    access::recheck(tenant).await?;
    let tasks = received(tenant).all(tenant.transaction()).await?;
    let mut output = Vec::new();
    let mut ids = Vec::new();
    for task in tasks {
        if let Some(person) = people.iter().find(|person| person.id == task.person_id)
            && access::can_access_loaded_person(tenant, person, PersonAccess::View).await?
        {
            ids.push(task.id);
            output.push(SharedTask {
                person: person.name.clone(),
                wording: task.wording,
            });
        }
    }
    let count = i64::try_from(ids.len()).map_err(|_| OperationError::Unavailable)?;
    let disclosure = if ids.is_empty() {
        Expr::val(true)
    } else {
        Expr::exists(
            received(tenant)
                .filter(projection::Column::Id.is_in(ids))
                .select_only()
                .expr(Expr::val(1))
                .having(Expr::col(projection::Column::Id).count().eq(count))
                .into_query(),
        )
    };
    Ok((output, disclosure))
}
