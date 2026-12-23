use super::*;
use crate::models::access::PersonAccess;
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ConnectionTrait, FromQueryResult, QueryTrait,
    sea_query::{Alias, Expr, ExprTrait, JoinType, Query},
};

#[derive(FromQueryResult)]
struct DeclarationStatus {
    relationship_id: i64,
    withdrawn: bool,
    superseded: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum RelationshipStatus {
    Active,
    Inactive,
    Withdrawn,
    Superseded,
}

async fn declaration_statuses(
    tenant: &TenantTransaction,
    rows: &[carer_relationship::Model],
) -> Result<HashMap<i64, DeclarationStatus>, OperationError> {
    let ids: Vec<i64> = rows
        .iter()
        .filter(|row| row.guardian_declaration_id.is_some())
        .map(|row| row.id)
        .collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let query = Query::select()
        .expr_as(Expr::col(("c", "id")), "relationship_id")
        .expr_as(Expr::col(("d", "withdrawn_at")).is_not_null(), "withdrawn")
        .expr_as(
            Expr::col(("d", "superseded_at")).is_not_null(),
            "superseded",
        )
        .from_as(
            (Alias::new("public"), Alias::new("carer_relationships")),
            "c",
        )
        .join_as(
            JoinType::InnerJoin,
            (Alias::new("public"), Alias::new("guardian_declarations")),
            "d",
            Expr::col(("c", "guardian_declaration_id"))
                .equals(("d", "id"))
                .and(Expr::col(("c", "carer_id")).equals(("d", "guardian_person_id")))
                .and(Expr::col(("c", "patient_id")).equals(("d", "subject_person_id"))),
        )
        .and_where(Expr::col(("c", "household_id")).eq(tenant.scope().household_id))
        .and_where(Expr::col(("c", "id")).is_in(ids))
        .to_owned();
    let statuses = DeclarationStatus::find_by_statement(
        tenant.transaction().get_database_backend().build(&query),
    )
    .all(tenant.transaction())
    .await?;
    Ok(statuses
        .into_iter()
        .map(|row| (row.relationship_id, row))
        .collect())
}

fn effective_status(
    row: &carer_relationship::Model,
    declaration: Option<&DeclarationStatus>,
) -> RelationshipStatus {
    match declaration {
        Some(status) if status.withdrawn => RelationshipStatus::Withdrawn,
        Some(status) if status.superseded => RelationshipStatus::Superseded,
        None if row.guardian_declaration_id.is_some() => RelationshipStatus::Inactive,
        _ if row.active => RelationshipStatus::Active,
        _ => RelationshipStatus::Inactive,
    }
}

fn snapshot(row: &carer_relationship::Model) -> Value {
    json!({"id":row.id,"household_id":row.household_id,"carer_id":row.carer_id,"patient_id":row.patient_id,"relationship_type":row.relationship_type,"active":row.active,"created_at":row.created_at,"updated_at":row.updated_at})
}
pub async fn list(tenant: &TenantTransaction) -> Result<Value, OperationError> {
    page_list(tenant).await.map(|(value, _)| value)
}

pub(crate) async fn page_list(tenant: &TenantTransaction) -> Result<(Value, Expr), OperationError> {
    authorize(tenant).await?;
    let people: HashMap<i64, person::Model> =
        crate::models::access::person_queries::household_participants(tenant.scope().household_id)
            .all(tenant.transaction())
            .await?
            .into_iter()
            .map(|row| (row.id, row))
            .collect();
    let rows = carer_relationship::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .order_by_asc(carer_relationship::Column::Id)
        .all(tenant.transaction())
        .await?;
    let declarations = declaration_statuses(tenant, &rows).await?;
    let data: Vec<Value> = rows
        .iter()
        .map(|row| {
            let mut value = snapshot(row);
            value["effective_status"] = json!(effective_status(row, declarations.get(&row.id)));
            value["carer_name"] = people
                .get(&row.carer_id)
                .map_or(Value::Null, |row| json!(row.name));
            value["patient_name"] = people
                .get(&row.patient_id)
                .map_or(Value::Null, |row| json!(row.name));
            value
        })
        .collect();
    let displayed = rows
        .iter()
        .flat_map(|row| [row.carer_id, row.patient_id])
        .filter(|id| people.contains_key(id))
        .collect::<std::collections::BTreeSet<_>>();
    Ok((
        json!({"data":data}),
        participant_check(tenant, displayed, None)?,
    ))
}
pub async fn options(tenant: &TenantTransaction) -> Result<Value, OperationError> {
    page_options(tenant).await.map(|(value, _)| value)
}

fn available_grants(tenant: &TenantTransaction) -> sea_orm::Select<grant::Entity> {
    grant::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(grant::Column::HouseholdMembershipId.eq(tenant.membership().id))
        .filter(grant::Column::RevokedAt.is_null())
        .filter(
            sea_orm::Condition::any()
                .add(grant::Column::ExpiresAt.is_null())
                .add(
                    Expr::col(grant::Column::ExpiresAt)
                        .gt(Expr::cust("timezone('UTC', clock_timestamp())")),
                ),
        )
}

fn participant_check(
    tenant: &TenantTransaction,
    ids: std::collections::BTreeSet<i64>,
    offered_carers: Option<Vec<i64>>,
) -> Result<Expr, OperationError> {
    if ids.is_empty() {
        return Ok(Expr::val(true));
    }
    let count = i64::try_from(ids.len()).map_err(|_| OperationError::Unavailable)?;
    let mut current =
        crate::models::access::person_queries::household_participants(tenant.scope().household_id)
            .select_only()
            .expr(Expr::val(1))
            .filter(person::Column::Id.is_in(ids));
    if let Some(carers) = offered_carers {
        if !carers.is_empty() {
            current = current.filter(
                person::Column::Id
                    .is_not_in(carers)
                    .or(person::Column::HasCapacity.eq(true)),
            );
        }
        current = current.filter(
            person::Column::Id.in_subquery(
                available_grants(tenant)
                    .select_only()
                    .column(grant::Column::PersonId)
                    .into_query(),
            ),
        );
    }
    Ok(Expr::exists(
        current
            .having(Expr::col(sea_orm::sea_query::Asterisk).count().eq(count))
            .into_query(),
    ))
}

pub(crate) async fn page_options(
    tenant: &TenantTransaction,
) -> Result<(Value, Expr), OperationError> {
    access::recheck(tenant).await?;
    let grants = available_grants(tenant).all(tenant.transaction()).await?;
    let rows =
        crate::models::access::person_queries::household_participants(tenant.scope().household_id)
            .filter(
                person::Column::Id
                    .is_in(grants.iter().map(|row| row.person_id).collect::<Vec<_>>()),
            )
            .order_by_asc(person::Column::Name)
            .all(tenant.transaction())
            .await?;
    let patients: Vec<Value> = rows
        .iter()
        .map(|row| json!({"id":row.id,"name":row.name}))
        .collect();
    let carers: Vec<Value> = rows
        .iter()
        .filter(|row| row.has_capacity)
        .map(|row| json!({"id":row.id,"name":row.name}))
        .collect();
    let disclosure = participant_check(
        tenant,
        rows.iter().map(|row| row.id).collect(),
        Some(
            rows.iter()
                .filter(|row| row.has_capacity)
                .map(|row| row.id)
                .collect(),
        ),
    )?;
    Ok((json!({"carers":carers,"patients":patients}), disclosure))
}
pub async fn assign(
    tenant: &TenantTransaction,
    carer_id: i64,
    patient_id: i64,
    relationship_type: &str,
    provenance: Option<&CredentialProvenance>,
) -> Result<carer_relationship::Model, OperationError> {
    household::Entity::find_by_id(tenant.scope().household_id)
        .lock_exclusive()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    access::recheck(tenant).await?;
    let carer =
        crate::models::access::person_queries::household_participants(tenant.scope().household_id)
            .filter(crate::models::entities::person::Column::Id.eq(carer_id))
            .one(tenant.transaction())
            .await?
            .ok_or_else(|| invalid("carer", "must belong to the relationship household"))?;
    let patient =
        crate::models::access::person_queries::household_participants(tenant.scope().household_id)
            .filter(crate::models::entities::person::Column::Id.eq(patient_id))
            .one(tenant.transaction())
            .await?
            .ok_or_else(|| invalid("patient", "must belong to the relationship household"))?;
    if !crate::models::authorization::may_delegate(tenant.membership(), &patient) {
        return Err(OperationError::Forbidden);
    }
    if !can_manage(tenant).await? {
        access::require_person_access(tenant, patient_id, PersonAccess::Manage).await?;
    }
    let (level, kind) = match relationship_type {
        "parent" => ("manage", "parent"),
        "family_member" => ("manage", "family_member"),
        "professional_carer" => ("record", "professional"),
        "self" => ("manage", "self"),
        _ => return Err(invalid("relationship_type", "is invalid")),
    };
    let existing = carer_relationship::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(carer_relationship::Column::CarerId.eq(carer_id))
        .filter(carer_relationship::Column::PatientId.eq(patient_id))
        .lock_exclusive()
        .one(tenant.transaction())
        .await?;
    let now = Utc::now().naive_utc();
    let before = existing.as_ref().map(snapshot);
    let row = if let Some(row) = existing {
        if row.active && row.relationship_type.as_deref() == Some(relationship_type) {
            row
        } else {
            let mut active: carer_relationship::ActiveModel = row.into();
            active.relationship_type = Set(Some(relationship_type.into()));
            active.active = Set(true);
            active.updated_at = Set(now);
            active.update(tenant.transaction()).await?
        }
    } else {
        carer_relationship::ActiveModel {
            household_id: Set(tenant.scope().household_id),
            carer_id: Set(carer_id),
            patient_id: Set(patient_id),
            relationship_type: Set(Some(relationship_type.into())),
            active: Set(true),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(tenant.transaction())
        .await?
    };
    if before.as_ref().is_none_or(|value| {
        value["active"] != true || value["relationship_type"] != relationship_type
    }) {
        persistence::record_version(
            tenant,
            "CarerRelationship",
            row.id,
            before,
            snapshot(&row),
            provenance,
        )
        .await?;
    }
    if let Some(owner) = account::Entity::find()
        .filter(account::Column::PersonId.eq(carer.id))
        .one(tenant.transaction())
        .await?
    {
        let member = membership::Entity::find()
            .in_tenant(tenant.scope().household_id)
            .filter(membership::Column::PersonId.eq(owner.person_id))
            .lock_exclusive()
            .one(tenant.transaction())
            .await?;
        let member = if let Some(member) = member {
            memberships::change_for_delegation(tenant, member.id, carer_id, provenance).await?;
            membership::Entity::find_by_id(member.id)
                .one(tenant.transaction())
                .await?
                .ok_or(OperationError::Unavailable)?
        } else {
            let member = membership::ActiveModel {
                household_id: Set(tenant.scope().household_id),
                person_id: Set(carer_id),
                role: Set("member".into()),
                status: Set("active".into()),
                permissions_version: Set(1),
                revoked_at: Set(None),
                joined_at: Set(now),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(tenant.transaction())
            .await?;
            persistence::event(tenant,"household_access.membership_created",json!({"target_account_id":owner.id,"target_membership_id":member.id,"previous_state":null,"new_state":{"role":member.role,"status":member.status,"person_id":member.person_id},"outcome":"success"}),provenance).await?;
            member
        };
        upsert(
            tenant, member.id, carer_id, "manage", "self", None, provenance,
        )
        .await?;
        if !(carer_id == patient_id && relationship_type == "self") {
            patient_grant(tenant, &row, member.id, level, kind, provenance).await?;
        }
    }
    Ok(row)
}
async fn patient_grant(
    tenant: &TenantTransaction,
    relationship: &carer_relationship::Model,
    member_id: i64,
    level: &str,
    kind: &str,
    provenance: Option<&CredentialProvenance>,
) -> Result<(), OperationError> {
    let active = grant::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(grant::Column::HouseholdMembershipId.eq(member_id))
        .filter(grant::Column::PersonId.eq(relationship.patient_id))
        .filter(grant::Column::RevokedAt.is_null())
        .lock_exclusive()
        .one(tenant.transaction())
        .await?;
    if let Some(row) = active {
        if row
            .expires_at
            .is_some_and(|expiry| expiry <= Utc::now().naive_utc())
        {
            grants::revoke_owned(tenant, row, provenance).await?;
        } else if row.carer_relationship_id != Some(relationship.id) {
            let rank = |level: &str| match level {
                "manage" => 3,
                "record" => 2,
                "view" => 1,
                _ => 0,
            };
            if rank(&row.access_level) >= rank(level) && row.expires_at.is_none() {
                return Ok(());
            }
            return Err(invalid(
                "base",
                "existing manual grant does not cover the delegated access level",
            ));
        }
    }
    upsert(
        tenant,
        member_id,
        relationship.patient_id,
        level,
        kind,
        Some(relationship.id),
        provenance,
    )
    .await
}
async fn upsert(
    tenant: &TenantTransaction,
    member_id: i64,
    person_id: i64,
    level: &str,
    kind: &str,
    relationship_id: Option<i64>,
    provenance: Option<&CredentialProvenance>,
) -> Result<(), OperationError> {
    let query = grant::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(grant::Column::HouseholdMembershipId.eq(member_id))
        .filter(grant::Column::PersonId.eq(person_id));
    let active = query
        .clone()
        .filter(grant::Column::RevokedAt.is_null())
        .lock_exclusive()
        .one(tenant.transaction())
        .await?;
    let existing = if active.is_some() {
        active
    } else {
        let query = if let Some(id) = relationship_id {
            query.filter(grant::Column::CarerRelationshipId.eq(id))
        } else {
            query
        };
        query
            .order_by_desc(grant::Column::Id)
            .lock_exclusive()
            .one(tenant.transaction())
            .await?
    };
    let now = Utc::now().naive_utc();
    let before = existing.as_ref().map(grants::state);
    if existing.as_ref().is_some_and(|row| {
        row.access_level == level
            && row.relationship_type == kind
            && row.expires_at.is_none()
            && row.revoked_at.is_none()
            && row.carer_relationship_id == relationship_id
    }) {
        return Ok(());
    }
    let row = if let Some(row) = existing {
        let mut active: grant::ActiveModel = row.into();
        active.access_level = Set(level.into());
        active.relationship_type = Set(kind.into());
        active.expires_at = Set(None);
        active.revoked_at = Set(None);
        active.carer_relationship_id = Set(relationship_id);
        active.updated_at = Set(now);
        active.update(tenant.transaction()).await?
    } else {
        grant::ActiveModel {
            household_id: Set(tenant.scope().household_id),
            household_membership_id: Set(member_id),
            person_id: Set(person_id),
            access_level: Set(level.into()),
            relationship_type: Set(kind.into()),
            expires_at: Set(None),
            revoked_at: Set(None),
            carer_relationship_id: Set(relationship_id),
            granted_by_membership_id: Set(Some(tenant.membership().id)),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(tenant.transaction())
        .await?
    };
    persistence::bump(tenant, member_id).await?;
    grants::record(tenant, &row, before, "success", provenance).await
}
pub async fn deactivate(
    tenant: &TenantTransaction,
    id: i64,
    provenance: Option<&CredentialProvenance>,
) -> Result<carer_relationship::Model, OperationError> {
    authorize(tenant).await?;
    let row = carer_relationship::Entity::find_by_id(id)
        .in_tenant(tenant.scope().household_id)
        .lock_exclusive()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    if !(row.carer_id == row.patient_id && row.relationship_type.as_deref() == Some("self")) {
        let grants = grant::Entity::find()
            .in_tenant(tenant.scope().household_id)
            .filter(grant::Column::CarerRelationshipId.eq(id))
            .filter(grant::Column::RevokedAt.is_null())
            .lock_exclusive()
            .all(tenant.transaction())
            .await?;
        for grant in grants {
            grants::revoke_owned(tenant, grant, provenance).await?;
        }
    }
    if !row.active {
        return Ok(row);
    }
    let before = snapshot(&row);
    let mut active: carer_relationship::ActiveModel = row.into();
    active.active = Set(false);
    active.updated_at = Set(Utc::now().naive_utc());
    let row = active.update(tenant.transaction()).await?;
    persistence::record_version(
        tenant,
        "CarerRelationship",
        row.id,
        Some(before),
        snapshot(&row),
        provenance,
    )
    .await?;
    Ok(row)
}
pub async fn reactivate(
    tenant: &TenantTransaction,
    id: i64,
    provenance: Option<&CredentialProvenance>,
) -> Result<carer_relationship::Model, OperationError> {
    authorize(tenant).await?;
    let row = carer_relationship::Entity::find_by_id(id)
        .in_tenant(tenant.scope().household_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    assign(
        tenant,
        row.carer_id,
        row.patient_id,
        row.relationship_type
            .as_deref()
            .ok_or(OperationError::Unavailable)?,
        provenance,
    )
    .await
}
