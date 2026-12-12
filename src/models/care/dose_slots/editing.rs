use super::*;
use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    care::{
        doses,
        person_schedules::{self, shared_commands, sharing},
    },
    entities::{schedule, shared_schedule, version},
    ids::PersonId,
};
use chrono::Utc;
use sea_orm::{ActiveModelTrait, QueryOrder};

pub(crate) async fn update(
    tenant: &TenantTransaction,
    person: i64,
    expected: i64,
    next: Times,
) -> Result<(), OperationError> {
    let db = tenant.transaction();
    super::super::sync::lock(tenant).await?;
    access::require_person_access(tenant, person, PersonAccess::Manage).await?;
    let subject = PersonId::from_database(person);
    let declaration = if tenant.membership().person_id == person {
        None
    } else {
        Some(
            sharing::guardian(db, subject)
                .await?
                .ok_or(OperationError::Forbidden)?,
        )
    };
    let (old, revision) = locked(db, person).await?;
    if revision != expected {
        return Err(OperationError::Conflict {
            code: "conflict".into(),
            details: json!({"error":"Dose slot times changed. Review them before saving."}),
        });
    }
    if old == next {
        return Ok(());
    }
    let now = Utc::now();
    let zone = doses::app_zone(tenant.settings());
    let legacy = schedule::Entity::find()
        .filter(schedule::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(schedule::Column::PersonId.eq(person))
        .filter(schedule::Column::ScheduleType.is_in([0, 1]))
        .filter(schedule::Column::PersonScheduleId.is_null())
        .filter(schedule::Column::ExecutionEndedAt.is_null())
        .filter(schedule::Column::RetiredAt.is_null())
        .order_by_asc(schedule::Column::Id)
        .lock_exclusive()
        .all(db)
        .await?;
    for row in legacy {
        if row.end_date.is_none_or(|end| {
            end >= now
                .with_timezone(&person_schedules::execution_zone(&row, zone))
                .date_naive()
        }) && row.schedule_config.get("dose_slots").is_some()
        {
            person_schedules::save_execution(tenant, row, None, zone, None).await?;
        }
    }
    let plans = shared_schedule::Entity::find()
        .filter(shared_schedule::Column::PersonId.eq(person))
        .filter(shared_schedule::Column::ScheduleType.is_in([0, 1]))
        .filter(shared_schedule::Column::RetiredAt.is_null())
        .order_by_asc(shared_schedule::Column::Id)
        .lock_exclusive()
        .all(db)
        .await?;
    for before in plans {
        let zone: chrono_tz::Tz = before
            .origin_time_zone
            .parse()
            .map_err(|_| OperationError::Unavailable)?;
        let day = now.with_timezone(&zone).date_naive();
        if before.end_date.is_some_and(|end| end < day) {
            continue;
        }
        let mut after = before.clone();
        if after.schedule_config.get("dose_slots").is_none() {
            continue;
        }
        apply(next, after.schedule_type, &mut after.schedule_config)?;
        if before.schedule_config == after.schedule_config {
            continue;
        }
        after.updated_at = now.naive_utc();
        after.clinical_revision += 1;
        shared_commands::save_slot_revision(tenant, &before, after, declaration).await?;
    }
    let [breakfast, lunch, tea_time, bedtime] = next.0;
    profile::ActiveModel {
        person_id: Set(person),
        revision: Set(revision + 1),
        breakfast: Set(breakfast),
        lunch: Set(lunch),
        tea_time: Set(tea_time),
        bedtime: Set(bedtime),
    }
    .update(db)
    .await?;
    version::Entity::insert(version::ActiveModel {
        item_type: Set("PersonDoseSlots".into()),
        item_id: Set(person),
        event: Set("update".into()),
        whodunnit: Set(Some(tenant.scope().actor.account_id.to_string())),
        household_id: Set(Some(tenant.scope().household_id)),
        actor_membership_id: Set(Some(tenant.membership().id)),
        request_id: Set(Some(tenant.scope().request_id.clone())),
        created_at: Set(Some(now.naive_utc())),
        audit_context: Set(json!({"guardian_declaration_id":declaration,"revision":revision+1})),
        ..Default::default()
    })
    .exec_without_returning(db)
    .await?;
    person_schedules::projection::refresh_for(tenant, Some(person)).await?;
    access::recheck(tenant).await?;
    if !sharing::clinical_authority(db, subject).await?
        || (declaration.is_some() && sharing::guardian(db, subject).await? != declaration)
    {
        return Err(OperationError::Forbidden);
    }
    Ok(())
}
