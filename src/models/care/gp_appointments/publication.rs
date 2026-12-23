use super::*;
use crate::models::{care::reports, entities::person};
use chrono::{DateTime, Datelike, FixedOffset};
use sea_orm::{QuerySelect, TryInsertResult};
use sha2::{Digest, Sha256};

mod record {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "gp_appointment_publications")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub owner_account_id: i64,
        pub person_id: i64,
        pub draft_id: Uuid,
        pub draft_revision: i64,
        pub snapshot: Json,
        pub published_at: DateTimeUtc,
    }

    #[derive(Clone, Copy, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

#[derive(Deserialize, Serialize)]
struct Dose {
    taken_at: DateTime<FixedOffset>,
    medication_name: Option<String>,
    dose_amount: Option<String>,
    dose_unit: Option<String>,
    source_label: String,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Brief {
    content: DraftContent,
    patient_name: String,
    pub preparer_name: String,
    prepared_on: NaiveDate,
    current_medicines: Vec<Option<String>>,
    medication_takes: Vec<Dose>,
}

impl Brief {
    pub fn fingerprint(&self) -> Result<String, OperationError> {
        let bytes = serde_json::to_vec(self).map_err(|_| OperationError::Unavailable)?;
        Ok(hex::encode(Sha256::digest(bytes)))
    }
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Published {
    pub brief: Brief,
    publisher_name: String,
    on_behalf: bool,
    review_confirmed: bool,
}

pub(crate) fn stale() -> OperationError {
    OperationError::Conflict {
        code: "stale_version".into(),
        details: json!({}),
    }
}

pub(crate) async fn lock_draft(
    tenant: &TenantTransaction,
    subject: PersonId,
    id: Uuid,
    revision: i64,
) -> Result<Draft, OperationError> {
    let row = scoped(tenant, subject)
        .filter(draft::Column::Id.eq(id))
        .lock_shared()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    if revision <= 0 || row.revision != revision {
        return Err(stale());
    }
    Ok(Draft {
        id,
        revision,
        content: serde_json::from_value(row.content)
            .map_err(|_| OperationError::unavailable("gp_appointment_draft_content"))?,
    })
}

pub(crate) async fn prepare(
    tenant: &TenantTransaction,
    subject: &person::Model,
    content: DraftContent,
    today: NaiveDate,
    zone: chrono_tz::Tz,
    language: &str,
) -> Result<Brief, OperationError> {
    if content.why_here.trim().is_empty() {
        return Err(OperationError::Validation { details: json!({}) });
    }
    let preparer = person::Entity::find_by_id(tenant.membership().person_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::Forbidden)?;
    let current_medicines = if content.include_medicines {
        reports::gp_current_medicines(tenant, PersonId::from_database(subject.id), today)
            .await?
            .into_iter()
            .map(|medicine| medicine.name)
            .collect()
    } else {
        Vec::new()
    };
    let medication_takes = if content.include_takes {
        let labels = crate::models::care::report_pdf::shared_translations(language)
            .map_err(|_| OperationError::Unavailable)?;
        let (start, end) = content
            .start_date
            .zip(content.end_date)
            .filter(|(start, end)| {
                start.year() > 0
                    && end.year() <= 9999
                    && start <= end
                    && (*end - *start).num_days() <= 366
            })
            .ok_or(OperationError::Validation { details: json!({}) })?;
        reports::gp_takes(tenant, subject.id, start, end, zone)
            .await?
            .into_iter()
            .map(|take| Dose {
                taken_at: take.taken_at.at,
                medication_name: take.medication_name,
                dose_amount: take.dose_amount.map(|amount| amount.to_string()),
                dose_unit: take.dose_unit,
                source_label: labels["reports"]["health_history"]["sources"][take.source_type]
                    .as_str()
                    .unwrap_or(take.source_type)
                    .to_owned(),
            })
            .collect()
    } else {
        Vec::new()
    };
    Ok(Brief {
        content,
        patient_name: subject.name.clone(),
        preparer_name: preparer.name,
        prepared_on: today,
        current_medicines,
        medication_takes,
    })
}

pub(crate) async fn insert(
    tenant: &TenantTransaction,
    subject: PersonId,
    draft: &Draft,
    id: Uuid,
    brief: Brief,
    review_confirmed: bool,
) -> Result<(), OperationError> {
    let published = Published {
        publisher_name: brief.preparer_name.clone(),
        on_behalf: tenant.membership().person_id != subject.get(),
        brief,
        review_confirmed,
    };
    let snapshot = serde_json::to_value(published).map_err(|_| OperationError::Unavailable)?;
    let result = record::Entity::insert(record::ActiveModel {
        id: Set(id),
        owner_account_id: Set(tenant.scope().actor.account_id),
        person_id: Set(subject.get()),
        draft_id: Set(draft.id),
        draft_revision: Set(draft.revision),
        snapshot: Set(snapshot),
        published_at: Set(Utc::now()),
    })
    .on_conflict_do_nothing_on([record::Column::Id])
    .exec(tenant.transaction())
    .await?;
    if matches!(result, TryInsertResult::Inserted(_)) {
        reports::record_download(
            tenant,
            "gp_appointment_brief.published",
            json!({"person_id": subject.get(), "brief_id": id, "draft_revision": draft.revision}),
        )
        .await?;
    }
    Ok(())
}

pub(crate) fn visible(tenant: &TenantTransaction, person: i64, id: Uuid) -> Expr {
    use sea_orm::QueryTrait;
    Expr::exists(
        record::Entity::find_by_id(id)
            .filter(record::Column::OwnerAccountId.eq(tenant.scope().actor.account_id))
            .filter(record::Column::PersonId.eq(person))
            .select_only()
            .column(record::Column::Id)
            .into_query(),
    )
}

pub(crate) async fn read(
    tenant: &TenantTransaction,
    subject: PersonId,
    id: Uuid,
) -> Result<Published, OperationError> {
    let row = record::Entity::find_by_id(id)
        .filter(record::Column::OwnerAccountId.eq(tenant.scope().actor.account_id))
        .filter(record::Column::PersonId.eq(subject.get()))
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    serde_json::from_value(row.snapshot)
        .map_err(|_| OperationError::unavailable("gp_appointment_publication_content"))
}
