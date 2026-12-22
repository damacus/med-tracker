use super::*;
use crate::models::{
    care::{people, valid_identifier},
    entities::{health_event_dose_link, health_event_relation, household},
    identity::browser as identity,
};
use sea_orm::{FromQueryResult, Select};

pub(crate) struct EpisodeRead {
    pub person: crate::views::people::Person,
    pub detail: BrowserHealthEventDetail,
    pub care_zone: chrono_tz::Tz,
}

pub(crate) async fn read_episode(
    ctx: &AppContext,
    page: &identity::EpisodePage,
    person_id: &str,
    event_id: &str,
    doses: DosePage,
) -> Result<(EpisodeRead, identity::EpisodePresentation), OperationError> {
    let mut read = load_episode(ctx, page, person_id, event_id, doses).await?;
    let guardian = identity::episode_guardian(page, read.person.id, read.detail.event.id).await?;
    recheck_episode_ai(&page.tenant, &mut read).await?;
    let presentation = identity::finish_episode_page(guardian).await?;
    if !presentation.ai_allowed {
        read.detail.ai_summary_enabled = false;
        read.detail.ai_summary = None;
    }
    Ok((read, presentation))
}

#[derive(FromQueryResult)]
struct EpisodeRow {
    #[sea_orm(nested)]
    event: health_event::Model,
    care_zone: String,
    has_medications: bool,
    has_links: bool,
    #[sea_orm(nested)]
    options: EpisodeOptions,
}

#[derive(Clone, Copy, FromQueryResult)]
pub(super) struct EpisodeOptions {
    pub(super) conditions: bool,
    pub(super) doses: bool,
    pub(super) other_events: bool,
}

fn exists<E: EntityTrait>(query: Select<E>) -> Expr {
    Expr::exists(query.select_only().expr(Expr::val(1)).into_query())
}

fn dose_candidates(household_id: i64, person_id: i64) -> Expr {
    use medication_take::Column::{PersonMedicationId, ScheduleId, TakenAt};
    let schedules = schedule::Entity::find()
        .in_tenant(household_id)
        .filter(schedule::Column::PersonId.eq(person_id))
        .select_only()
        .column(schedule::Column::Id)
        .into_query();
    let assignments = person_medication::Entity::find()
        .in_tenant(household_id)
        .filter(person_medication::Column::PersonId.eq(person_id))
        .filter(person_medication::Column::AdministrationKind.eq(1))
        .select_only()
        .column(person_medication::Column::Id)
        .into_query();
    exists(
        medication_take::Entity::find()
            .in_tenant(household_id)
            .filter(TakenAt.is_not_null())
            .filter(
                ScheduleId
                    .in_subquery(schedules)
                    .and(PersonMedicationId.is_null())
                    .or(PersonMedicationId
                        .in_subquery(assignments)
                        .and(ScheduleId.is_null())),
            ),
    )
}

