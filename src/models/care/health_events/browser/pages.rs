use super::*;
use crate::{
    models::{
        care::{measurements, people, valid_identifier},
        identity::browser::{BrowserPage, EpisodePresentation, finish_subject_page},
    },
    views::people::Person,
};
use sea_orm::{
    Select,
    sea_query::{Asterisk, Query},
};

#[derive(Default)]
pub(crate) struct TileSelection {
    pub weight: bool,
    pub care: bool,
    pub referrals: bool,
}

#[derive(Default, Serialize)]
pub(crate) struct HistoryTiles {
    waiting: i64,
    referrals: Vec<String>,
    care: Vec<(
        crate::models::profile::care_history::record::Kind,
        Option<String>,
    )>,
}

async fn history_tiles(
    page: &BrowserPage,
    person: i64,
    selected: &TileSelection,
) -> Result<HistoryTiles, OperationError> {
    use crate::models::{
        care::referrals,
        identity::resource::HistoryActor,
        ids::PersonId,
        profile::{
            care_history,
            personal_history::{ReadScope, record_tile_reads},
        },
    };
    let mut tiles = HistoryTiles::default();
    let actor = HistoryActor::browser(&page.principal);
    let subject = PersonId::from_database(person);
    let db = page.tenant.transaction();
    if !actor.permits_history() {
        return Ok(tiles);
    }
    let own = person == page.tenant.membership().person_id;
    if !own || selected.care {
        let access = if !own && selected.referrals {
            referrals::Access::begin(db, &actor, Some(subject))
                .await
                .map(|_| ())
        } else {
            care_history::authorize_subject(db, &actor, subject).await
        };
        match access {
            Ok(()) => {}
            Err(OperationError::NotFound | OperationError::Forbidden) => return Ok(tiles),
            Err(error) => return Err(error),
        }
    }
    let mut scopes = Vec::new();
    if selected.referrals {
        (tiles.waiting, tiles.referrals) = referrals::waiting_tile(db, subject).await?;
        scopes.push(ReadScope::Referrals {
            subject: Some(subject),
            write: false,
        });
    }
    if selected.care {
        tiles.care = care_history::tile(db, subject).await?;
        scopes.push(ReadScope::CareHistory(Some(subject)));
    }
    record_tile_reads(page, scopes).await?;
    Ok(tiles)
}

pub(crate) struct EventList {
    pub readings: Vec<measurements::Reading>,
    pub selection: TileSelection,
    pub history: HistoryTiles,
    pub active_count: i64,
    pub tile_conditions: Vec<conditions::browser::TileCondition>,
    pub person: Person,
    pub rows: Vec<health_event::Model>,
    pub journal: Vec<health_event_entry::Model>,
    pub conditions: Vec<conditions::browser::BrowserConditionSummary>,
    pub links: HashMap<i64, Vec<health_event_medication::Model>>,
    pub selector: Vec<crate::models::care::person_selector::PersonOption>,
    pub presentation: EpisodePresentation,
}

fn all_visible<E: EntityTrait>(query: Select<E>, len: usize) -> Result<Expr, OperationError> {
    let count = i64::try_from(len).map_err(|_| OperationError::Unavailable)?;
    Ok(Expr::exists(
        query
            .select_only()
            .expr(Expr::val(1))
            .having(Expr::col(Asterisk).count().eq(count))
            .into_query(),
    ))
}

