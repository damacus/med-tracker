use std::collections::HashSet;

use chrono::Utc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, DatabaseTransaction, EntityTrait, IntoActiveModel,
    QueryFilter, QueryOrder, QuerySelect, Select, Set, sea_query::OnConflict,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{HistoryQuery, WeightInput};
use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    care::sync,
    entities::{account, person, version},
    errors::OperationError,
    identity::credentials::CredentialProvenance,
};

pub(crate) mod measurement {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "measurements")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub internal_id: i64,
        pub id: Uuid,
        pub person_id: i64,
        pub person_portable_id: String,
        pub household_id: i64,
        pub observed_at: DateTime,
        pub original_observed_at: DateTime,
        pub offset_seconds: i32,
        pub time_zone: String,
        pub local_date: Date,
        pub value: Decimal,
        pub unit: String,
        pub kg: Decimal,
        pub note: Option<String>,
        pub version: i64,
        pub created_at: DateTime,
        pub updated_at: DateTime,
        pub deleted_at: Option<DateTime>,
        pub created_by_account_id: i64,
        pub updated_by_account_id: i64,
        pub created_by: String,
        pub updated_by: String,
        pub original_fingerprint: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

mod preference {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "measurement_preferences")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub account_id: i64,
        #[sea_orm(primary_key, auto_increment = false)]
        pub person_id: i64,
        pub hidden: bool,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

pub(crate) async fn hidden(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<bool, OperationError> {
    access::require_person_access(tenant, person_id, PersonAccess::View).await?;
    account_hidden(
        tenant.transaction(),
        tenant.scope().actor.account_id,
        person_id,
    )
    .await
}

pub(crate) async fn account_hidden(
    db: &DatabaseTransaction,
    account_id: i64,
    person_id: i64,
) -> Result<bool, OperationError> {
    Ok(preference::Entity::find_by_id((account_id, person_id))
        .one(db)
        .await?
        .is_some_and(|row| row.hidden))
}

pub(crate) async fn set_hidden(
    tenant: &TenantTransaction,
    person_id: i64,
    hidden: bool,
) -> Result<(), OperationError> {
    access::require_person_access(tenant, person_id, PersonAccess::View).await?;
    set_account_hidden(
        tenant.transaction(),
        tenant.scope().actor.account_id,
        person_id,
        hidden,
    )
    .await
}

pub(crate) async fn set_account_hidden(
    db: &DatabaseTransaction,
    account_id: i64,
    person_id: i64,
    hidden: bool,
) -> Result<(), OperationError> {
    preference::Entity::insert(preference::ActiveModel {
        account_id: Set(account_id),
        person_id: Set(person_id),
        hidden: Set(hidden),
    })
    .on_conflict(
        OnConflict::columns([preference::Column::AccountId, preference::Column::PersonId])
            .update_column(preference::Column::Hidden)
            .to_owned(),
    )
    .exec_without_returning(db)
    .await?;
    Ok(())
}

async fn subject(
    tenant: &TenantTransaction,
    person_portable_id: &str,
    level: PersonAccess,
) -> Result<person::Model, OperationError> {
    access::recheck(tenant).await?;
    let subject = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::PortableId.eq(person_portable_id))
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    if !access::can_access_loaded_person(tenant, &subject, level).await? {
        return Err(OperationError::Forbidden);
    }
    Ok(subject)
}

pub(crate) async fn authorize_write(
    tenant: &TenantTransaction,
    person_portable_id: &str,
) -> Result<(), OperationError> {
    subject(tenant, person_portable_id, PersonAccess::Record)
        .await
        .map(|_| ())
}

pub(crate) async fn authorize_record_write(
    tenant: &TenantTransaction,
    id: Uuid,
) -> Result<(), OperationError> {
    selected(tenant, id, PersonAccess::Record, true)
        .await
        .map(|_| ())
}

