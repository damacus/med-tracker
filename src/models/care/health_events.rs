use loco_rs::model::TenantQueryExt;
pub mod ai_summary;
pub mod browser;
pub mod care_actions;
pub mod entries;
pub mod links;

use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    care::{people::Pagination, sync},
    entities::{
        condition, health_event, health_event_condition, health_event_entry,
        health_event_medication, person,
    },
    errors::OperationError,
    identity::credentials::CredentialProvenance,
};
use crate::views::{
    PaginationMeta,
    health_events::{HealthEventCollectionResponse, HealthEventResponse},
};
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
    QueryTrait,
    sea_query::{Alias, Expr, ExprTrait, Func},
};
use serde_json::json;
pub(crate) use sync::health_events::HealthInput;

#[derive(Clone, Default)]
pub struct HealthEventListFilter {
    pub person_id: Option<String>,
    pub status: Option<String>,
    pub event_kind: Option<String>,
    pub condition_id: Option<String>,
    pub q: Option<String>,
}

fn scope(tenant: &TenantTransaction) -> sea_orm::Select<health_event::Entity> {
    health_event::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(
            health_event::Column::PersonId
                .in_subquery(access::participating_people(tenant.membership())),
        )
}

pub async fn selected(
    tenant: &TenantTransaction,
    id: &str,
) -> Result<health_event::Model, OperationError> {
    selected_for(tenant, id, None, false).await
}

async fn selected_for(
    tenant: &TenantTransaction,
    id: &str,
    subject: Option<i64>,
    lock: bool,
) -> Result<health_event::Model, OperationError> {
    access::recheck(tenant).await?;
    if !super::doses::valid_identifier(id) {
        return Err(OperationError::NotFound);
    }
    let query = scope(tenant).filter(
        sea_orm::Condition::all()
            .add_option(subject.map(|subject| health_event::Column::PersonId.eq(subject))),
    );
    let query = if let Ok(id) = id.parse::<i64>() {
        query.filter(health_event::Column::Id.eq(id))
    } else {
        query.filter(health_event::Column::PortableId.eq(id))
    };
    let query = if lock { query.lock_exclusive() } else { query };
    let row = query
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    access::require_person_access(tenant, row.person_id, PersonAccess::View).await?;
    Ok(row)
}

pub async fn read(
    tenant: &TenantTransaction,
    id: &str,
) -> Result<(HealthEventResponse, String), OperationError> {
    let row = selected(tenant, id).await?;
    sync::health_events::representation(tenant.transaction(), &row).await
}

pub(crate) fn search_condition(household_id: i64, query_text: &str) -> Condition {
    let pattern = format!("%{}%", query_text.trim().to_lowercase().replace('ς', "σ"));
    let matches_text = |expr: Expr| {
        Func::cust(Alias::new("replace"))
            .arg(Func::lower(expr))
            .arg("ς")
            .arg("σ")
            .like(pattern.as_str())
    };
    let matches_col = |col: health_event::Column| matches_text(Expr::col(col));
    let entry_subquery = health_event_entry::Entity::find()
        .select_only()
        .column(health_event_entry::Column::HealthEventId)
        .in_tenant(household_id)
        .filter(
            Condition::any()
                .add(matches_text(Expr::col(health_event_entry::Column::Title)))
                .add(matches_text(Expr::col(health_event_entry::Column::Body)))
                .add(matches_text(Expr::col(
                    health_event_entry::Column::ClinicianName,
                )))
                .add(matches_text(Expr::col(
                    health_event_entry::Column::PracticeName,
                )))
                .add(matches_text(Expr::col(
                    health_event_entry::Column::ActionTaken,
                ))),
        )
        .into_query();
    let med_subquery = health_event_medication::Entity::find()
        .select_only()
        .column(health_event_medication::Column::HealthEventId)
        .in_tenant(household_id)
        .filter(matches_text(Expr::col(
            health_event_medication::Column::MedicationName,
        )))
        .into_query();
    let cond_subquery = health_event_condition::Entity::find()
        .select_only()
        .column(health_event_condition::Column::HealthEventId)
        .in_tenant(household_id)
        .filter(
            health_event_condition::Column::ConditionId.in_subquery(
                condition::Entity::find()
                    .select_only()
                    .column(condition::Column::Id)
                    .in_tenant(household_id)
                    .filter(matches_text(Expr::col(condition::Column::Title)))
                    .into_query(),
            ),
        )
        .into_query();

    Condition::any()
        .add(matches_col(health_event::Column::Title))
        .add(matches_col(health_event::Column::Notes))
        .add(matches_col(health_event::Column::ClinicianName))
        .add(matches_col(health_event::Column::PracticeName))
        .add(matches_col(health_event::Column::ActionTaken))
        .add(matches_text(
            Expr::col(health_event::Column::Tags).cast_as("text"),
        ))
        .add(health_event::Column::Id.in_subquery(entry_subquery))
        .add(health_event::Column::Id.in_subquery(med_subquery))
        .add(health_event::Column::Id.in_subquery(cond_subquery))
}

