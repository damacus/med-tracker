use chrono::{DateTime, Days, NaiveDate, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, FromQueryResult, QueryFilter, QueryOrder,
    QuerySelect, Set,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

pub(crate) mod reminders;
pub(crate) mod shares;

use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    entities::health_event_entry,
    errors::OperationError,
    ids::PersonId,
};

mod draft {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "follow_up_drafts")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub owner_account_id: i64,
        pub person_id: i64,
        pub revision: i64,
        pub content: Json,
        pub reviewed: Json,
        pub editing: Option<Json>,
        pub last_request_id: Uuid,
        pub saved_at: DateTimeUtc,
    }

    #[derive(Clone, Copy, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Responsibility {
    Me,
    Practice,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Source {
    HandwrittenNotes,
    Recollection,
    Other,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Content {
    pub visit_on: Option<NaiveDate>,
    pub visit_ref: Option<String>,
    pub practice: String,
    pub source: Option<Source>,
    pub supplied_by: String,
    pub source_notes: String,
    pub wording: String,
    pub responsibility: Option<Responsibility>,
    pub timing: String,
    pub known_date: Option<NaiveDate>,
    pub tracking_rows: Option<u8>,
    pub tracking_from: Option<NaiveDate>,
    pub tracking_label: String,
}

impl Content {
    fn validate(&self) -> Result<(), OperationError> {
        for (text, limit) in [
            (&self.practice, 200),
            (&self.supplied_by, 200),
            (&self.source_notes, 4000),
            (&self.wording, 2000),
            (&self.timing, 200),
            (&self.tracking_label, 100),
        ] {
            if text.chars().count() > limit {
                return Err(OperationError::Validation { details: json!({}) });
            }
        }
        if let Some(rows) = self.tracking_rows
            && (!(1..=31).contains(&rows)
                || self.tracking_from.is_some_and(|start| {
                    start
                        .checked_add_days(Days::new(u64::from(rows - 1)))
                        .is_none()
                }))
        {
            return Err(validation());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Intent {
    Confirm,
    Question,
    Discard,
    RestoreWording,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Personal,
    Practice,
    Question,
}

#[derive(Deserialize, Serialize)]
struct ReviewedItem {
    id: Uuid,
    kind: Kind,
    evidence: Content,
    #[serde(default)]
    completed: bool,
    #[serde(default)]
    private_note: String,
    #[serde(default)]
    next_visit: bool,
    #[serde(default)]
    answer: Option<String>,
    reviewed_by_account_id: i64,
    reviewed_by: String,
    reviewed_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub(crate) struct PlanItem {
    pub id: Uuid,
    pub completed: bool,
    pub personal: bool,
    pub private_note: String,
    pub reminder: Option<String>,
    pub answer: Option<String>,
    pub answered: bool,
    pub next_visit: bool,
    pub wording: String,
    pub timing: String,
    pub known_date: Option<NaiveDate>,
    pub reviewed_by: String,
    pub reviewed_on: NaiveDate,
    pub source: Option<Source>,
    pub visit: Option<VisitChoice>,
    pub supplied_by: String,
    pub source_notes: String,
    pub tracking_dates: Vec<Option<NaiveDate>>,
    pub tracking_label: String,
    pub visit_on: Option<NaiveDate>,
    pub practice: String,
}

#[derive(Default, Serialize)]
pub(crate) struct Plan {
    pub revision: i64,
    pub completed: Vec<PlanItem>,
    pub visit_on: Option<NaiveDate>,
    pub practice: String,
    pub personal: Vec<PlanItem>,
    pub practice_actions: Vec<PlanItem>,
    pub questions: Vec<PlanItem>,
    pub next_visit: Vec<PlanItem>,
    pub answered: Vec<PlanItem>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Draft {
    pub id: Uuid,
    pub revision: i64,
    pub content: Content,
    #[serde(skip_deserializing)]
    pub editing: bool,
}

#[derive(Deserialize, Serialize)]
struct EditState {
    previous: ReviewedItem,
    suspended: Content,
}

pub(crate) async fn can_edit(
    tenant: &TenantTransaction,
    person: PersonId,
) -> Result<bool, OperationError> {
    if tenant.membership().person_id != person.get() {
        return Ok(false);
    }
    access::can_access_person(tenant, person.get(), PersonAccess::Manage).await
}

pub(crate) async fn authorize(
    tenant: &TenantTransaction,
    person: PersonId,
) -> Result<(), OperationError> {
    if can_edit(tenant, person).await? {
        Ok(())
    } else {
        Err(OperationError::NotFound)
    }
}

fn scoped(tenant: &TenantTransaction, person: PersonId) -> sea_orm::Select<draft::Entity> {
    draft::Entity::find()
        .filter(draft::Column::OwnerAccountId.eq(tenant.scope().actor.account_id))
        .filter(draft::Column::PersonId.eq(person.get()))
}

fn decode<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> Result<T, OperationError> {
    serde_json::from_value(value).map_err(|_| OperationError::unavailable("follow_up_content"))
}

fn encode<T: Serialize>(value: T) -> Result<serde_json::Value, OperationError> {
    serde_json::to_value(value).map_err(|_| OperationError::unavailable("follow_up_content"))
}

pub(crate) async fn entry_state(
    tenant: &TenantTransaction,
    person: PersonId,
) -> Result<Option<bool>, OperationError> {
    let row = scoped(tenant, person)
        .select_only()
        .column(draft::Column::Reviewed)
        .into_tuple::<serde_json::Value>()
        .one(tenant.transaction())
        .await?;
    row.map(|json| decode::<Vec<ReviewedItem>>(json).map(|entries| !entries.is_empty()))
        .transpose()
}

pub(crate) fn current(
    tenant: &TenantTransaction,
    person: PersonId,
    revision: i64,
) -> sea_orm::sea_query::Expr {
    use sea_orm::{QueryTrait, sea_query::Expr};
    if revision == 0 {
        return Expr::val(true);
    }
    Expr::exists(
        scoped(tenant, person)
            .filter(draft::Column::Revision.eq(revision))
            .select_only()
            .column(draft::Column::Id)
            .into_query(),
    )
}

pub(crate) async fn open(
    tenant: &TenantTransaction,
    person: PersonId,
) -> Result<Draft, OperationError> {
    authorize(tenant, person).await?;
    match scoped(tenant, person).one(tenant.transaction()).await? {
        Some(row) => Ok(Draft {
            id: row.id,
            revision: row.revision,
            content: decode(row.content)?,
            editing: row.editing.is_some(),
        }),
        None => Ok(Draft {
            id: Uuid::new_v4(),
            revision: 0,
            content: Content::default(),
            editing: false,
        }),
    }
}

pub(crate) async fn plan(
    tenant: &TenantTransaction,
    person: PersonId,
    private_zone: Option<chrono_tz::Tz>,
) -> Result<Plan, OperationError> {
    authorize(tenant, person).await?;
    let row = scoped(tenant, person)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    let items = decode::<Vec<ReviewedItem>>(row.reviewed)?;

    let first = items.first().ok_or(OperationError::NotFound)?;
    let same_visit = items.iter().all(|item| {
        item.evidence.visit_on == first.evidence.visit_on
            && item.evidence.practice == first.evidence.practice
            && item.evidence.visit_ref == first.evidence.visit_ref
    });
    let mut plan = Plan {
        revision: row.revision,
        ..Plan::default()
    };
    if same_visit {
        plan.visit_on = first.evidence.visit_on;
        plan.practice.clone_from(&first.evidence.practice);
    }
    let reminders = if private_zone.is_some() {
        reminders::for_plan(tenant, person).await?
    } else {
        std::collections::HashMap::new()
    };
    let linked_visits = if private_zone.is_some() {
        visit_choices(
            visit_query(tenant, person).filter(
                health_event_entry::Column::PortableId.is_in(
                    items
                        .iter()
                        .filter_map(|item| item.evidence.visit_ref.as_deref()),
                ),
            ),
        )
        .all(tenant.transaction())
        .await?
    } else {
        Vec::new()
    };
    for item in items {
        if item.answer.is_some() && private_zone.is_none() {
            continue;
        }
        let projected = PlanItem {
            id: item.id,
            completed: item.completed,
            personal: matches!(item.kind, Kind::Personal),
            private_note: if private_zone.is_some() {
                item.private_note
            } else {
                String::new()
            },
            reminder: private_zone.and_then(|zone| {
                reminders.get(&item.id).map(|due| {
                    due.with_timezone(&zone)
                        .format("%d %B %Y at %H:%M %Z")
                        .to_string()
                })
            }),
            answered: item.answer.is_some(),
            answer: item.answer,
            next_visit: item.next_visit,
            wording: item.evidence.wording,
            timing: item.evidence.timing,
            known_date: item.evidence.known_date,
            reviewed_by: item.reviewed_by,
            reviewed_on: item.reviewed_at.date_naive(),
            source: item.evidence.source,
            visit: item.evidence.visit_ref.as_ref().and_then(|id| {
                linked_visits
                    .iter()
                    .find(|visit| visit.portable_id == *id)
                    .cloned()
            }),
            supplied_by: if private_zone.is_some() {
                item.evidence.supplied_by
            } else {
                String::new()
            },
            source_notes: if private_zone.is_some() {
                item.evidence.source_notes
            } else {
                String::new()
            },
            tracking_dates: if matches!(item.kind, Kind::Personal) {
                (0..item.evidence.tracking_rows.unwrap_or(0))
                    .map(|day| {
                        item.evidence
                            .tracking_from
                            .and_then(|start| start.checked_add_days(Days::new(u64::from(day))))
                    })
                    .collect()
            } else {
                Vec::new()
            },
            tracking_label: item.evidence.tracking_label,
            visit_on: if same_visit {
                None
            } else {
                item.evidence.visit_on
            },
            practice: if same_visit {
                String::new()
            } else {
                item.evidence.practice
            },
        };
        match item.kind {
            Kind::Personal if item.completed => plan.completed.push(projected),
            Kind::Personal => plan.personal.push(projected),
            Kind::Practice => plan.practice_actions.push(projected),
            Kind::Question if projected.answer.is_some() => plan.answered.push(projected),
            Kind::Question if item.next_visit => plan.next_visit.push(projected),
            Kind::Question => plan.questions.push(projected),
        }
    }
    Ok(plan)
}

pub(crate) struct Change {
    pub draft: Draft,
    pub request_id: Uuid,
    pub intent: Option<Intent>,
}

fn stale() -> OperationError {
    OperationError::Conflict {
        code: "stale_version".into(),
        details: json!({}),
    }
}

fn validation() -> OperationError {
    OperationError::Validation { details: json!({}) }
}

fn review(
    input: &mut Content,
    items: &mut Vec<ReviewedItem>,
    intent: Intent,
    account: i64,
    name: &str,
) -> Result<(), OperationError> {
    let kind = match intent {
        Intent::Confirm => Some(match input.responsibility {
            Some(Responsibility::Me) => Kind::Personal,
            Some(Responsibility::Practice) => Kind::Practice,
            None => return Err(validation()),
        }),
        Intent::Question => Some(Kind::Question),
        Intent::Discard => None,
        Intent::RestoreWording => return Err(validation()),
    };
    if let Some(kind) = kind {
        if input.wording.trim().is_empty() || items.len() >= 100 {
            return Err(validation());
        }
        items.push(ReviewedItem {
            id: Uuid::new_v4(),
            kind,
            evidence: input.clone(),
            completed: false,
            private_note: String::new(),
            next_visit: false,
            answer: None,
            reviewed_by_account_id: account,
            reviewed_by: name.into(),
            reviewed_at: Utc::now(),
        });
    }
    input.wording.clear();
    input.responsibility = None;
    input.timing.clear();
    input.known_date = None;
    input.tracking_rows = None;
    input.tracking_from = None;
    input.tracking_label.clear();
    Ok(())
}

pub(crate) async fn save(
    tenant: &TenantTransaction,
    person: PersonId,
    reviewer: &str,
    change: Change,
) -> Result<Draft, OperationError> {
    authorize(tenant, person).await?;
    let Change {
        draft: mut input,
        request_id,
        intent,
    } = change;
    input.content.validate()?;
    let next = input
        .revision
        .checked_add(1)
        .filter(|value| *value > 0)
        .ok_or_else(validation)?;
    let prior = scoped(tenant, person)
        .lock_exclusive()
        .one(tenant.transaction())
        .await?;
    if let Some(row) = &prior {
        if row.id == input.id && row.last_request_id == request_id && row.revision == next {
            return Ok(Draft {
                id: row.id,
                revision: row.revision,
                content: decode(row.content.clone())?,
                editing: row.editing.is_some(),
            });
        }
        if row.id != input.id || row.revision != input.revision {
            return Err(stale());
        }
    } else if input.revision != 0 {
        return Err(stale());
    }
    if let Some(visit_id) = input.content.visit_ref.as_deref() {
        let previous = prior
            .as_ref()
            .map(|row| decode::<Content>(row.content.clone()))
            .transpose()?;
        let unchanged = previous
            .as_ref()
            .and_then(|content| content.visit_ref.as_deref())
            == Some(visit_id);
        if !unchanged
            && visit_query(tenant, person)
                .filter(health_event_entry::Column::PortableId.eq(visit_id))
                .one(tenant.transaction())
                .await?
                .is_none()
        {
            return Err(validation());
        }
    }
    let mut items = match &prior {
        Some(row) => decode::<Vec<ReviewedItem>>(row.reviewed.clone())?,
        None => Vec::new(),
    };

    let mut editing = prior
        .as_ref()
        .and_then(|row| row.editing.clone())
        .map(decode::<EditState>)
        .transpose()?;
    match intent {
        Some(Intent::RestoreWording) => {
            let state = editing.as_ref().ok_or_else(validation)?;
            input.content = state.previous.evidence.clone();
        }
        Some(intent) => {
            review(
                &mut input.content,
                &mut items,
                intent,
                tenant.scope().actor.account_id,
                reviewer,
            )?;
            if let Some(edited) = editing.take() {
                if matches!(intent, Intent::Confirm | Intent::Question)
                    && let Some(reviewed) = items.last_mut()
                {
                    reviewed.private_note = edited.previous.private_note;
                }
                input.content = edited.suspended;
            }
        }
        None => {}
    }
    input.editing = editing.is_some();
    let content = encode(&input.content)?;
    let reviewed = encode(items)?;
    let saved_at = Utc::now();
    if let Some(row) = prior {
        let mut row: draft::ActiveModel = row.into();
        row.revision = Set(next);
        row.content = Set(content);
        row.reviewed = Set(reviewed);
        row.editing = Set(editing.map(encode).transpose()?);
        row.last_request_id = Set(request_id);
        row.saved_at = Set(saved_at);
        row.update(tenant.transaction()).await?;
    } else {
        draft::Entity::insert(draft::ActiveModel {
            id: Set(input.id),
            owner_account_id: Set(tenant.scope().actor.account_id),
            person_id: Set(person.get()),
            revision: Set(next),
            content: Set(content),
            reviewed: Set(reviewed),
            editing: Set(None),
            last_request_id: Set(request_id),
            saved_at: Set(saved_at),
        })
        .on_conflict_do_nothing_on([draft::Column::OwnerAccountId, draft::Column::PersonId])
        .exec(tenant.transaction())
        .await?;
        let stored = scoped(tenant, person)
            .one(tenant.transaction())
            .await?
            .ok_or(OperationError::NotFound)?;
        if stored.id != input.id || stored.last_request_id != request_id || stored.revision != next
        {
            return Err(stale());
        }
    }
    Ok(Draft {
        revision: next,
        ..input
    })
}

pub(crate) async fn revision(
    tenant: &TenantTransaction,
    person: PersonId,
) -> Result<i64, OperationError> {
    authorize(tenant, person).await?;
    scoped(tenant, person)
        .select_only()
        .column(draft::Column::Revision)
        .into_tuple::<i64>()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TaskChange {
    Edit,
    Complete,
    Reopen,
    SaveNote,
    SetReminder,
    CancelReminder,
    BringQuestion,
    RemoveQuestionFromNextVisit,
    AnswerQuestion,
}

pub(crate) struct TaskUpdate {
    pub revision: i64,
    pub intent: TaskChange,
    pub note: Option<String>,
    pub due: Option<DateTime<Utc>>,
}

pub(crate) async fn change_task(
    tenant: &TenantTransaction,
    subject: PersonId,
    id: Uuid,
    change: TaskUpdate,
) -> Result<(), OperationError> {
    authorize(tenant, subject).await?;
    crate::models::care::push_subscriptions::lock_account(tenant).await?;
    let TaskUpdate {
        revision,
        intent,
        note,
        due,
    } = change;
    let stored = scoped(tenant, subject)
        .lock_exclusive()
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    if stored.revision != revision {
        return Err(stale());
    }
    let mut items = decode::<Vec<ReviewedItem>>(stored.reviewed.clone())?;
    let index = items
        .iter()
        .position(|item| item.id == id)
        .ok_or(OperationError::NotFound)?;
    let mut update: draft::ActiveModel = stored.clone().into();
    match intent {
        TaskChange::Edit => {
            if matches!(items[index].kind, Kind::Question) {
                return Err(OperationError::NotFound);
            }
            if stored.editing.is_some() {
                return Err(stale());
            }
            let previous = items.remove(index);
            update.content = Set(encode(&previous.evidence)?);
            update.editing = Set(Some(encode(EditState {
                previous,
                suspended: decode(stored.content)?,
            })?));
            shares::stop_all(tenant, subject, id).await?;
            reminders::cancel(tenant, subject, id).await?;
        }
        TaskChange::Complete | TaskChange::Reopen => {
            if !matches!(items[index].kind, Kind::Personal) {
                return Err(OperationError::NotFound);
            }
            items[index].completed = matches!(intent, TaskChange::Complete);
            if items[index].completed {
                reminders::cancel(tenant, subject, id).await?;
            }
        }
        TaskChange::SaveNote => {
            let note = note.unwrap_or_default();
            if matches!(items[index].kind, Kind::Question) || note.chars().count() > 2000 {
                return Err(validation());
            }
            items[index].private_note = note;
        }
        TaskChange::SetReminder => {
            if !matches!(items[index].kind, Kind::Personal) || items[index].completed {
                return Err(OperationError::NotFound);
            }
            reminders::set(tenant, subject, id, due.ok_or_else(validation)?).await?;
        }
        TaskChange::CancelReminder => reminders::cancel(tenant, subject, id).await?,
        TaskChange::BringQuestion
        | TaskChange::RemoveQuestionFromNextVisit
        | TaskChange::AnswerQuestion => {
            if !matches!(items[index].kind, Kind::Question) || items[index].answer.is_some() {
                return Err(OperationError::NotFound);
            }
            match intent {
                TaskChange::AnswerQuestion => {
                    let answer = note.unwrap_or_default();
                    if answer.chars().count() > 2000 {
                        return Err(validation());
                    }
                    items[index].answer = Some(answer);
                    items[index].next_visit = false;
                }
                _ => items[index].next_visit = matches!(intent, TaskChange::BringQuestion),
            }
        }
    }
    update.revision = Set(revision.checked_add(1).ok_or_else(stale)?);
    update.reviewed = Set(encode(items)?);
    update.update(tenant.transaction()).await?;
    Ok(())
}

#[derive(Clone, FromQueryResult, Serialize)]
pub(crate) struct VisitChoice {
    portable_id: String,
    health_event_id: i64,
    occurred_on: NaiveDate,
    title: Option<String>,
    practice_name: Option<String>,
}

fn visit_query(
    tenant: &TenantTransaction,
    person: PersonId,
) -> sea_orm::Select<health_event_entry::Entity> {
    health_event_entry::Entity::find()
        .filter(health_event_entry::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(health_event_entry::Column::PersonId.eq(person.get()))
        .filter(
            health_event_entry::Column::EntryKind
                .eq(crate::views::health_events::HealthEventEntryKind::CareContact.to_db()),
        )
        .filter(health_event_entry::Column::ContactKind.is_in([
            "gp_visit",
            "clinic_visit",
            "hospital",
            "urgent_care",
        ]))
}

pub(crate) async fn visits(
    tenant: &TenantTransaction,
    person: PersonId,
    selected: Option<&str>,
) -> Result<Vec<VisitChoice>, OperationError> {
    let query = visit_query(tenant, person);
    let mut visits = visit_choices(
        query
            .clone()
            .order_by_desc(health_event_entry::Column::OccurredOn)
            .order_by_desc(health_event_entry::Column::Id)
            .limit(50),
    )
    .all(tenant.transaction())
    .await?;
    if let Some(selected) = selected
        && !visits.iter().any(|visit| visit.portable_id == selected)
        && let Some(visit) =
            visit_choices(query.filter(health_event_entry::Column::PortableId.eq(selected)))
                .one(tenant.transaction())
                .await?
    {
        visits.push(visit);
    }
    Ok(visits)
}

fn visit_choices(
    query: sea_orm::Select<health_event_entry::Entity>,
) -> sea_orm::Selector<sea_orm::SelectModel<VisitChoice>> {
    query
        .select_only()
        .column(health_event_entry::Column::PortableId)
        .column(health_event_entry::Column::HealthEventId)
        .column(health_event_entry::Column::OccurredOn)
        .column(health_event_entry::Column::Title)
        .column(health_event_entry::Column::PracticeName)
        .into_model::<VisitChoice>()
}