fn household_scope(tenant: &TenantTransaction) -> Select<measurement::Entity> {
    measurement::Entity::find()
        .filter(measurement::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(
            measurement::Column::PersonId
                .in_subquery(access::participating_people(tenant.membership())),
        )
}

async fn selected(
    tenant: &TenantTransaction,
    id: Uuid,
    level: PersonAccess,
    include_deleted: bool,
) -> Result<measurement::Model, OperationError> {
    access::recheck(tenant).await?;
    let mut query = household_scope(tenant).filter(measurement::Column::Id.eq(id));
    if !include_deleted {
        query = query.filter(measurement::Column::DeletedAt.is_null());
    }
    let row = query
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    access::require_person_access(tenant, row.person_id, level).await?;
    Ok(row)
}

pub(crate) async fn read(
    tenant: &TenantTransaction,
    id: Uuid,
) -> Result<measurement::Model, OperationError> {
    selected(tenant, id, PersonAccess::View, false).await
}

pub(crate) async fn list(
    tenant: &TenantTransaction,
    person_portable_id: &str,
    history: &HistoryQuery,
) -> Result<Vec<measurement::Model>, OperationError> {
    let person = subject(tenant, person_portable_id, PersonAccess::View).await?;
    let query = household_scope(tenant).filter(measurement::Column::PersonId.eq(person.id));
    page(tenant.transaction(), query, history).await
}

pub(crate) async fn personal_list(
    db: &DatabaseTransaction,
    person_id: i64,
    history: &HistoryQuery,
) -> Result<Vec<measurement::Model>, OperationError> {
    let query = measurement::Entity::find().filter(measurement::Column::PersonId.eq(person_id));
    page(db, query, history).await
}

async fn page(
    db: &DatabaseTransaction,
    mut query: Select<measurement::Entity>,
    history: &HistoryQuery,
) -> Result<Vec<measurement::Model>, OperationError> {
    if let Some(from) = history.from {
        query = query.filter(measurement::Column::LocalDate.gte(from));
    }
    if let Some(until) = history.until {
        query = query.filter(measurement::Column::LocalDate.lt(until));
    }
    if let Some((at, id)) = history.before {
        query = query.filter(
            Condition::any()
                .add(measurement::Column::ObservedAt.lt(at))
                .add(
                    Condition::all()
                        .add(measurement::Column::ObservedAt.eq(at))
                        .add(measurement::Column::Id.lt(id)),
                ),
        );
    }
    Ok(query
        .filter(measurement::Column::DeletedAt.is_null())
        .order_by_desc(measurement::Column::ObservedAt)
        .order_by_desc(measurement::Column::Id)
        .limit(history.limit + 1)
        .all(db)
        .await?)
}

pub(crate) async fn household_snapshot(
    tenant: &TenantTransaction,
) -> Result<Vec<measurement::Model>, OperationError> {
    access::recheck(tenant).await?;
    Ok(household_scope(tenant)
        .filter(measurement::Column::DeletedAt.is_null())
        .order_by_asc(measurement::Column::ObservedAt)
        .order_by_asc(measurement::Column::Id)
        .all(tenant.transaction())
        .await?)
}

pub(crate) async fn household_visible_people(
    tenant: &TenantTransaction,
) -> Result<HashSet<String>, OperationError> {
    access::recheck(tenant).await?;
    let mut visible = HashSet::new();
    for subject in access::person_queries::household_people(tenant.scope())
        .all(tenant.transaction())
        .await?
    {
        if access::can_access_loaded_person(tenant, &subject, PersonAccess::View).await? {
            visible.insert(subject.portable_id);
        }
    }
    Ok(visible)
}

async fn writer_name(tenant: &TenantTransaction) -> Result<String, OperationError> {
    let (writer, identity) = account::Entity::find_by_id(tenant.scope().actor.account_id)
        .find_also_related(person::Entity)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::Unauthenticated)?;
    writer
        .name
        .filter(|name| !name.trim().is_empty())
        .or_else(|| identity.map(|person| person.name))
        .ok_or_else(|| OperationError::unavailable("measurement_writer_identity"))
}

fn assign(mut model: measurement::ActiveModel, input: &WeightInput) -> measurement::ActiveModel {
    model.observed_at = Set(input.observed_at.naive_utc());
    model.offset_seconds = Set(input.observed_at.offset().local_minus_utc());
    model.time_zone = Set(input.time_zone.to_string());
    model.local_date = Set(input.observed_at.date_naive());
    model.value = Set(input.value);
    model.unit = Set(input.unit.as_str().into());
    model.kg = Set(input.kg);
    model.note = Set(input.note.clone());
    model
}

