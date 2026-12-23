pub(crate) use page::{
    lock_report_actions, report_actions, report_identity, verify_health_download,
};

use super::*;
use crate::models::{
    entities::{account, active_storage_attachment, medication, person_medication, schedule},
    profile,
};
use crate::views::people::Person;
use loco_rs::model::TenantQueryExt;
use sea_orm::{QuerySelect, QueryTrait};
use std::collections::HashSet;

pub(in crate::models::care) use page::finish_actions;

mod detail_read;
mod page;
pub(in crate::models::care) mod personal;
pub(crate) use detail_read::read_detail;
pub(in crate::models::care) use page::chooser_authority;
pub(crate) use page::{chooser_with_disclosure, medication_chooser, read_form, read_page};

pub(crate) async fn detail(
    tenant: &TenantTransaction,
    id: &str,
    zone: Tz,
) -> Result<(Person, Option<&'static str>), OperationError> {
    let record = super::projection::selected(tenant, id).await?;
    let (projection, _) = super::projection::representation(tenant, &record, zone).await?;
    Ok((
        projection.data,
        profile::builtin_avatar::key(record.avatar_key),
    ))
}

pub(in crate::models::care) async fn episode_subject(
    tenant: &TenantTransaction,
    id: &str,
    zone: Tz,
) -> Result<(Person, bool), OperationError> {
    let record = super::projection::selected(tenant, id).await?;
    if !access::can_access_loaded_person(tenant, &record, PersonAccess::View).await? {
        return Err(OperationError::Forbidden);
    }
    let can_record =
        access::can_access_loaded_person(tenant, &record, PersonAccess::Record).await?;
    let person = super::projection::values(tenant, &[record], zone)
        .await?
        .pop()
        .ok_or(OperationError::NotFound)?;
    Ok((person, can_record))
}

pub(crate) async fn index_records(
    tenant: &TenantTransaction,
    people: &[Person],
    labels: &Value,
    warnings: &HashMap<i64, Value>,
) -> Result<Vec<Value>, OperationError> {
    access::recheck(tenant).await?;
    let ids: Vec<i64> = people.iter().map(|person| person.id).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let db = tenant.transaction();
    let visible_people = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.is_in(ids.clone()))
        .all(db)
        .await?;
    let manageable: HashSet<_> = access::people_with_access(tenant, PersonAccess::Manage)
        .await?
        .into_iter()
        .map(|row| row.id)
        .collect();
    let linked: HashSet<_> = account::Entity::find()
        .filter(account::Column::PersonId.is_in(ids.clone()))
        .all(db)
        .await?
        .into_iter()
        .map(|row| row.person_id)
        .collect();
    let mut uploaded: HashSet<_> = active_storage_attachment::Entity::find()
        .filter(active_storage_attachment::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(active_storage_attachment::Column::RecordType.eq("Person"))
        .filter(active_storage_attachment::Column::Name.eq("avatar"))
        .filter(
            active_storage_attachment::Column::RecordId.is_in(
                ids.iter()
                    .filter(|id| !linked.contains(id))
                    .copied()
                    .collect::<Vec<_>>(),
            ),
        )
        .all(db)
        .await?
        .into_iter()
        .map(|row| row.record_id)
        .collect();
    uploaded.extend(profile::avatar::account_avatar_people(tenant, &ids).await?);
    let gravatars =
        profile::gravatar::for_visible_people(tenant, &visible_people, &uploaded).await?;
    let visible_people: HashMap<_, _> = visible_people
        .into_iter()
        .map(|person| (person.id, person))
        .collect();
    let counts = active_source_counts(tenant, &ids).await?;
    Ok(people
        .iter()
        .map(|person| {
            let id = person.id;
            let mut row = json!(person);
            let count = counts.get(&id).copied().unwrap_or_default();
            row["active_medication_count"] = json!(count);
            row["active_medication_label"] = active_medication_label(count, labels);
            row["can_manage"] = json!(manageable.contains(&id));
            let identity = visible_people.get(&id);
            row["avatar_key"] = json!(
                identity.and_then(|identity| profile::builtin_avatar::key(identity.avatar_key))
            );
            row["avatar_attached"] = json!(
                uploaded.contains(&id)
                    && identity.is_some_and(|identity| {
                        profile::avatar_choice::Source::from_code(identity.avatar_source)
                            .shows_photo()
                    })
            );
            row["gravatar_url"] = json!(gravatars.get(&id));
            row["avatar_initials"] = json!(
                person
                    .name
                    .split_whitespace()
                    .filter_map(|word| word.chars().next())
                    .take(2)
                    .flat_map(char::to_uppercase)
                    .collect::<String>()
            );
            row["date_of_birth_display"] =
                json!(birth_date(person.date_of_birth.as_deref(), labels));
            row["care_warning"] = warnings.get(&id).cloned().unwrap_or(Value::Null);
            row["age_present"] = json!(person.age.is_some());
            row
        })
        .collect())
}

