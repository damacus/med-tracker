use super::{
    LIMIT, SearchResult, Target, candidates, escape_pattern, interpolate, medication_name,
};
use crate::models::{
    access::{self, TenantTransaction},
    care::dose_occurrences::SourceKey,
    entities::{medication, person, person_medication, schedule},
    errors::OperationError,
    ids::{MedicationId, PersonId},
};
use chrono::NaiveDateTime;
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, FromQueryResult, JoinType, QueryFilter, QuerySelect,
    QueryTrait, Select,
    sea_query::{Expr, ExprTrait, Func, UnionType},
};
use serde_json::Value;

#[derive(FromQueryResult)]
struct Source {
    is_schedule: bool,
    id: i64,
    person_id: i64,
    person_name: String,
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
    unicode_matches: &[i64],
) -> Result<Vec<SearchResult>, OperationError> {
    let people = access::person_queries::household_people(tenant.scope())
        .select_only()
        .columns([person::Column::Id, person::Column::Name])
        .into_query();
    let participant = Expr::col(person::Column::Name.as_column_ref());
    let medicine: Expr = Func::coalesce([
        Expr::col(medication::Column::Name.as_column_ref()),
        Expr::val(""),
    ])
    .into();
    let needs_rust =
        candidates::unicode(medicine.clone()).or(candidates::unicode(participant.clone()));
    let keys = [
        candidates::sort_key(medicine),
        candidates::sort_key(participant.clone()),
    ];
    let medicines = access::medication_scope(tenant)
        .select_only()
        .columns([
            medication::Column::Id,
            medication::Column::Name,
            medication::Column::FriendlyName,
        ])
        .into_query();
    let term = format!("%{}%", escape_pattern(query));
    let matching = Condition::any()
        .add(medication::Column::Name.ilike(&term))
        .add(candidates::ascii_match(participant, &query.to_lowercase()))
        .add(person::Column::Id.eq_any(unicode_matches.iter().copied()));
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
        .column_as(person::Column::Name, "person_name")
        .expr_as(Expr::val(true), "is_schedule")
        .filter(matching.clone());
    QueryTrait::query(&mut schedules).join_subquery(
        JoinType::InnerJoin,
        medicines.clone(),
        medication::Entity,
        Expr::col(medication::Column::Id.as_column_ref())
            .equals(schedule::Column::MedicationId.as_column_ref()),
    );
    QueryTrait::query(&mut schedules).join_subquery(
        JoinType::InnerJoin,
        people.clone(),
        person::Entity,
        Expr::col(person::Column::Id.as_column_ref())
            .equals(schedule::Column::PersonId.as_column_ref()),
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
        .column_as(person::Column::Name, "person_name")
        .expr_as(Expr::val(false), "is_schedule")
        .filter(matching);
    QueryTrait::query(&mut assignments).join_subquery(
        JoinType::InnerJoin,
        medicines,
        medication::Entity,
        Expr::col(medication::Column::Id.as_column_ref())
            .equals(person_medication::Column::MedicationId.as_column_ref()),
    );
    QueryTrait::query(&mut assignments).join_subquery(
        JoinType::InnerJoin,
        people,
        person::Entity,
        Expr::col(person::Column::Id.as_column_ref())
            .equals(person_medication::Column::PersonId.as_column_ref()),
    );
    let mut sources = candidates::first_with_unicode(schedules, needs_rust.clone(), keys.clone());
    let assignments = candidates::first_with_unicode(assignments, needs_rust, keys);
    QueryTrait::query(&mut sources).union(UnionType::All, assignments.into_query());
    let (schedules, assignments) = sources
        .into_model::<Source>()
        .all(tenant.transaction())
        .await?
        .into_iter()
        .partition(|row| row.is_schedule);
    let ranked = |mut rows: Vec<Source>| {
        rows.sort_by_cached_key(|row| {
            (
                row.name.as_deref().unwrap_or_default().to_lowercase(),
                row.person_name.to_lowercase(),
            )
        });
        rows.into_iter().take(LIMIT)
    };
    let rows = ranked(schedules)
        .map(|row| (SourceKey::Schedule(row.id), row))
        .chain(ranked(assignments).map(|row| (SourceKey::Assignment(row.id), row)));
    let mut results = Vec::new();
    for (key, row) in rows {
        let person = row.person_name.as_str();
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
