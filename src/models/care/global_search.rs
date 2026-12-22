use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    authorization,
    care::{dose_occurrences::SourceKey, reports},
    entities::{location, medication, person},
    errors::OperationError,
    identity::browser::BrowserPage,
    ids::{MedicationId, PersonId},
    profile::shell_identity::ShellIdentity,
};
use chrono::{NaiveDate, NaiveDateTime};
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, FromQueryResult, JoinType, QueryFilter, QueryOrder,
    QuerySelect, QueryTrait,
    sea_query::{Expr, ExprTrait},
};
use serde::Serialize;
use serde_json::Value;

mod candidates;
mod disclosure;
mod sources;

const LIMIT: usize = 12;

#[derive(Clone, Copy)]
enum Target {
    Command,
    Person(PersonId),
    Medication(MedicationId),
    Location,
    Source {
        key: SourceKey,
        person: PersonId,
        medication: MedicationId,
        updated_at: NaiveDateTime,
    },
}

impl Target {
    fn kind(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Person(_) => "person",
            Self::Medication(_) => "medication",
            Self::Location => "location",
            Self::Source { key, .. } => key.name(),
        }
    }
}

#[derive(Clone, Serialize)]
pub struct SearchResult {
    #[serde(skip)]
    target: Target,
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub title: String,
    pub subtitle: String,
    pub path: String,
    pub score: i32,
}

impl SearchResult {
    fn new(
        target: Target,
        title: String,
        subtitle: String,
        path: String,
        query: &str,
        secondary: &[&str],
    ) -> Self {
        let score = score(&title, query, secondary);
        Self {
            target,
            kind: target.kind(),
            title,
            subtitle,
            path,
            score,
        }
    }
}

fn score(title: &str, query: &str, secondary: &[&str]) -> i32 {
    let title_match = title.trim().to_lowercase();
    let query_match = query.trim().to_lowercase();
    if title_match == query_match {
        100
    } else if title_match.starts_with(&query_match) {
        80
    } else if title_match.contains(&query_match) {
        60
    } else if secondary
        .iter()
        .any(|value| value.trim().to_lowercase().contains(&query_match))
    {
        40
    } else {
        0
    }
}

pub(crate) async fn html_page(
    page: &BrowserPage,
    slug: &str,
    query: &str,
    labels: &Value,
    today: NaiveDate,
) -> Result<(Vec<SearchResult>, ShellIdentity), OperationError> {
    if query.trim().is_empty() {
        return Ok((Vec::new(), page.finish_layout().await?));
    }
    let (results, current) = search(&page.tenant, slug, query, labels, today).await?;
    Ok((results, page.finish_actor(current).await?))
}

pub(crate) async fn json_page(
    page: &BrowserPage,
    slug: &str,
    query: &str,
    labels: &Value,
    today: NaiveDate,
) -> Result<Vec<SearchResult>, OperationError> {
    let (results, current) = search(&page.tenant, slug, query, labels, today).await?;
    page.finish_query(current).await?;
    Ok(results)
}

pub async fn query(
    tenant: &TenantTransaction,
    slug: &str,
    query: &str,
    labels: &Value,
    today: NaiveDate,
) -> Result<Vec<SearchResult>, OperationError> {
    access::recheck(tenant).await?;
    let (results, current) = search(tenant, slug, query, labels, today).await?;
    access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.eq(tenant.membership().person_id))
        .filter(current)
        .select_only()
        .column(person::Column::Id)
        .into_tuple::<i64>()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::Forbidden)?;
    access::recheck(tenant).await?;
    Ok(results)
}

async fn search(
    tenant: &TenantTransaction,
    slug: &str,
    query: &str,
    labels: &Value,
    today: NaiveDate,
) -> Result<(Vec<SearchResult>, Expr), OperationError> {
    let query = query.trim();
    let actor = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.eq(tenant.membership().person_id))
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::Forbidden)?;
    let mut results = commands(tenant, &actor, slug, labels, today).await?;
    if query.is_empty() {
        results.truncate(LIMIT);
        return Ok((results, disclosure::actor(tenant, &actor)));
    }
    for result in &mut results {
        result.score = score(&result.title, query, &[&result.subtitle]);
    }
    if query.chars().count() >= 2 {
        results.extend(records(tenant, slug, query, labels).await?);
    }
    results.retain(|result| result.score > 0);
    results.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| kind_order(a.kind).cmp(&kind_order(b.kind)))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    results.truncate(LIMIT);
    let current = disclosure::results(tenant, &actor, &results)?;
    Ok((results, current))
}

async fn commands(
    tenant: &TenantTransaction,
    actor: &person::Model,
    slug: &str,
    labels: &Value,
    today: NaiveDate,
) -> Result<Vec<SearchResult>, OperationError> {
    let can_manage_person = authorization::own_person_manage(tenant.membership(), actor)
        || access::has_person_access(tenant, PersonAccess::Manage).await?;
    let can_view_person =
        authorization::participating_person_access(tenant.membership(), actor, PersonAccess::View);
    let manager = access::can_manage_household(tenant);
    let can_create = manager || can_manage_person;
    let can_report = manager || reports::is_adult(actor, today);
    let mut results = Vec::new();
    let definitions = [
        (
            "medication_finder",
            "medications/finder",
            can_create || can_view_person,
        ),
        ("inventory", "medications", true),
        ("people", "people", true),
        ("locations", "locations", true),
        ("reports", "reports", can_report),
        ("add_medication", "medications/workflow", can_create),
        ("add_person", "people/new", manager),
        (
            "schedule_workflow",
            "medications/workflow?intent=schedule",
            can_manage_person,
        ),
    ];
    for (key, path, allowed) in definitions {
        if !allowed {
            continue;
        }
        let command = &labels["global_search"]["commands"][key];
        results.push(SearchResult {
            target: Target::Command,
            kind: "command",
            title: command["title"].as_str().unwrap_or_default().to_owned(),
            subtitle: command["subtitle"].as_str().unwrap_or_default().to_owned(),
            path: format!("/households/{slug}/{path}"),
            score: 50,
        });
    }
    Ok(results)
}