pub(crate) async fn list<const OVERVIEW: bool>(
    page: &BrowserPage,
    id: &str,
    filter: &BrowserEventFilter,
    selected: impl FnOnce(i64) -> TileSelection,
) -> Result<EventList, OperationError> {
    let tenant = &page.tenant;
    let (person, mut selector, roster_current) = if OVERVIEW {
        let roster = crate::models::profile::shell_identity::participant_portraits(tenant).await?;
        let numeric = id.parse::<i64>().ok();
        let subject = roster
            .people
            .iter()
            .find(|row| match numeric {
                Some(number) => row.id == number,
                None => row.portable_id == id,
            })
            .ok_or(OperationError::NotFound)?;
        let visible = all_visible(
            access::person_queries::household_people(tenant.scope())
                .filter(person::Column::Id.eq_any(roster.people.iter().map(|row| row.id))),
            roster.people.len(),
        )?
        .and(people::browser::personal::current(tenant, subject)?);
        (
            people::browser::personal::person(page, subject),
            roster.options,
            visible,
        )
    } else {
        (
            people::browser::page_subject(page, id).await?,
            Vec::new(),
            Expr::val(true),
        )
    };
    let household = tenant.scope().household_id;
    let rows = filtered_rows(tenant, person.id, filter, OVERVIEW.then_some(3)).await?;
    let ids = rows.iter().map(|row| row.id).collect::<Vec<_>>();
    let mut current = if ids.is_empty() {
        Expr::val(true)
    } else {
        all_visible(
            super::super::scope(tenant)
                .filter(health_event::Column::PersonId.eq(person.id))
                .filter(health_event::Column::Id.eq_any(ids.iter().copied())),
            ids.len(),
        )?
    };
    let mut conditions = Vec::new();
    let mut links = HashMap::new();
    let mut journal = Vec::new();
    if !OVERVIEW {
        let (records, visible) = conditions::browser::page_records(tenant, &person, None).await?;
        conditions = records;
        current = current.and(visible);
        if !ids.is_empty() {
            links = medication_links_for_events(tenant, &ids).await?;
            journal = entries::ordered_for_events(tenant.transaction(), household, &ids).await?;
            if journal.iter().any(|entry| entry.person_id != person.id) {
                return Err(OperationError::Forbidden);
            }
            current = current.and(visible_associations(
                health_event_entry::Entity::find()
                    .in_tenant(household)
                    .filter(health_event_entry::Column::PersonId.eq(person.id)),
                health_event_entry::Column::Id,
                health_event_entry::Column::HealthEventId,
                journal
                    .iter()
                    .map(|entry| (entry.id, entry.health_event_id)),
            )?);
            current = current.and(visible_links(tenant, &links)?);
        }
    }
    let mut readings = Vec::new();
    let selection = if OVERVIEW {
        selected(person.id)
    } else {
        TileSelection::default()
    };
    let mut tile_conditions = Vec::new();
    let mut active_count = 0;
    let mut history = HistoryTiles::default();
    let presentation = if OVERVIEW {
        let (recent, visible) =
            measurements::browser::health_tiles(page, &person, selection.weight).await?;
        current = current.and(visible);
        readings = recent;
        let (items, count, visible) = conditions::browser::tile(tenant, person.id).await?;
        current = current.and(visible);
        active_count = count;
        tile_conditions = items;
        current = current.and(roster_current);
        for option in &mut selector {
            option.gravatar_url = None;
        }
        let referrals = if person.id == tenant.membership().person_id {
            Expr::val(true)
        } else {
            let minor = access::person_queries::household_people(tenant.scope())
                .filter(person::Column::Id.eq(person.id))
                .filter(person::Column::PersonType.eq(people::PersonKind::Minor.code()))
                .filter(
                    Expr::expr(
                        Func::cust("med_tracker.sharing_guardian")
                            .arg(Expr::col(person::Column::Id.as_column_ref())),
                    )
                    .is_not_null(),
                )
                .select_only()
                .column(person::Column::Id)
                .into_query();
            Expr::exists(minor)
        };
        if (selection.care || selection.referrals)
            && (person.id == tenant.membership().person_id
                || matches!(person.person_type, people::PersonKind::Minor))
        {
            history = history_tiles(page, person.id, &selection).await?;
        }
        crate::models::identity::browser::finish_overview_page(page, person.id, current, referrals)
            .await?
    } else {
        finish_subject_page(page, person.id, current).await?
    };
    if OVERVIEW
        && !measurements::trends::preferences::show_dashboard_weight(
            &presentation.shell_identity.account,
            &person.portable_id,
        )
    {
        readings.retain(|reading| reading.kind != measurements::Kind::BodyWeight);
    }
    Ok(EventList {
        readings,
        selection,
        active_count,
        history,
        tile_conditions,
        person,
        rows,
        journal,
        conditions,
        links,
        selector,
        presentation,
    })
}

fn visible_associations<E: EntityTrait>(
    query: Select<E>,
    id: E::Column,
    event_id: E::Column,
    pairs: impl Iterator<Item = (i64, i64)>,
) -> Result<Expr, OperationError> {
    let pairs = pairs.collect::<Vec<_>>();
    if pairs.is_empty() {
        return Ok(Expr::val(true));
    }
    let count = pairs.len();
    let expected = Query::select()
        .column(Asterisk)
        .from_values(pairs, "displayed_associations")
        .to_owned();
    let pair = Expr::tuple([
        Expr::col(id.as_column_ref()),
        Expr::col(event_id.as_column_ref()),
    ]);
    all_visible(query.filter(pair.in_subquery(expected)), count)
}

fn visible_links(
    tenant: &TenantTransaction,
    links: &HashMap<i64, Vec<health_event_medication::Model>>,
) -> Result<Expr, OperationError> {
    visible_associations(
        health_event_medication::Entity::find().in_tenant(tenant.scope().household_id),
        health_event_medication::Column::Id,
        health_event_medication::Column::HealthEventId,
        links
            .values()
            .flatten()
            .map(|link| (link.id, link.health_event_id)),
    )
}

pub(crate) fn list_fields(
    row: &health_event::Model,
    links: &[health_event_medication::Model],
) -> (&'static str, Option<&'static str>, String) {
    (
        if row.event_kind == 0 {
            "illness"
        } else {
            "suspected_side_effect"
        },
        severity_str(row.severity),
        sync::health_events::browser_etag(row, links),
    )
}

