use chrono::{Days, NaiveDate, Utc};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder, Set, sea_query::Expr};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

pub(crate) mod publication;

use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    errors::OperationError,
    ids::PersonId,
};

mod draft {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "gp_appointment_drafts")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub owner_account_id: i64,
        #[sea_orm(primary_key, auto_increment = false)]
        pub person_id: i64,
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub revision: i64,
        pub content: Json,
        pub saved_at: DateTimeUtc,
    }

    #[derive(Clone, Copy, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct DraftContent {
    pub why_here: String,
    pub help_today: String,
    pub impact: String,
    pub worries: String,
    pub questions: String,
    pub communication: String,
    pub history: String,
    pub allergies: String,
    pub appointment_date: Option<NaiveDate>,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub include_medicines: bool,
    pub include_takes: bool,
}

impl DraftContent {
    fn validate(&self) -> Result<(), OperationError> {
        let fields = [
            &self.why_here,
            &self.help_today,
            &self.impact,
            &self.worries,
            &self.questions,
            &self.communication,
            &self.history,
            &self.allergies,
        ];
        if fields.into_iter().any(|field| field.len() > 16_000) {
            return Err(OperationError::Validation { details: json!({}) });
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub(crate) struct Draft {
    pub id: Uuid,
    pub revision: i64,
    pub content: DraftContent,
}

fn scoped(tenant: &TenantTransaction, subject: PersonId) -> sea_orm::Select<draft::Entity> {
    draft::Entity::find()
        .filter(draft::Column::OwnerAccountId.eq(tenant.scope().actor.account_id))
        .filter(draft::Column::PersonId.eq(subject.get()))
}

#[derive(Serialize)]
pub(crate) struct AppointmentLink {
    id: Uuid,
    appointment_date: Option<String>,
    saved_at: String,
}

pub(crate) async fn other_appointments(
    tenant: &TenantTransaction,
    subject: PersonId,
    current: Uuid,
    zone: chrono_tz::Tz,
) -> Result<Vec<AppointmentLink>, OperationError> {
    use sea_orm::{QuerySelect, sea_query::extension::postgres::PgExpr};

    let rows = scoped(tenant, subject)
        .filter(draft::Column::Id.ne(current))
        .select_only()
        .column(draft::Column::Id)
        .column_as(
            Expr::col(draft::Column::Content).cast_json_field("appointment_date"),
            "appointment_date",
        )
        .column(draft::Column::SavedAt)
        .order_by_desc(draft::Column::SavedAt)
        .order_by_desc(draft::Column::Id)
        .into_tuple::<(Uuid, Option<String>, chrono::DateTime<Utc>)>()
        .all(tenant.transaction())
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id, appointment_date, saved_at)| AppointmentLink {
            id,
            appointment_date,
            saved_at: saved_at
                .with_timezone(&zone)
                .format("%d %b %Y, %H:%M")
                .to_string(),
        })
        .collect())
}

pub(crate) fn current(tenant: &TenantTransaction, person: i64, draft: &Draft) -> Expr {
    use sea_orm::{QuerySelect, QueryTrait};
    if draft.revision == 0 {
        return Expr::val(true);
    }
    Expr::exists(
        scoped(tenant, PersonId::from_database(person))
            .filter(draft::Column::Id.eq(draft.id))
            .filter(draft::Column::Revision.eq(draft.revision))
            .select_only()
            .column(draft::Column::Id)
            .into_query(),
    )
}

pub(crate) async fn open(
    tenant: &TenantTransaction,
    subject: PersonId,
    id: Option<Uuid>,
    start_new: bool,
    today: NaiveDate,
) -> Result<Draft, OperationError> {
    access::require_person_access(tenant, subject.get(), PersonAccess::Manage).await?;
    let mut query = scoped(tenant, subject);
    if let Some(id) = id {
        query = query.filter(draft::Column::Id.eq(id));
    }
    if !start_new
        && let Some(row) = query
            .order_by_desc(draft::Column::SavedAt)
            .order_by_desc(draft::Column::Id)
            .one(tenant.transaction())
            .await?
    {
        return Ok(Draft {
            id: row.id,
            revision: row.revision,
            content: serde_json::from_value(row.content)
                .map_err(|_| OperationError::unavailable("gp_appointment_draft_content"))?,
        });
    }
    if id.is_some() {
        return Err(OperationError::NotFound);
    }
    Ok(Draft {
        id: Uuid::new_v4(),
        revision: 0,
        content: DraftContent {
            start_date: today.checked_sub_days(Days::new(6)),
            end_date: Some(today),
            ..DraftContent::default()
        },
    })
}

pub(crate) async fn save(
    tenant: &TenantTransaction,
    subject: PersonId,
    request: Draft,
) -> Result<i64, OperationError> {
    access::require_person_access(tenant, subject.get(), PersonAccess::Manage).await?;
    request.content.validate()?;
    let next = request
        .revision
        .checked_add(1)
        .filter(|value| *value > 0)
        .ok_or(OperationError::Validation { details: json!({}) })?;
    let content = serde_json::to_value(&request.content)
        .map_err(|_| OperationError::unavailable("gp_appointment_draft_content"))?;
    let saved_at = Utc::now();
    if request.revision == 0 {
        draft::Entity::insert(draft::ActiveModel {
            owner_account_id: Set(tenant.scope().actor.account_id),
            person_id: Set(subject.get()),
            id: Set(request.id),
            revision: Set(next),
            content: Set(content.clone()),
            saved_at: Set(saved_at),
        })
        .on_conflict_do_nothing_on([
            draft::Column::OwnerAccountId,
            draft::Column::PersonId,
            draft::Column::Id,
        ])
        .exec(tenant.transaction())
        .await?;
    } else {
        draft::Entity::update_many()
            .col_expr(draft::Column::Revision, Expr::val(next))
            .col_expr(draft::Column::Content, Expr::val(content.clone()))
            .col_expr(draft::Column::SavedAt, Expr::val(saved_at))
            .filter(draft::Column::OwnerAccountId.eq(tenant.scope().actor.account_id))
            .filter(draft::Column::PersonId.eq(subject.get()))
            .filter(draft::Column::Id.eq(request.id))
            .filter(draft::Column::Revision.eq(request.revision))
            .exec(tenant.transaction())
            .await?;
    }
    let stored = scoped(tenant, subject)
        .filter(draft::Column::Id.eq(request.id))
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    if stored.revision != next || stored.content != content {
        return Err(OperationError::Conflict {
            code: "stale_version".into(),
            details: json!({}),
        });
    }
    Ok(next)
}
