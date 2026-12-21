use super::{SharedPlan, projection};
use crate::models::{
    access::{self, TenantTransaction},
    care::administration,
    entities::{location, person, schedule, sharing_approval},
    errors::OperationError,
};
use sea_orm::{ColumnTrait, EntityTrait, JoinType, QueryFilter, QueryOrder, QuerySelect};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Serialize)]
pub(crate) struct Choice {
    plan: SharedPlan,
    person: String,
    approval: i64,
    options: Vec<Stock>,
    linked: Option<i64>,
}

#[derive(Serialize)]
struct Stock {
    id: i64,
    name: String,
    location: String,
}

pub(crate) async fn list(tenant: &TenantTransaction) -> Result<Vec<Choice>, OperationError> {
    if !administration::can_manage(tenant).await? {
        return Err(OperationError::Forbidden);
    }
    let db = tenant.transaction();
    let household = tenant.scope().household_id;
    let plans = projection::list(tenant).await?;
    if plans.is_empty() {
        return Ok(Vec::new());
    }
    let approvals = sharing_approval::Entity::find()
        .select_only()
        .column(sharing_approval::Column::PersonId)
        .column(sharing_approval::Column::Id)
        .column(person::Column::Name)
        .join(
            JoinType::InnerJoin,
            sharing_approval::Entity::belongs_to(person::Entity)
                .from(sharing_approval::Column::PersonId)
                .to(person::Column::Id)
                .into(),
        )
        .filter(sharing_approval::Column::HouseholdId.eq(household))
        .filter(sharing_approval::Column::EndedAt.is_null())
        .into_tuple::<(i64, i64, String)>()
        .all(db)
        .await?
        .into_iter()
        .map(|(id, approval, name)| (id, (approval, name)))
        .collect::<HashMap<_, _>>();
    let locations = location::Entity::find()
        .select_only()
        .column(location::Column::Id)
        .column(location::Column::Name)
        .filter(location::Column::HouseholdId.eq(household))
        .into_tuple::<(i64, String)>()
        .all(db)
        .await?
        .into_iter()
        .collect::<HashMap<_, _>>();
    let stock = access::medication_scope(tenant)
        .order_by_asc(crate::models::entities::medication::Column::Id)
        .all(db)
        .await?;
    let linked = schedule::Entity::find()
        .select_only()
        .column(schedule::Column::PersonScheduleId)
        .column(schedule::Column::MedicationId)
        .filter(schedule::Column::HouseholdId.eq(household))
        .filter(schedule::Column::PersonScheduleId.is_in(plans.iter().map(|plan| plan.id.clone())))
        .filter(schedule::Column::ExecutionEndedAt.is_null())
        .into_tuple::<(String, i64)>()
        .all(db)
        .await?
        .into_iter()
        .collect::<HashMap<_, _>>();
    let mut choices = Vec::new();
    for plan in plans {
        let Some((approval, name)) = approvals.get(&plan.person_id) else {
            continue;
        };
        let options = stock
            .iter()
            .filter(|row| projection::stock_matches(&plan, row))
            .filter_map(|row| {
                Some(Stock {
                    id: row.id,
                    name: row
                        .friendly_name
                        .as_ref()
                        .filter(|name| !name.is_empty())
                        .or(row.name.as_ref())?
                        .clone(),
                    location: locations.get(&row.location_id)?.clone(),
                })
            })
            .collect();
        choices.push(Choice {
            linked: linked.get(&plan.id).copied(),
            plan: SharedPlan::try_from(&plan)?,
            person: name.clone(),
            approval: *approval,
            options,
        });
    }
    access::recheck(tenant).await?;
    Ok(choices)
}
