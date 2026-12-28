use std::collections::HashSet;

use chrono::{NaiveDate, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, DatabaseTransaction, EntityTrait, IntoActiveModel,
    QueryFilter, QueryOrder, QuerySelect, Select, Set, sea_query::OnConflict,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub(crate) mod photo;
mod portable;

pub(crate) use portable::{Restore, current as restore_candidates, restore};

use super::{HistoryQuery, Input, Kind, Payload};
use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    care::sync,
    entities::{account, person, version},
    errors::OperationError,
    identity::credentials::CredentialProvenance,
};

pub(crate) mod measurement {
    use sea_orm::entity::prelude::*;

    use crate::models::care::measurements::Vitals;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "measurements")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub internal_id: i64,
        pub id: Uuid,
        pub person_id: i64,
        pub person_portable_id: String,
        pub household_id: i64,
        pub kind: String,
        pub vitals: Option<Vitals>,
        pub observed_at: Option<DateTime>,
        pub original_observed_at: Option<DateTime>,
        pub offset_seconds: Option<i32>,
        pub time_zone: Option<String>,
        pub local_date: Option<Date>,
        pub value: Option<Decimal>,
        pub unit: Option<String>,
        pub kg: Option<Decimal>,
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

pub(super) async fn authorize_view(
    tenant: &TenantTransaction,
    person_portable_id: &str,
) -> Result<(), OperationError> {
    subject(tenant, person_portable_id, PersonAccess::View)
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

pub(super) fn household_scope(tenant: &TenantTransaction) -> Select<measurement::Entity> {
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

pub(crate) async fn current_note_revisions(
    tenant: &TenantTransaction,
    person_portable_id: &str,
    ids: impl IntoIterator<Item = Uuid>,
) -> Result<Vec<(Uuid, i64)>, OperationError> {
    let person = subject(tenant, person_portable_id, PersonAccess::View).await?;
    Ok(household_scope(tenant)
        .filter(measurement::Column::PersonId.eq(person.id))
        .filter(measurement::Column::DeletedAt.is_null())
        .filter(measurement::Column::Note.is_not_null())
        .filter(measurement::Column::Id.is_in(ids))
        .select_only()
        .columns([measurement::Column::Id, measurement::Column::Version])
        .into_tuple::<(Uuid, i64)>()
        .all(tenant.transaction())
        .await?)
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

pub(super) async fn trend_query(
    tenant: &TenantTransaction,
    person_portable_id: &str,
    first: NaiveDate,
    last: NaiveDate,
) -> Result<Select<measurement::Entity>, OperationError> {
    let person = subject(tenant, person_portable_id, PersonAccess::View).await?;
    Ok(household_scope(tenant)
        .filter(measurement::Column::PersonId.eq(person.id))
        .filter(measurement::Column::DeletedAt.is_null())
        .filter(measurement::Column::Kind.eq(Kind::BodyWeight.as_str()))
        .filter(measurement::Column::LocalDate.between(first, last)))
}

pub(crate) async fn verify_personal_note(
    db: &DatabaseTransaction,
    person_id: i64,
    id: Uuid,
    version: i64,
) -> Result<bool, OperationError> {
    Ok(measurement::Entity::find()
        .filter(measurement::Column::PersonId.eq(person_id))
        .filter(measurement::Column::Id.eq(id))
        .filter(measurement::Column::Version.eq(version))
        .filter(measurement::Column::DeletedAt.is_null())
        .filter(measurement::Column::Note.is_not_null())
        .select_only()
        .column(measurement::Column::Id)
        .into_tuple::<Uuid>()
        .one(db)
        .await?
        .is_some())
}

pub(crate) async fn personal_list(
    db: &DatabaseTransaction,
    person_id: i64,
    history: &HistoryQuery,
) -> Result<Vec<measurement::Model>, OperationError> {
    let query = measurement::Entity::find().filter(measurement::Column::PersonId.eq(person_id));
    page(db, query, history).await
}

pub(super) async fn page(
    db: &DatabaseTransaction,
    mut query: Select<measurement::Entity>,
    history: &HistoryQuery,
) -> Result<Vec<measurement::Model>, OperationError> {
    query = query.filter(measurement::Column::Kind.eq(history.kind.as_str()));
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
    people: Vec<String>,
    measurement_catalogue: bool,
) -> Result<Vec<measurement::Model>, OperationError> {
    access::recheck(tenant).await?;
    let mut query =
        household_scope(tenant).filter(measurement::Column::PersonPortableId.is_in(people));
    if !measurement_catalogue {
        query = query.filter(measurement::Column::Kind.eq(Kind::BodyWeight.as_str()));
    }
    Ok(query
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

fn assign(mut model: measurement::ActiveModel, input: &Input) -> measurement::ActiveModel {
    model.observed_at = Set(Some(input.observed_at.naive_utc()));
    model.offset_seconds = Set(Some(input.observed_at.offset().local_minus_utc()));
    model.time_zone = Set(Some(input.time_zone.to_string()));
    model.local_date = Set(Some(input.observed_at.date_naive()));
    match &input.payload {
        Payload::Weight {
            value,
            unit,
            kg,
            compound,
        } => {
            model.value = Set(Some(*value));
            model.unit = Set(Some(unit.as_str().into()));
            model.kg = Set(Some(*kg));
            model.vitals = Set(compound.clone());
        }
        Payload::Vitals(vitals) => {
            model.value = Set(None);
            model.unit = Set(None);
            model.kg = Set(None);
            model.vitals = Set(Some(vitals.clone()));
        }
    }
    model.note = Set(input.note.clone());
    model
}

fn fingerprint(input: &Input) -> Result<String, OperationError> {
    let at = input.observed_at.to_rfc3339();
    let zone = input.time_zone.name();
    let bytes = match &input.payload {
        Payload::Weight {
            compound: Some(vitals),
            ..
        }
        | Payload::Vitals(vitals) => serde_json::to_vec(&(at, zone, vitals, &input.note)),
        Payload::Weight { value, unit, .. } => {
            serde_json::to_vec(&(at, zone, value.to_string(), unit.as_str(), &input.note))
        }
    }
    .map_err(|_| OperationError::unavailable("measurement_fingerprint_encoding"))?;
    Ok(hex::encode(Sha256::digest(bytes)))
}

pub(crate) async fn create(
    tenant: &TenantTransaction,
    person_portable_id: &str,
    id: Uuid,
    input: &Input,
    provenance: &CredentialProvenance,
) -> Result<Option<measurement::Model>, OperationError> {
    create_reading(tenant, person_portable_id, id, input, provenance, None).await
}

pub(crate) async fn create_with_photo(
    tenant: &TenantTransaction,
    person_portable_id: &str,
    id: Uuid,
    input: &Input,
    provenance: &CredentialProvenance,
    photo: &photo::Photo,
) -> Result<Option<measurement::Model>, OperationError> {
    if input.payload.kind() != Kind::BloodPressure {
        return Err(super::invalid());
    }
    create_reading(
        tenant,
        person_portable_id,
        id,
        input,
        provenance,
        Some(photo),
    )
    .await
}

async fn create_reading(
    tenant: &TenantTransaction,
    person_portable_id: &str,
    id: Uuid,
    input: &Input,
    provenance: &CredentialProvenance,
    photo: Option<&photo::Photo>,
) -> Result<Option<measurement::Model>, OperationError> {
    sync::lock(tenant).await?;
    let person = subject(tenant, person_portable_id, PersonAccess::Record).await?;
    let fingerprint = fingerprint(input)?;
    let fingerprint = match photo {
        Some(upload) => format!(
            "reading-photo-v1:{fingerprint}:{}",
            hex::encode(upload.digest)
        ),
        None => fingerprint,
    };
    let writer = writer_name(tenant).await?;
    let now = Utc::now().naive_utc();
    let writer_id = tenant.scope().actor.account_id;
    let active = assign(
        measurement::ActiveModel {
            id: Set(id),
            person_id: Set(person.id),
            person_portable_id: Set(person.portable_id),
            household_id: Set(tenant.scope().household_id),
            kind: Set(input.payload.kind().as_str().into()),
            original_observed_at: Set(Some(input.observed_at.naive_utc())),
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
    if let Some(upload) = photo {
        photo::insert(db, row.id, upload).await?;
    }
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
    input: &Input,
    provenance: &CredentialProvenance,
) -> Result<measurement::Model, OperationError> {
    let active = prepare_change(tenant, id, expected_version).await?;
    if active.kind.as_ref() != input.payload.kind().as_str() {
        return Err(super::invalid());
    }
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
    if active.kind.as_ref() == Kind::BloodPressure.as_str() {
        photo::purge(tenant.transaction(), id).await?;
    }
    active.deleted_at = Set(Some(*active.updated_at.as_ref()));
    active.observed_at = Set(None);
    active.original_observed_at = Set(None);
    active.offset_seconds = Set(None);
    active.time_zone = Set(None);
    active.local_date = Set(None);
    active.value = Set(None);
    active.unit = Set(None);
    active.kg = Set(None);
    active.vitals = Set(None);
    active.note = Set(None);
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
    let record_type = if row.kind == Kind::BodyWeight.as_str() {
        "Measurement"
    } else {
        super::VITAL_MEASUREMENT_RECORD_TYPE
    };
    if action == "delete" {
        sync::persistence::tombstone(
            tenant,
            record_type,
            row.internal_id,
            &id,
            &row.person_portable_id,
        )
        .await
    } else {
        sync::persistence::change(
            tenant,
            record_type,
            row.internal_id,
            &id,
            action,
            Some(&row.person_portable_id),
        )
        .await
    }
}