fn active_medication_label(count: i64, labels: &Value) -> Value {
    if count == 0 {
        labels["people"]["card"]["no_active_medications"].clone()
    } else {
        json!(
            labels["people"]["index"]["active_medications"]
                [if count == 1 { "one" } else { "other" }]
            .as_str()
            .unwrap_or_default()
            .replace("%{count}", &count.to_string())
        )
    }
}

#[derive(sea_orm::FromQueryResult)]
struct PersonSourceCount {
    person_id: i64,
    source_count: i64,
}

async fn active_source_counts(
    tenant: &TenantTransaction,
    ids: &[i64],
) -> Result<HashMap<i64, i64>, OperationError> {
    let reference_date = Utc::now()
        .with_timezone(&crate::models::care::doses::app_zone(tenant.settings()))
        .date_naive();
    let visible_medicines = || {
        access::medication_scope(tenant)
            .select_only()
            .column(medication::Column::Id)
            .into_query()
    };
    let schedules = access::schedule_scope(tenant)
        .select_only()
        .column(schedule::Column::PersonId)
        .column_as(schedule::Column::Id.count(), "source_count")
        .filter(schedule::Column::PersonId.is_in(ids.to_vec()))
        .filter(schedule::Column::Active.eq(true))
        .filter(schedule::Column::StartDate.lte(reference_date))
        .filter(crate::models::care::treatments::end_on_or_after(
            reference_date,
        ))
        .filter(schedule::Column::MedicationId.in_subquery(visible_medicines()))
        .group_by(schedule::Column::PersonId)
        .into_model::<PersonSourceCount>()
        .all(tenant.transaction())
        .await?;
    let assignments = person_medication::Entity::find()
        .select_only()
        .column(person_medication::Column::PersonId)
        .column_as(person_medication::Column::Id.count(), "source_count")
        .in_tenant(tenant.scope().household_id)
        .filter(person_medication::Column::PersonId.is_in(ids.to_vec()))
        .filter(person_medication::Column::RetiredAt.is_null())
        .filter(person_medication::Column::Active.eq(true))
        .filter(person_medication::Column::MedicationId.in_subquery(visible_medicines()))
        .group_by(person_medication::Column::PersonId)
        .into_model::<PersonSourceCount>()
        .all(tenant.transaction())
        .await?;
    let mut counts = HashMap::new();
    for row in schedules.into_iter().chain(assignments) {
        *counts.entry(row.person_id).or_default() += row.source_count;
    }
    Ok(counts)
}

pub(crate) fn birth_date(value: Option<&str>, labels: &Value) -> Option<String> {
    value
        .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
        .map(|date| {
            format!(
                "{} {} {}",
                date.day(),
                labels["reports"]["medication_review"]["months"][date.month0() as usize]
                    .as_str()
                    .unwrap_or_default(),
                date.year()
            )
        })
}
pub(crate) async fn page_subject(
    page: &crate::models::identity::browser::BrowserPage,
    id: &str,
) -> Result<Person, OperationError> {
    let tenant = &page.tenant;
    let record = super::projection::selected_query(tenant, id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    if !access::can_access_loaded_person(tenant, &record, PersonAccess::View).await? {
        return Err(OperationError::Forbidden);
    }
    let today = Utc::now()
        .with_timezone(&page.principal.time_zone())
        .date_naive();
    Ok(super::projection::value(&record, today, None))
}
