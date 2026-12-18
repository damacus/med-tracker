use super::*;
use chrono::{DateTime, FixedOffset};
use serde::Deserialize;
use serde_json::Value;

use super::super::{Correction, Reading, VITAL_MEASUREMENT_RECORD_TYPE, etag, invalid};

#[derive(Deserialize)]
struct Incoming {
    portable_id: Uuid,
    person_portable_id: String,
    local_date: NaiveDate,
    normalised_components: Value,
    source: String,
    version: i64,
    etag: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    created_by: String,
    updated_by: String,
    #[serde(flatten)]
    observation: Correction,
}

pub(crate) struct Restore {
    pub(crate) id: Uuid,
    pub(crate) person: String,
    input: Input,
    version: i64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    created_by: String,
    updated_by: String,
    entered: Value,
    normalised: Value,
    context: Value,
}

impl Restore {
    pub(crate) fn parse(value: &Value) -> Result<Self, OperationError> {
        let incoming: Incoming = serde_json::from_value(value.clone()).map_err(|_| invalid())?;
        if value["portable_id"] != incoming.portable_id.to_string()
            || incoming.source != "manual"
            || incoming.person_portable_id.is_empty()
            || !(1..i64::MAX).contains(&incoming.version)
            || incoming.etag != etag(incoming.portable_id, incoming.version)
            || incoming.updated_at < incoming.created_at
            || !incoming
                .created_at
                .timestamp_subsec_nanos()
                .is_multiple_of(1000)
            || !incoming
                .updated_at
                .timestamp_subsec_nanos()
                .is_multiple_of(1000)
            || [&incoming.created_by, &incoming.updated_by]
                .iter()
                .any(|name| name.trim().is_empty() || name.contains('\0'))
        {
            return Err(invalid());
        }
        let input = incoming.observation.validate()?;
        let (entered, normalised, context) = restored_components(&input.payload);
        if input.observed_at.date_naive() != incoming.local_date
            || incoming.normalised_components != normalised
        {
            return Err(invalid());
        }

        Ok(Self {
            id: incoming.portable_id,
            person: incoming.person_portable_id,
            input,
            version: incoming.version,
            created_at: incoming.created_at,
            updated_at: incoming.updated_at,
            created_by: incoming.created_by,
            updated_by: incoming.updated_by,
            entered,
            normalised,
            context,
        })
    }

    pub(crate) fn matches_current(&self, row: measurement::Model) -> Result<bool, OperationError> {
        if row.deleted_at.is_some() || row.person_portable_id != self.person {
            return Ok(false);
        }
        let reading = Reading::try_from(row)?;
        let same_time = |left: DateTime<FixedOffset>, right: DateTime<FixedOffset>| {
            left == right && left.offset() == right.offset()
        };
        Ok(reading.kind == self.input.payload.kind()
            && same_time(reading.observed_at, self.input.observed_at)
            && reading.time_zone == self.input.time_zone.name()
            && json!(reading.components) == self.entered
            && json!(reading.normalised_components) == self.normalised
            && json!(reading.context) == self.context
            && reading.note == self.input.note
            && reading.created_at == self.created_at
            && reading.updated_at == self.updated_at
            && reading.created_by == self.created_by
            && reading.updated_by == self.updated_by
            && reading.version == self.version)
    }
}

fn restored_components(payload: &Payload) -> (Value, Value, Value) {
    use super::super::Component;
    match payload {
        Payload::Weight {
            compound: Some(vitals),
            ..
        } => {
            let (entered, normalised, _) = vitals.components();
            (json!(entered), json!(normalised), Value::Null)
        }
        Payload::Weight {
            value, unit, kg, ..
        } => (
            json!([Component::new("mass", *value, unit.as_str())]),
            json!([Component::new("mass", kg.normalize(), "kg")]),
            Value::Null,
        ),
        Payload::Vitals(vitals) => {
            let (entered, normalised, context) = vitals.components();
            (json!(entered), json!(normalised), json!(context))
        }
    }
}

pub(crate) async fn current(
    tenant: &TenantTransaction,
    ids: impl IntoIterator<Item = Uuid>,
) -> Result<Vec<measurement::Model>, OperationError> {
    Ok(household_scope(tenant)
        .filter(measurement::Column::Id.is_in(ids))
        .all(tenant.transaction())
        .await?)
}

pub(crate) async fn restore(
    tenant: &TenantTransaction,
    restored: &Restore,
) -> Result<(), OperationError> {
    let person = subject(tenant, &restored.person, PersonAccess::Record).await?;
    let importer = tenant.scope().actor.account_id;
    let fingerprint = format!("portable-restore-v4:{}", fingerprint(&restored.input)?);
    let active = assign(
        measurement::ActiveModel {
            id: Set(restored.id),
            person_id: Set(person.id),
            person_portable_id: Set(person.portable_id),
            household_id: Set(tenant.scope().household_id),
            kind: Set(restored.input.payload.kind().as_str().into()),
            original_observed_at: Set(Some(restored.input.observed_at.naive_utc())),
            version: Set(restored.version),
            created_at: Set(restored.created_at.naive_utc()),
            updated_at: Set(restored.updated_at.naive_utc()),
            created_by_account_id: Set(importer),
            updated_by_account_id: Set(importer),
            created_by: Set(restored.created_by.clone()),
            updated_by: Set(restored.updated_by.clone()),
            original_fingerprint: Set(fingerprint),
            ..Default::default()
        },
        &restored.input,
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
    match result {
        Ok(row) => {
            let record_type = if row.kind == Kind::BodyWeight.as_str() {
                "Measurement"
            } else {
                VITAL_MEASUREMENT_RECORD_TYPE
            };
            sync::persistence::change(
                tenant,
                record_type,
                row.internal_id,
                &row.id.to_string(),
                "create",
                Some(&row.person_portable_id),
            )
            .await
        }
        Err(sea_orm::DbErr::RecordNotInserted | sea_orm::DbErr::RecordNotFound(_)) => {
            let current = current(tenant, [restored.id]).await?.pop();
            if let Some(current) = current
                && restored.matches_current(current)?
            {
                return Ok(());
            }
            Err(OperationError::Conflict {
                code: "measurement_import_conflict".into(),
                details: json!({}),
            })
        }
        Err(error) => Err(error.into()),
    }
}