pub(crate) async fn create(
    tenant: &TenantTransaction,
    person_portable_id: &str,
    id: Uuid,
    input: &WeightInput,
    provenance: &CredentialProvenance,
) -> Result<Option<measurement::Model>, OperationError> {
    sync::lock(tenant).await?;
    let person = subject(tenant, person_portable_id, PersonAccess::Record).await?;
    let original = (
        input.observed_at.to_rfc3339(),
        input.time_zone.name(),
        input.value.to_string(),
        input.unit.as_str(),
        &input.note,
    );
    let bytes = serde_json::to_vec(&original)
        .map_err(|_| OperationError::unavailable("measurement_fingerprint_encoding"))?;
    let fingerprint = hex::encode(Sha256::digest(bytes));
    let writer = writer_name(tenant).await?;
    let now = Utc::now().naive_utc();
    let writer_id = tenant.scope().actor.account_id;
    let active = assign(
        measurement::ActiveModel {
            id: Set(id),
            person_id: Set(person.id),
            person_portable_id: Set(person.portable_id),
            household_id: Set(tenant.scope().household_id),
            original_observed_at: Set(input.observed_at.naive_utc()),
            version: Set(1),
            created_at: Set(now),
            updated_at: Set(now),
            created_by_account_id: Set(writer_id),
            updated_by_account_id: Set(writer_id),
            created_by: Set(writer.clone()),
            updated_by: Set(writer),
            original_fingerprint: Set(fingerprint.clone()),
            ..Default::default()
        },
        input,
    );
    let db = tenant.transaction();
    let result = measurement::Entity::insert(active)
        .on_conflict(
            OnConflict::column(measurement::Column::Id)
                .do_nothing()
                .to_owned(),
        )
        .exec_with_returning(db)
        .await;
    let row = match result {
        Ok(row) => row,
        Err(sea_orm::DbErr::RecordNotInserted | sea_orm::DbErr::RecordNotFound(_)) => {
            let existing = household_scope(tenant)
                .filter(measurement::Column::Id.eq(id))
                .filter(measurement::Column::PersonId.eq(person.id))
                .filter(measurement::Column::CreatedByAccountId.eq(writer_id))
                .filter(measurement::Column::OriginalFingerprint.eq(fingerprint))
                .select_only()
                .column(measurement::Column::Id)
                .into_tuple::<Uuid>()
                .one(db)
                .await?;
            return if existing.is_some() {
                Ok(None)
            } else {
                Err(OperationError::Conflict {
                    code: "measurement_identity_conflict".into(),
                    details: json!({}),
                })
            };
        }
        Err(error) => return Err(error.into()),
    };
    effects(tenant, &row, "create", provenance).await?;
    Ok(Some(row))
}

async fn prepare_change(
    tenant: &TenantTransaction,
    id: Uuid,
    expected_version: i64,
) -> Result<measurement::ActiveModel, OperationError> {
    sync::lock(tenant).await?;
    let row = selected(tenant, id, PersonAccess::Record, false).await?;
    if row.version != expected_version {
        return Err(OperationError::Conflict {
            code: "stale_version".into(),
            details: json!({}),
        });
    }
    let version = row.version + 1;
    let mut active = row.into_active_model();
    active.version = Set(version);
    active.updated_at = Set(Utc::now().naive_utc());
    active.updated_by_account_id = Set(tenant.scope().actor.account_id);
    active.updated_by = Set(writer_name(tenant).await?);
    Ok(active)
}

pub(crate) async fn correct(
    tenant: &TenantTransaction,
    id: Uuid,
    expected_version: i64,
    input: &WeightInput,
    provenance: &CredentialProvenance,
) -> Result<measurement::Model, OperationError> {
    let active = prepare_change(tenant, id, expected_version).await?;
    let row = assign(active, input).update(tenant.transaction()).await?;
    effects(tenant, &row, "update", provenance).await?;
    Ok(row)
}

pub(crate) async fn delete(
    tenant: &TenantTransaction,
    id: Uuid,
    expected_version: i64,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    let mut active = prepare_change(tenant, id, expected_version).await?;
    active.deleted_at = Set(Some(*active.updated_at.as_ref()));
    let row = active.update(tenant.transaction()).await?;
    effects(tenant, &row, "delete", provenance).await
}

async fn effects(
    tenant: &TenantTransaction,
    row: &measurement::Model,
    action: &str,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    let request_id = &tenant.scope().request_id;
    let mut context =
        crate::models::audit_context::for_request(tenant, request_id, Some(provenance));
    context["person_id"] = json!(row.person_id);
    context["policy_class"] = json!("MeasurementPolicy");
    context["policy_query"] = json!(action);
    version::Entity::insert(version::ActiveModel {
        item_type: Set("Measurement".into()),
        item_id: Set(row.internal_id),
        event: Set(action.into()),
        object: Set(Some(
            json!({
                "portable_id": row.id,
                "person_portable_id": row.person_portable_id,
                "version": row.version,
            })
            .to_string(),
        )),
        whodunnit: Set(Some(row.updated_by_account_id.to_string())),
        request_id: Set(Some(request_id.clone())),
        household_id: Set(Some(row.household_id)),
        actor_membership_id: Set(Some(tenant.membership().id)),
        audit_context: Set(context),
        created_at: Set(Some(row.updated_at)),
        ..Default::default()
    })
    .exec_without_returning(tenant.transaction())
    .await?;
    let id = row.id.to_string();
    if action == "delete" {
        sync::persistence::tombstone(
            tenant,
            "Measurement",
            row.internal_id,
            &id,
            &row.person_portable_id,
        )
        .await
    } else {
        sync::persistence::change(
            tenant,
            "Measurement",
            row.internal_id,
            &id,
            action,
            Some(&row.person_portable_id),
        )
        .await
    }
}
