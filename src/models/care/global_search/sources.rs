use super::{LIMIT, SearchResult, Target, escape_pattern, interpolate, medication_name};
use crate::models::{
    access::{self, TenantTransaction},
    care::dose_occurrences::SourceKey,
    entities::{medication, person_medication, schedule},
    errors::OperationError,
    ids::{MedicationId, PersonId},
};
use chrono::NaiveDateTime;
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, FromQueryResult, JoinType, QueryFilter, QuerySelect,
    QueryTrait, Select,
    sea_query::{Expr, ExprTrait},
};
use serde_json::Value;
use std::collections::HashMap;

#[derive(FromQueryResult)]
struct Source {
    id: i64,
    person_id: i64,
    medication_id: i64,
    updated_at: NaiveDateTime,
    name: Option<String>,
    friendly_name: Option<String>,
    frequency: Option<String>,
}

pub(super) fn assignments(tenant: &TenantTransaction) -> Select<person_medication::Entity> {
    person_medication::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(person_medication::Column::RetiredAt.is_null())
        .filter(
            person_medication::Column::PersonId
                .in_subquery(access::participating_people(tenant.membership())),
        )
}

pub(super) async fn matches(
    tenant: &TenantTransaction,
    slug: &str,
    query: &str,
    labels: &Value,
    names: &HashMap<i64, &str>,
    matching_people: &[i64],
) -> Result<Vec<SearchResult>, OperationError> {
    let medicines = access::medication_scope(tenant)
        .select_only()
        .columns([
            medication::Column::Id,
            medication::Column::Name,
            medication::Column::FriendlyName,
        ])
        .into_query();
    let term = format!("%{}%", escape_pattern(query));
    let mut schedules = access::schedule_scope(tenant)
        .select_only()
        .columns([
            schedule::Column::Id,
            schedule::Column::PersonId,
            schedule::Column::MedicationId,
            schedule::Column::UpdatedAt,
            schedule::Column::Frequency,
        ])
        .columns([medication::Column::Name, medication::Column::FriendlyName])
        .filter(
            Condition::any()
                .add(medication::Column::Name.ilike(&term))
                .add(schedule::Column::PersonId.eq_any(matching_people.iter().copied())),
        );
    QueryTrait::query(&mut schedules).join_subquery(
        JoinType::InnerJoin,
        medicines.clone(),
        medication::Entity,
        Expr::col(medication::Column::Id.as_column_ref())
            .equals(schedule::Column::MedicationId.as_column_ref()),
    );
    let mut assignments = assignments(tenant)
        .select_only()
        .columns([
            person_medication::Column::Id,
            person_medication::Column::PersonId,
            person_medication::Column::MedicationId,
            person_medication::Column::UpdatedAt,
        ])
        .expr_as(Expr::val(Option::<String>::None), "frequency")
        .columns([medication::Column::Name, medication::Column::FriendlyName])
        .filter(
            Condition::any()
                .add(medication::Column::Name.ilike(&term))
                .add(person_medication::Column::PersonId.eq_any(matching_people.iter().copied())),
        );
    QueryTrait::query(&mut assignments).join_subquery(
        JoinType::InnerJoin,
        medicines,
        medication::Entity,
        Expr::col(medication::Column::Id.as_column_ref())
            .equals(person_medication::Column::MedicationId.as_column_ref()),
    );
    let schedules = schedules
        .into_model::<Source>()
        .all(tenant.transaction())
        .await?;
    let assignments = assignments
        .into_model::<Source>()
        .all(tenant.transaction())
        .await?;
    let ranked = |mut rows: Vec<Source>| {
        rows.sort_by_cached_key(|row| {
            (
                row.name.as_deref().unwrap_or_default().to_lowercase(),
                names
                    .get(&row.person_id)
                    .copied()
                    .unwrap_or_default()
                    .to_lowercase(),
            )
        });
        rows.into_iter().take(LIMIT)
    };
    let rows = ranked(schedules)
        .map(|row| (SourceKey::Schedule(row.id), row))
        .chain(ranked(assignments).map(|row| (SourceKey::Assignment(row.id), row)));
    let mut results = Vec::new();
    for (key, row) in rows {
        let Some(&person) = names.get(&row.person_id) else {
            continue;
        };
        let name = medication_name(row.friendly_name.as_deref(), row.name.as_deref());
        let subtitles = &labels["global_search"]["subtitles"];
        let (title, subtitle) = match key {
            SourceKey::Schedule(_) => {
                let title = interpolate(
                    &labels["global_search"]["result_titles"]["schedule"],
                    &[("medication", &name)],
                );
                let frequency = row
                    .frequency
                    .as_deref()
                    .unwrap_or_else(|| subtitles["no_frequency"].as_str().unwrap_or_default());
                let subtitle = interpolate(
                    &subtitles["schedule"],
                    &[("person", person), ("frequency", frequency)],
                );
                (title, subtitle)
            }
            SourceKey::Assignment(_) => (
                name,
                interpolate(&subtitles["person_medication"], &[("person", person)]),
            ),
        };
        results.push(SearchResult::new(
            Target::Source {
                key,
                person: PersonId::from_database(row.person_id),
                medication: MedicationId::from_database(row.medication_id),
                updated_at: row.updated_at,
            },
            title,
            subtitle,
            format!(
                "/households/{slug}/people/{}#{}_{}",
                row.person_id,
                key.name(),
                row.id
            ),
            query,
            &[person],
        ));
    }
    Ok(results)
}
