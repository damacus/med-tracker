use super::*;
use sea_orm::{
    QueryTrait,
    sea_query::{Asterisk, Expr, ExprTrait, Query},
};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Serialize)]
pub(crate) struct TileCondition {
    title: String,
    status: &'static str,
    certainty: &'static str,
}

pub(in crate::models::care) async fn tile(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<(Vec<TileCondition>, i64, Expr), OperationError> {
    use condition::Column;
    let subject = || {
        scope(tenant)
            .filter(Column::PersonId.eq(person_id))
            .filter(Column::ActivityStatus.eq(ConditionActivityStatus::Active.to_db()))
    };
    let count = subject()
        .select_only()
        .expr(Column::Id.count())
        .into_query();
    let rows = subject()
        .select_only()
        .columns([
            Column::Id,
            Column::Title,
            Column::ActivityStatus,
            Column::Certainty,
            Column::UpdatedAt,
        ])
        .expr_as(Expr::SubQuery(None, Box::new(count.into())), "active_count")
        .order_by_asc(Column::Title)
        .order_by_asc(Column::Id)
        .limit(3)
        .into_tuple::<(i64, String, i32, i32, chrono::NaiveDateTime, i64)>()
        .all(tenant.transaction())
        .await?;
    let mut current = Expr::val(true);
    let mut items = Vec::new();
    let total = rows.first().map_or(0, |row| row.5);
    for (id, title, status, certainty, updated, _) in rows {
        current = current.and(Expr::exists(
            subject()
                .filter(Column::Id.eq(id))
                .filter(Column::UpdatedAt.eq(updated))
                .select_only()
                .column(Column::Id)
                .into_query(),
        ));
        items.push(TileCondition {
            title,
            status: ConditionActivityStatus::from_db(status).as_str(),
            certainty: ConditionCertainty::from_db(certainty).as_str(),
        });
    }
    Ok((items, total, current))
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserLinkedEpisodeSummary {
    #[serde(skip)]
    pub(crate) link_id: i64,
    pub id: i64,
    pub portable_id: String,
    pub title: String,
    pub event_kind: &'static str,
    pub started_on: String,
    pub ended_on: Option<String>,
    pub ongoing: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserConditionSummary {
    pub id: i64,
    pub portable_id: String,
    pub person_id: i64,
    pub title: String,
    pub activity_status: &'static str,
    pub certainty: &'static str,
    pub provenance: &'static str,
    pub diagnostic_source: Option<String>,
    pub consulted_on: Option<String>,
    pub service_type: Option<String>,
    pub started_on: Option<String>,
    pub ended_on: Option<String>,
    pub clinician_name: Option<String>,
    pub practice_name: Option<String>,
    pub notes: Option<String>,
    pub etag: String,
    pub linked_episodes: Vec<BrowserLinkedEpisodeSummary>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrowserConditionOption {
    pub id: i64,
    pub portable_id: String,
    pub title: String,
    pub activity_status: &'static str,
}

fn to_browser_summary(
    row: &condition::Model,
    etag: String,
    linked_episodes: Vec<BrowserLinkedEpisodeSummary>,
) -> BrowserConditionSummary {
    BrowserConditionSummary {
        id: row.id,
        portable_id: row.portable_id.clone(),
        person_id: row.person_id,
        title: row.title.clone(),
        activity_status: ConditionActivityStatus::from_db(row.activity_status).as_str(),
        certainty: ConditionCertainty::from_db(row.certainty).as_str(),
        provenance: ConditionProvenance::from_db(row.provenance).as_str(),
        diagnostic_source: row.diagnostic_source.clone(),
        consulted_on: row.consulted_on.map(|day| day.to_string()),
        service_type: row.service_type.clone(),
        started_on: row.started_on.map(|d| d.format("%Y-%m-%d").to_string()),
        ended_on: row.ended_on.map(|d| d.format("%Y-%m-%d").to_string()),
        clinician_name: row.clinician_name.clone(),
        practice_name: row.practice_name.clone(),
        notes: row.notes.clone(),
        etag,
        linked_episodes,
    }
}

pub async fn collection(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<Vec<BrowserConditionSummary>, OperationError> {
    access::recheck(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::View).await?;
    let portable = person::Entity::find_by_id(person_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?
        .portable_id;
    Ok(records(tenant, person_id, &portable, None).await?.0)
}

#[derive(Clone, Copy)]
pub(crate) enum Route<'a> {
    Index,
    Show(&'a str),
    Form(Option<&'a str>),
}

pub(crate) struct Read {
    pub person: crate::views::people::Person,
    pub presentation: crate::models::identity::browser::EpisodePresentation,
    pub conditions: Vec<BrowserConditionSummary>,
}

pub(crate) async fn read(
    page: &crate::models::identity::browser::BrowserPage,
    person_id: &str,
    route: Route<'_>,
) -> Result<Read, OperationError> {
    let person = crate::models::care::people::browser::page_subject(page, person_id).await?;
    let (conditions, disclosure) = match route {
        Route::Form(None) => (Vec::new(), Expr::val(true)),
        Route::Index => page_records(&page.tenant, &person, None).await?,
        Route::Show(id) | Route::Form(Some(id)) => {
            page_records(&page.tenant, &person, Some(id)).await?
        }
    };
    let presentation =
        crate::models::identity::browser::finish_subject_page(page, person.id, disclosure).await?;
    if matches!(route, Route::Form(_)) && !presentation.can_manage {
        return Err(OperationError::Forbidden);
    }
    if matches!(route, Route::Show(_) | Route::Form(Some(_))) && conditions.is_empty() {
        return Err(OperationError::NotFound);
    }
    Ok(Read {
        person,
        presentation,
        conditions,
    })
}

pub(in crate::models::care) async fn page_records(
    tenant: &TenantTransaction,
    person: &crate::views::people::Person,
    id: Option<&str>,
) -> Result<(Vec<BrowserConditionSummary>, Expr), OperationError> {
    records(tenant, person.id, &person.portable_id, id).await
}

async fn records(
    tenant: &TenantTransaction,
    person_id: i64,
    portable: &str,
    id: Option<&str>,
) -> Result<(Vec<BrowserConditionSummary>, Expr), OperationError> {
    let subject = || scope(tenant).filter(condition::Column::PersonId.eq(person_id));
    let mut query = subject();
    if let Some(id) = id {
        if !doses::valid_identifier(id) {
            return Ok((Vec::new(), Expr::val(true)));
        }
        query = if let Ok(number) = id.parse::<i64>() {
            query.filter(condition::Column::Id.eq(number))
        } else {
            query.filter(condition::Column::PortableId.eq(id))
        };
    }
    let rows = query
        .order_by_asc(condition::Column::ActivityStatus)
        .order_by_asc(condition::Column::Title)
        .order_by_asc(condition::Column::Id)
        .all(tenant.transaction())
        .await?;
    if rows.is_empty() {
        return Ok((Vec::new(), Expr::val(true)));
    }
    let count = i64::try_from(rows.len()).map_err(|_| OperationError::Unavailable)?;
    let mut current = Expr::exists(
        subject()
            .filter(condition::Column::Id.eq_any(rows.iter().map(|row| row.id)))
            .select_only()
            .expr(Expr::val(1))
            .having(Expr::col(Asterisk).count().eq(count))
            .into_query(),
    );
    let links = || {
        health_event_condition::Entity::find()
            .in_tenant(tenant.scope().household_id)
            .filter(health_event_condition::Column::PersonId.eq(person_id))
    };
    let pairs = links()
        .filter(health_event_condition::Column::ConditionId.eq_any(rows.iter().map(|row| row.id)))
        .order_by_asc(health_event_condition::Column::Id)
        .find_also_related(health_event::Entity)
        .all(tenant.transaction())
        .await?;
    if !pairs.is_empty() {
        let expected = Query::select()
            .column(Asterisk)
            .from_values(
                pairs
                    .iter()
                    .map(|(link, _)| (link.id, link.condition_id, link.health_event_id)),
                "displayed_links",
            )
            .to_owned();
        let count = i64::try_from(pairs.len()).map_err(|_| OperationError::Unavailable)?;
        current = current.and(Expr::exists(
            links()
                .inner_join(health_event::Entity)
                .filter(
                    Expr::tuple([
                        Expr::col(health_event_condition::Column::Id.as_column_ref()),
                        Expr::col(health_event_condition::Column::ConditionId.as_column_ref()),
                        Expr::col(health_event_condition::Column::HealthEventId.as_column_ref()),
                    ])
                    .in_subquery(expected),
                )
                .select_only()
                .expr(Expr::val(1))
                .having(Expr::col(Asterisk).count().eq(count))
                .into_query(),
        ));
    }
    let mut by_condition: HashMap<i64, Vec<BrowserLinkedEpisodeSummary>> = HashMap::new();
    for (link, event) in pairs {
        let event = event.ok_or(OperationError::NotFound)?;
        by_condition
            .entry(link.condition_id)
            .or_default()
            .push(episode_summary(link.id, event));
    }
    let mut summaries = Vec::with_capacity(rows.len());
    for row in rows {
        let mut episodes = by_condition.remove(&row.id).unwrap_or_default();
        let linked = episodes
            .iter()
            .map(|ep| (ep.id, ep.portable_id.clone()))
            .collect();
        let data = condition_value(&row, Some(portable.to_owned()), linked);
        let etag = response_etag(&ConditionResponse { data })?;
        if id.is_some() {
            episodes.sort_by(|a, b| (&b.started_on, b.id).cmp(&(&a.started_on, a.id)));
        }
        summaries.push(to_browser_summary(&row, etag, episodes));
    }
    Ok((summaries, current))
}

pub async fn options(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<Vec<BrowserConditionOption>, OperationError> {
    access::recheck(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::View).await?;
    let rows = condition::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(condition::Column::PersonId.eq(person_id))
        .order_by_asc(condition::Column::ActivityStatus)
        .order_by_asc(condition::Column::Title)
        .order_by_asc(condition::Column::Id)
        .all(tenant.transaction())
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| BrowserConditionOption {
            id: row.id,
            portable_id: row.portable_id,
            title: row.title,
            activity_status: ConditionActivityStatus::from_db(row.activity_status).as_str(),
        })
        .collect())
}

fn episode_summary(link_id: i64, ev: health_event::Model) -> BrowserLinkedEpisodeSummary {
    BrowserLinkedEpisodeSummary {
        link_id,
        id: ev.id,
        portable_id: ev.portable_id,
        title: ev.title,
        event_kind: if ev.event_kind == 0 {
            "illness"
        } else {
            "suspected_side_effect"
        },
        started_on: ev.started_on.format("%Y-%m-%d").to_string(),
        ended_on: ev.ended_on.map(|d| d.format("%Y-%m-%d").to_string()),
        ongoing: ev.ended_on.is_none(),
    }
}

pub async fn show(
    tenant: &TenantTransaction,
    person_id: i64,
    id: &str,
) -> Result<BrowserConditionSummary, OperationError> {
    let row = selected(tenant, id).await?;
    if row.person_id != person_id {
        return Err(OperationError::NotFound);
    }
    let portable = person::Entity::find_by_id(person_id)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?
        .portable_id;
    records(tenant, person_id, &portable, Some(id))
        .await?
        .0
        .pop()
        .ok_or(OperationError::NotFound)
}

fn draft_attributes(
    person_id: i64,
    draft: &HashMap<String, String>,
    create: bool,
) -> Result<ConditionAttributes, OperationError> {
    let field = |key: &str| draft.get(key).map(|v| v.trim()).unwrap_or("");
    let title = {
        let t = field("title");
        if t.is_empty() {
            return Err(validation_err("title", "must not be blank"));
        }
        Some(t.to_owned())
    };
    let activity_status = ConditionActivityStatus::parse(field("activity_status"))
        .ok_or_else(|| validation_err("activity_status", "is invalid"))?;
    let certainty = ConditionCertainty::parse(field("certainty"))
        .ok_or_else(|| validation_err("certainty", "is invalid"))?;
    let provenance = ConditionProvenance::parse(field("provenance"))
        .ok_or_else(|| validation_err("provenance", "is invalid"))?;
    let started_on =
        parse_optional_date(&Value::String(field("started_on").to_owned()), "started_on")?;
    let ended_on = parse_optional_date(&Value::String(field("ended_on").to_owned()), "ended_on")?;
    let opt = |key: &str| -> Option<String> {
        let s = field(key);
        (!s.is_empty()).then(|| s.to_owned())
    };
    Ok(ConditionAttributes {
        person_id: create.then(|| person_id.to_string()),
        title,
        activity_status: Some(activity_status),
        certainty: Some(certainty),
        provenance: Some(provenance),
        diagnostic_source: draft
            .get("diagnostic_source")
            .map(|_| {
                opt("diagnostic_source")
                    .as_deref()
                    .map(DiagnosticSource::parse)
                    .transpose()
            })
            .transpose()?,
        consulted_on: draft
            .get("consulted_on")
            .map(|raw| parse_optional_date(&Value::String(raw.clone()), "consulted_on"))
            .transpose()?,
        service_type: draft.get("service_type").map(|_| opt("service_type")),
        started_on: Some(started_on),
        ended_on: Some(ended_on),
        clinician_name: Some(opt("clinician_name")),
        practice_name: Some(opt("practice_name")),
        notes: Some(opt("notes")),
    })
}

pub async fn save(
    tenant: &TenantTransaction,
    person_id: i64,
    id: Option<&str>,
    draft: &HashMap<String, String>,
    provenance: &CredentialProvenance,
) -> Result<condition::Model, OperationError> {
    sync::lock(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::Manage).await?;
    if let Some(id) = id {
        let row = selected(tenant, id).await?;
        if row.person_id != person_id {
            return Err(OperationError::NotFound);
        }
        let attrs = draft_attributes(person_id, draft, false)?;
        let expected = draft.get("etag").map(String::as_str);
        let (updated, _, _, _) = update(tenant, id, expected, attrs, provenance).await?;
        Ok(updated)
    } else {
        let attrs = draft_attributes(person_id, draft, true)?;
        let (created, _, _) = create(tenant, attrs, provenance).await?;
        Ok(created)
    }
}

pub async fn delete_for_person(
    tenant: &TenantTransaction,
    person_id: i64,
    id: &str,
    expected: &str,
    provenance: &CredentialProvenance,
) -> Result<(), OperationError> {
    sync::lock(tenant).await?;
    access::require_person_access(tenant, person_id, PersonAccess::Manage).await?;
    let row = selected(tenant, id).await?;
    if row.person_id != person_id {
        return Err(OperationError::NotFound);
    }
    delete(tenant, id, Some(expected), provenance).await?;
    Ok(())
}
