use super::*;
use crate::{models::_entities::health_event_entries, views::health_events::HealthEventEntry};
use chrono::{NaiveDate, NaiveTime, Utc};
use chrono_tz::Tz;
use sea_orm::{ActiveModelTrait, DatabaseTransaction, IntoActiveModel, Set};
use std::collections::HashMap;
use uuid::Uuid;

pub(crate) async fn rows(
    db: &DatabaseTransaction,
    event_ids: impl IntoIterator<Item = i64>,
) -> Result<HashMap<i64, Vec<health_event_entries::Model>>, OperationError> {
    let rows = health_event_entries::Entity::find()
        .filter(health_event_entries::Column::HealthEventId.is_in(event_ids))
        .order_by_asc(health_event_entries::Column::OccurredOn)
        .order_by_asc(health_event_entries::Column::OccurredTime)
        .order_by_asc(health_event_entries::Column::Id)
        .all(db)
        .await?;
    let mut by_event = HashMap::<_, Vec<_>>::new();
    for row in rows {
        by_event.entry(row.health_event_id).or_default().push(row);
    }
    Ok(by_event)
}

pub(crate) async fn for_event(
    db: &DatabaseTransaction,
    id: i64,
) -> Result<Vec<health_event_entries::Model>, OperationError> {
    Ok(rows(db, [id]).await?.remove(&id).unwrap_or_default())
}

pub(crate) fn value(record: &health_event_entries::Model) -> HealthEventEntry {
    HealthEventEntry {
        portable_id: record.portable_id.clone(),
        occurred_on: record.occurred_on.to_string(),
        occurred_time: record
            .occurred_time
            .map(|time| time.format("%H:%M:%S").to_string()),
        time_zone: record.time_zone.clone(),
        body: record.body.clone(),
        created_at: record
            .created_at
            .to_utc()
            .to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
    }
}

pub(crate) struct Draft {
    pub occurred_on: String,
    pub occurred_time: Option<String>,
    pub body: String,
}

fn invalid(field: &str) -> OperationError {
    OperationError::Validation {
        details: json!({"errors":{field:["is invalid"]}}),
    }
}

fn local_time(
    draft: &str,
    date: NaiveDate,
    zone: Tz,
    now: chrono::DateTime<Utc>,
) -> Result<NaiveTime, OperationError> {
    let time = NaiveTime::parse_from_str(draft, "%H:%M")
        .ok()
        .filter(|time| time.format("%H:%M").to_string() == draft)
        .ok_or_else(|| invalid("occurred_time"))?;
    if date
        .and_time(time)
        .and_local_timezone(zone)
        .single()
        .is_none_or(|time| time.to_utc() > now)
    {
        return Err(invalid("occurred_time"));
    }
    Ok(time)
}

pub(crate) async fn append(
    tenant: &TenantTransaction,
    subject: &crate::views::people::Person,
    id: &str,
    expected: &str,
    draft: &Draft,
    zone: Tz,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    sync::lock(tenant).await?;
    access::require_person_access(tenant, subject.id, PersonAccess::Record).await?;
    let (event, links, entries) = browser::event_details(tenant, subject.id, id, true).await?;
    let revision = sync::health_events::browser_etag(&event, &links, &entries);
    if expected != revision || event.ended_on.is_some() {
        return Err(OperationError::Conflict {
            code: "sync_conflict".into(),
            details: json!({"error":"Record has changed since it was last read"}),
        });
    }
    let now = Utc::now();
    let today = now.with_timezone(&zone).date_naive();
    let date = draft
        .occurred_on
        .parse::<NaiveDate>()
        .ok()
        .filter(|date| date.to_string() == draft.occurred_on)
        .filter(|date| (event.started_on..=today).contains(date))
        .ok_or_else(|| invalid("occurred_on"))?;
    let time = draft
        .occurred_time
        .as_deref()
        .filter(|time| !time.is_empty())
        .map(|time| local_time(time, date, zone, now))
        .transpose()?;
    let body = draft.body.replace("\r\n", "\n").replace('\r', "\n");
    if body.trim().is_empty() || body.contains('\0') || body.chars().count() > 10_000 {
        return Err(invalid("body"));
    }
    let db = tenant.transaction();
    let entry = health_event_entries::ActiveModel {
        portable_id: Set(Uuid::new_v4().to_string()),
        household_id: Set(event.household_id),
        person_id: Set(event.person_id),
        health_event_id: Set(event.id),
        occurred_on: Set(date),
        occurred_time: Set(time),
        time_zone: Set(time.map(|_| zone.to_string())),
        body: Set(body),
        recorded_by_membership_id: Set(Some(tenant.membership().id)),
        created_at: Set(now.fixed_offset()),
        ..Default::default()
    }
    .insert(db)
    .await?;
    let updated_at = event.updated_at.max(now.naive_utc());
    let mut event = event.into_active_model();
    event.updated_at = Set(updated_at);
    let event = event.update(db).await?;
    sync::health_events::record_entry(tenant, &event, &subject.portable_id, &entry, provenance)
        .await
}