async fn select_episode(
    tenant: &TenantTransaction,
    person_id: i64,
    event_id: &str,
    can_record: bool,
) -> Result<EpisodeRow, OperationError> {
    if !valid_identifier(event_id) {
        return Err(OperationError::NotFound);
    }
    let household_id = tenant.scope().household_id;
    let selected = if let Ok(id) = event_id.parse::<i64>() {
        health_event::Column::Id.eq(id)
    } else {
        health_event::Column::PortableId.eq(event_id)
    };
    let event = health_event::Column::Id.as_column_ref();
    let medications = health_event_medication::Entity::find()
        .in_tenant(household_id)
        .filter(
            Expr::col(health_event_medication::Column::HealthEventId.as_column_ref())
                .equals(event.clone()),
        );
    let linked_conditions = health_event_condition::Entity::find()
        .in_tenant(household_id)
        .filter(health_event_condition::Column::PersonId.eq(person_id))
        .filter(
            Expr::col(health_event_condition::Column::HealthEventId.as_column_ref())
                .equals(event.clone()),
        );
    let linked_doses = health_event_dose_link::Entity::find()
        .in_tenant(household_id)
        .filter(health_event_dose_link::Column::PersonId.eq(person_id))
        .filter(
            Expr::col(health_event_dose_link::Column::HealthEventId.as_column_ref())
                .equals(event.clone()),
        );
    let relations = health_event_relation::Entity::find()
        .in_tenant(household_id)
        .filter(health_event_relation::Column::PersonId.eq(person_id))
        .filter(
            Expr::col(health_event_relation::Column::HealthEventId.as_column_ref())
                .equals(event.clone())
                .or(
                    Expr::col(health_event_relation::Column::RelatedHealthEventId.as_column_ref())
                        .equals(event),
                ),
        );
    let conditions = condition::Entity::find()
        .in_tenant(household_id)
        .filter(condition::Column::PersonId.eq(person_id));
    let other_events = health_event::Entity::find()
        .in_tenant(household_id)
        .filter(health_event::Column::PersonId.eq(person_id))
        .filter(selected.clone().not());
    let doses = if can_record {
        dose_candidates(household_id, person_id)
    } else {
        Expr::val(false)
    };
    super::super::scope(tenant)
        .filter(health_event::Column::PersonId.eq(person_id))
        .filter(selected)
        .inner_join(household::Entity)
        .column_as(household::Column::Timezone, "care_zone")
        .expr_as(exists(medications), "has_medications")
        .expr_as(
            exists(linked_conditions)
                .or(exists(relations))
                .or(exists(linked_doses)),
            "has_links",
        )
        .expr_as(exists(conditions), "conditions")
        .expr_as(exists(other_events), "other_events")
        .expr_as(doses, "doses")
        .into_model::<EpisodeRow>()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)
}

async fn load_episode(
    ctx: &AppContext,
    page: &identity::EpisodePage,
    person_id: &str,
    event_id: &str,
    doses: DosePage,
) -> Result<EpisodeRead, OperationError> {
    let tenant = &page.tenant;
    let zone = page.principal.time_zone();
    let (person, can_record) = people::browser::episode_subject(tenant, person_id, zone).await?;
    let row = select_episode(tenant, person.id, event_id, can_record).await?;
    let care_zone = row
        .care_zone
        .parse()
        .map_err(|_| OperationError::Unavailable)?;
    let medications = if row.has_medications {
        medication_links_for_events(tenant, &[row.event.id])
            .await?
            .remove(&row.event.id)
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let data = sync::health_events::value_for_show(
        tenant.transaction(),
        &row.event,
        &medications,
        Some(sync::health_events::EpisodeSubject {
            person: &person,
            has_links: row.has_links,
        }),
    )
    .await?;
    let detail = assemble_detail(
        ctx,
        tenant,
        doses,
        &row.event,
        medications,
        data,
        Some(row.options),
    )
    .await?;
    Ok(EpisodeRead {
        person,
        detail,
        care_zone,
    })
}

async fn recheck_episode_ai(
    tenant: &TenantTransaction,
    read: &mut EpisodeRead,
) -> Result<(), OperationError> {
    if !read.detail.ai_summary_enabled {
        return Ok(());
    }
    let settings = tenant.settings();
    let id = read.detail.event.id.to_string();
    let event = super::super::selected(tenant, &id).await?;
    if event.person_id != read.person.id {
        return Err(OperationError::NotFound);
    }
    let summary = ai_summary::read_optional(tenant, settings, &event).await?;
    if let Some(summary) = summary {
        let (_, current) =
            sync::health_events::representation(tenant.transaction(), &event).await?;
        if current == read.detail.event.api_etag {
            read.detail.ai_summary = Some(summary.into());
        }
    }
    read.detail.ai_summary_enabled =
        ai_summary::available(tenant, settings, read.person.id).await?;
    if !read.detail.ai_summary_enabled {
        read.detail.ai_summary = None;
    }
    Ok(())
}