#[derive(FromQueryResult)]
struct NamedRow {
    id: i64,
    name: String,
}

#[derive(FromQueryResult)]
struct Medicine {
    id: i64,
    location_name: Option<String>,
    name: Option<String>,
    friendly_name: Option<String>,
    category: Option<String>,
    barcode: Option<String>,
    dmd_code: Option<String>,
}

async fn records(
    tenant: &TenantTransaction,
    slug: &str,
    query: &str,
    labels: &Value,
) -> Result<Vec<SearchResult>, OperationError> {
    let household_id = tenant.scope().household_id;
    let term = format!("%{}%", escape_pattern(query));
    let lower = query.to_lowercase();
    let people = candidates::names(
        access::person_queries::household_people(tenant.scope()),
        person::Column::Name,
        person::Column::Id,
        person::Column::Name,
        &lower,
    )
    .order_by_asc(person::Column::Name)
    .into_model::<NamedRow>()
    .all(tenant.transaction())
    .await?;
    let matching_people: Vec<_> = people
        .iter()
        .filter(|row| row.name.to_lowercase().contains(&lower))
        .collect();
    let mut results = Vec::new();
    for row in matching_people.iter().take(LIMIT) {
        results.push(SearchResult::new(
            Target::Person(PersonId::from_database(row.id)),
            row.name.clone(),
            label(labels, "person"),
            format!("/households/{slug}/people/{}", row.id),
            query,
            &[],
        ));
    }
    let mut medicines = access::medication_scope(tenant)
        .select_only()
        .columns([
            medication::Column::Id,
            medication::Column::Name,
            medication::Column::FriendlyName,
            medication::Column::Category,
            medication::Column::Barcode,
            medication::Column::DmdCode,
        ])
        .filter(
            Condition::any()
                .add(medication::Column::Name.ilike(&term))
                .add(medication::Column::FriendlyName.ilike(&term))
                .add(medication::Column::Category.ilike(&term))
                .add(medication::Column::Barcode.ilike(&term))
                .add(medication::Column::DmdCode.ilike(&term)),
        )
        .column_as(location::Column::Name, "location_name");
    QueryTrait::query(&mut medicines).join_subquery(
        JoinType::LeftJoin,
        location::Entity::find()
            .in_tenant(household_id)
            .select_only()
            .columns([location::Column::Id, location::Column::Name])
            .into_query(),
        location::Entity,
        Expr::col(location::Column::Id.as_column_ref())
            .equals(medication::Column::LocationId.as_column_ref()),
    );
    let medicines = medicines
        .order_by_asc(medication::Column::Name)
        .limit(LIMIT as u64)
        .into_model::<Medicine>()
        .all(tenant.transaction())
        .await?;
    let locations = candidates::names(
        location::Entity::find().in_tenant(household_id),
        location::Column::Name,
        location::Column::Id,
        location::Column::Id,
        &lower,
    )
    .order_by_asc(location::Column::Id)
    .into_model::<NamedRow>()
    .all(tenant.transaction())
    .await?;

    for row in &medicines {
        let subtitle = [row.category.as_deref(), row.location_name.as_deref()]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let subtitle = if subtitle.is_empty() {
            label(labels, "medication")
        } else {
            subtitle
        };
        results.push(SearchResult::new(
            Target::Medication(MedicationId::from_database(row.id)),
            medication_name(row.friendly_name.as_deref(), row.name.as_deref()),
            subtitle,
            format!("/households/{slug}/medications/{}", row.id),
            query,
            &[
                row.name.as_deref().unwrap_or_default(),
                row.category.as_deref().unwrap_or_default(),
                row.barcode.as_deref().unwrap_or_default(),
                row.dmd_code.as_deref().unwrap_or_default(),
            ],
        ));
    }
    for location in locations
        .iter()
        .filter(|row| row.name.to_lowercase().contains(&lower))
        .take(LIMIT)
    {
        results.push(SearchResult::new(
            Target::Location,
            location.name.clone(),
            label(labels, "location"),
            format!("/households/{slug}/locations/{}", location.id),
            query,
            &[],
        ));
    }
    let unicode_matches = matching_people
        .iter()
        .filter(|row| !row.name.is_ascii())
        .map(|row| row.id)
        .collect::<Vec<_>>();
    results.extend(sources::matches(tenant, slug, query, labels, &unicode_matches).await?);
    Ok(results)
}

fn medication_name(friendly: Option<&str>, name: Option<&str>) -> String {
    friendly
        .filter(|value| !value.is_empty())
        .or(name)
        .unwrap_or("Medication")
        .to_owned()
}

fn label(labels: &Value, kind: &str) -> String {
    labels["global_search"]["types"][kind]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn interpolate(template: &Value, values: &[(&str, &str)]) -> String {
    let mut output = template.as_str().unwrap_or_default().to_owned();
    for (key, value) in values {
        output = output.replace(&format!("%{{{key}}}"), value);
    }
    output
}

fn escape_pattern(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn kind_order(kind: &str) -> usize {
    match kind {
        "command" => 0,
        "person" => 1,
        "medication" => 2,
        "person_medication" => 3,
        "schedule" => 4,
        "location" => 5,
        _ => 6,
    }
}