async fn edit_event(
    tenant: &TenantTransaction,
    person: &Person,
    id: &str,
) -> Result<(health_event::Model, Expr), OperationError> {
    access::require_person_access(tenant, person.id, PersonAccess::Manage).await?;
    if !valid_identifier(id) {
        return Err(OperationError::NotFound);
    }
    let event = || super::super::scope(tenant).filter(health_event::Column::PersonId.eq(person.id));
    let filter = if let Ok(number) = id.parse::<i64>() {
        health_event::Column::Id.eq(number)
    } else {
        health_event::Column::PortableId.eq(id)
    };
    let row = event()
        .filter(filter)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    let visible = all_visible(
        event()
            .filter(health_event::Column::Id.eq(row.id))
            .filter(health_event::Column::PortableId.eq(&row.portable_id))
            .filter(health_event::Column::UpdatedAt.eq(row.updated_at)),
        1,
    )?;
    Ok((row, visible))
}

pub(crate) type EditableEvent = (
    health_event::Model,
    Vec<health_event_medication::Model>,
    String,
);

pub(crate) struct EventForm {
    pub person: Person,
    pub event: Option<EditableEvent>,
    pub options: Vec<medication::Model>,
    pub started_on: Option<chrono::NaiveDate>,
}

pub(crate) async fn form(
    page: &BrowserPage,
    id: &str,
    event_id: Option<&str>,
) -> Result<(EventForm, EpisodePresentation), OperationError> {
    let tenant = &page.tenant;
    let person = people::browser::page_subject(page, id).await?;
    let (event, mut current) = if let Some(event_id) = event_id {
        let (row, visible) = edit_event(tenant, &person, event_id).await?;
        let mut links = medication_links_for_events(tenant, &[row.id]).await?;
        let current = visible.and(visible_links(tenant, &links)?);
        let links = links.remove(&row.id).unwrap_or_default();
        let etag = sync::health_events::browser_etag(&row, &links);
        (Some((row, links, etag)), current)
    } else {
        access::require_person_access(tenant, person.id, PersonAccess::Record).await?;
        (None, Expr::val(true))
    };
    let options = medication_choices(tenant, person.id)
        .order_by_asc(medication::Column::Name)
        .order_by_asc(medication::Column::Id)
        .all(tenant.transaction())
        .await?;
    if !options.is_empty() {
        current = current.and(all_visible(
            medication_choices(tenant, person.id)
                .filter(medication::Column::Id.eq_any(options.iter().map(|option| option.id))),
            options.len(),
        )?);
    }
    let started_on = if event.is_none() {
        Some(
            Utc::now()
                .with_timezone(&care_zone(tenant).await?)
                .date_naive(),
        )
    } else {
        None
    };
    let presentation = finish_subject_page(page, person.id, current).await?;
    if (event.is_some() && !presentation.can_manage)
        || (event.is_none() && !presentation.can_record)
    {
        return Err(OperationError::Forbidden);
    }
    Ok((
        EventForm {
            person,
            event,
            options,
            started_on,
        },
        presentation,
    ))
}

pub(crate) struct EntryForm {
    pub person: Person,
    pub event_id: i64,
    pub title: String,
    pub entry: BrowserEntryView,
}

pub(crate) async fn entry_form(
    page: &BrowserPage,
    id: &str,
    event_id: &str,
    entry_id: &str,
) -> Result<(EntryForm, EpisodePresentation), OperationError> {
    let tenant = &page.tenant;
    let person = people::browser::page_subject(page, id).await?;
    let (event, current) = edit_event(tenant, &person, event_id).await?;
    let entries = || {
        health_event_entry::Entity::find()
            .in_tenant(tenant.scope().household_id)
            .filter(health_event_entry::Column::PersonId.eq(person.id))
            .filter(health_event_entry::Column::HealthEventId.eq(event.id))
    };
    let mut selected = Condition::any().add(health_event_entry::Column::PortableId.eq(entry_id));
    if let Ok(number) = entry_id.parse::<i64>()
        && number.to_string() == entry_id
    {
        selected = selected.add(health_event_entry::Column::Id.eq(number));
    }
    let row = entries()
        .filter(selected)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    let visible = all_visible(
        entries()
            .filter(health_event_entry::Column::Id.eq(row.id))
            .filter(health_event_entry::Column::PortableId.eq(&row.portable_id))
            .filter(health_event_entry::Column::UpdatedAt.eq(row.updated_at)),
        1,
    )?;
    let entry = entry_view(entries::to_view(
        &row,
        event.portable_id,
        Some(person.portable_id.clone()),
    ))?;
    let presentation = finish_subject_page(page, person.id, current.and(visible)).await?;
    if !presentation.can_manage {
        return Err(OperationError::Forbidden);
    }
    Ok((
        EntryForm {
            person,
            event_id: event.id,
            title: event.title,
            entry,
        },
        presentation,
    ))
}