pub async fn list(
    tenant: &TenantTransaction,
    filter: HealthEventListFilter,
    page: Pagination,
) -> Result<HealthEventCollectionResponse, OperationError> {
    access::recheck(tenant).await?;
    let household_id = tenant.scope().household_id;
    let number = page.page.unwrap_or(1);
    let size = page.per_page.unwrap_or(20);
    if number < 1 || !(1..=100).contains(&size) {
        return Err(OperationError::Validation {
            details: json!({"errors":{"page":["page must be positive and per_page must be between 1 and 100"]}}),
        });
    }
    let mut query = scope(tenant);
    if let Some(person_identifier) = filter.person_id.as_deref() {
        if !super::doses::valid_identifier(person_identifier) {
            return Err(OperationError::NotFound);
        }
        let p_query = access::person_queries::household_participants(household_id);
        let p_query = if let Ok(id) = person_identifier.parse::<i64>() {
            p_query.filter(person::Column::Id.eq(id))
        } else {
            p_query.filter(person::Column::PortableId.eq(person_identifier))
        };
        let p = p_query
            .one(tenant.transaction())
            .await?
            .ok_or(OperationError::NotFound)?;
        access::require_person_access(tenant, p.id, PersonAccess::View).await?;
        query = query.filter(health_event::Column::PersonId.eq(p.id));
    }
    if let Some(status) = filter.status.as_deref() {
        match status {
            "all" | "" => {}
            "ongoing" => query = query.filter(health_event::Column::EndedOn.is_null()),
            "ended" => query = query.filter(health_event::Column::EndedOn.is_not_null()),
            _ => {
                return Err(OperationError::Validation {
                    details: json!({"errors":{"status":["is invalid"]}}),
                });
            }
        }
    }
    if let Some(kind) = filter.event_kind.as_deref() {
        match kind {
            "all" | "" => {}
            "illness" => query = query.filter(health_event::Column::EventKind.eq(0)),
            "suspected_side_effect" => query = query.filter(health_event::Column::EventKind.eq(1)),
            _ => {
                return Err(OperationError::Validation {
                    details: json!({"errors":{"event_kind":["is invalid"]}}),
                });
            }
        }
    }
    if let Some(cond_id) = filter.condition_id.as_deref() {
        if !super::doses::valid_identifier(cond_id) {
            return Err(OperationError::Validation {
                details: json!({"errors":{"condition_id":["is invalid"]}}),
            });
        }
        let c_query = condition::Entity::find().in_tenant(household_id);
        let c_query = if let Ok(id) = cond_id.parse::<i64>() {
            c_query.filter(condition::Column::Id.eq(id))
        } else {
            c_query.filter(condition::Column::PortableId.eq(cond_id))
        };
        if let Some(cond) = c_query.one(tenant.transaction()).await? {
            let link_sub = health_event_condition::Entity::find()
                .select_only()
                .column(health_event_condition::Column::HealthEventId)
                .in_tenant(household_id)
                .filter(health_event_condition::Column::ConditionId.eq(cond.id))
                .into_query();
            query = query.filter(health_event::Column::Id.in_subquery(link_sub));
        } else {
            return Ok(HealthEventCollectionResponse {
                data: Vec::new(),
                meta: PaginationMeta {
                    page: number,
                    per_page: size,
                    total_count: 0,
                },
            });
        }
    }
    if let Some(q) = filter.q.as_deref().filter(|s| !s.trim().is_empty()) {
        query = query.filter(search_condition(household_id, q));
    }
    if let Some(value) = page.updated_since {
        let date = chrono::DateTime::parse_from_rfc3339(&value)
            .map_err(|_| OperationError::Validation {
                details: json!({"errors":{"updated_since":["is invalid"]}}),
            })?
            .naive_utc();
        query = query.filter(health_event::Column::UpdatedAt.gte(date));
    }
    let total = query.clone().count(tenant.transaction()).await?;
    let rows = query
        .order_by_asc(health_event::Column::Id)
        .limit(size as u64)
        .offset(((number - 1) as u64).saturating_mul(size as u64))
        .all(tenant.transaction())
        .await?;
    Ok(HealthEventCollectionResponse {
        data: sync::health_events::values(tenant.transaction(), &rows).await?,
        meta: PaginationMeta {
            page: number,
            per_page: size,
            total_count: total,
        },
    })
}

pub(crate) async fn mutate(
    tenant: &TenantTransaction,
    id: Option<&str>,
    input: Result<HealthInput, OperationError>,
    provenance: &CredentialProvenance,
) -> Result<(HealthEventResponse, String), OperationError> {
    sync::lock(tenant).await?;
    if let Some(id) = id {
        let row = selected(tenant, id).await?;
        access::require_person_access(tenant, row.person_id, PersonAccess::Manage).await?;
    }
    let input = input?;
    let record = sync::health_events::apply_typed(tenant, &input, provenance).await?;
    sync::health_events::representation(tenant.transaction(), &record).await
}
