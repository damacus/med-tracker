use chrono::{NaiveDate, Utc};
use sea_orm::sea_query::{Expr, Func, Query};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseTransaction, EntityTrait, IntoActiveModel, QueryFilter,
    QueryOrder, QuerySelect, Set, entity::prelude::*,
};
use serde::{Deserialize, Serialize};

use crate::models::{
    entities::account,
    errors::OperationError,
    identity::resource::HistoryActor,
    ids::PersonId,
    profile::{care_history, validation},
};

pub(crate) mod browser;
mod persistence;
use persistence::{entry, referral};

#[derive(
    Clone,
    Copy,
    Debug,
    DeriveActiveEnum,
    EnumIter,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Deserialize,
    Serialize,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::None)",
    rename_all = "snake_case"
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    Discussed,
    Planned,
    Sent,
    Acknowledged,
    Booked,
    Attended,
    Closed,
}

const WAITING: [Status; 4] = [
    Status::Planned,
    Status::Sent,
    Status::Acknowledged,
    Status::Booked,
];

#[derive(Clone, Copy, Debug, DeriveActiveEnum, EnumIter, PartialEq, Eq, Serialize)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::None)",
    rename_all = "snake_case"
)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Initial,
    Current,
    Historical,
    Correction,
}

#[derive(Clone, Copy, Debug, DeriveActiveEnum, EnumIter, PartialEq, Eq, Deserialize, Serialize)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::None)",
    rename_all = "snake_case"
)]
#[serde(rename_all = "snake_case")]
enum ClosureReason {
    Completed,
    DeclinedByProvider,
    WithdrawnByPatient,
    NoLongerRequired,
    Other,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum UpdateKind {
    Current,
    Historical,
    Correction,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Section {
    Waiting,
    History,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListQuery {
    pub(crate) section: Option<Section>,
    pub(crate) after: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateInput {
    title: String,
    evidence: EvidenceInput,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UpdateInput {
    kind: UpdateKind,
    evidence: EvidenceInput,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EvidenceInput {
    status: Status,
    source: String,
    event_date: Option<String>,
    factual_update: Option<String>,
    private_notes: Option<String>,
    expected_window: Option<String>,
    closure_reason: Option<ClosureReason>,
    closure_wording: Option<String>,
}

struct EvidenceDate(String);

impl EvidenceDate {
    fn parse(value: String) -> Result<Self, OperationError> {
        let valid = match value.len() {
            7 => value.split_once('-').is_some_and(|(year, month)| {
                year.len() == 4
                    && year.bytes().all(|digit| digit.is_ascii_digit())
                    && year != "0000"
                    && ("01"..="12").contains(&month)
                    && month.len() == 2
                    && month.bytes().all(|digit| digit.is_ascii_digit())
            }),
            10 => {
                !value.starts_with("0000")
                    && NaiveDate::parse_from_str(&value, "%Y-%m-%d")
                        .is_ok_and(|date| date.format("%Y-%m-%d").to_string() == value)
            }
            _ => false,
        };
        if !valid {
            return Err(validation(
                "event_date",
                "must be a calendar month or full date",
            ));
        }
        Ok(Self(value))
    }
}

struct Evidence {
    status: Status,
    source: String,
    event_date: Option<EvidenceDate>,
    factual_update: Option<String>,
    private_notes: Option<String>,
    expected_window: Option<String>,
    closure_reason: Option<ClosureReason>,
    closure_wording: Option<String>,
}

impl TryFrom<EvidenceInput> for Evidence {
    type Error = OperationError;

    fn try_from(input: EvidenceInput) -> Result<Self, Self::Error> {
        let closure_wording = optional_text(input.closure_wording, "closure_wording", 4000)?;
        if input.status != Status::Closed
            && (input.closure_reason.is_some() || closure_wording.is_some())
        {
            return Err(validation("closure_reason", "requires a closed referral"));
        }
        Ok(Self {
            status: input.status,
            source: required_text(input.source, "source")?,
            event_date: input.event_date.map(EvidenceDate::parse).transpose()?,
            factual_update: optional_text(input.factual_update, "factual_update", 4000)?,
            private_notes: optional_text(input.private_notes, "private_notes", 4000)?,
            expected_window: optional_text(input.expected_window, "expected_window", 250)?,
            closure_reason: input.closure_reason,
            closure_wording,
        })
    }
}

fn required_text(value: String, field: &str) -> Result<String, OperationError> {
    optional_text(Some(value), field, 250)?.ok_or_else(|| validation(field, "is required"))
}

fn optional_text(
    value: Option<String>,
    field: &str,
    max: usize,
) -> Result<Option<String>, OperationError> {
    let value = value.filter(|text| !text.trim().is_empty());
    if value
        .as_ref()
        .is_some_and(|text| text.contains('\0') || text.chars().count() > max)
    {
        return Err(validation(field, "contains invalid or excess text"));
    }
    Ok(value)
}

#[derive(Serialize)]
struct Summary {
    id: Uuid,
    title: String,
    status: Status,
}

impl From<referral::Model> for Summary {
    fn from(model: referral::Model) -> Self {
        Self {
            id: model.id,
            title: model.title,
            status: model.status,
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Detail {
    #[serde(flatten)]
    referral: Summary,
    evidence: Vec<EvidenceView>,
}

impl Detail {
    pub(crate) fn id(&self) -> Uuid {
        self.referral.id
    }
}

#[derive(Serialize)]
struct Recorder {
    name: Option<String>,
}

#[derive(Serialize)]
struct EvidenceView {
    id: Uuid,
    kind: Kind,
    status: Status,
    source: String,
    event_date: Option<String>,
    factual_update: Option<String>,
    private_notes: Option<String>,
    expected_window: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    closure_reason: Option<ClosureReason>,
    closure_wording: Option<String>,
    recorded_at: DateTimeUtc,
    recorded_by: Recorder,
}

impl From<entry::Model> for EvidenceView {
    fn from(model: entry::Model) -> Self {
        Self {
            id: model.id,
            kind: model.kind,
            status: model.status,
            source: model.source,
            event_date: model.event_date,
            factual_update: model.factual_update,
            private_notes: model.private_notes,
            expected_window: model.expected_window,
            closure_reason: model.closure_reason,
            closure_wording: model.closure_wording,
            recorded_at: model.recorded_at,
            recorded_by: Recorder {
                name: model.recorded_by_name,
            },
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Collection {
    data: Vec<Summary>,
    meta: Page,
}

#[derive(Serialize)]
struct Page {
    next_cursor: Option<Uuid>,
}

pub(crate) struct Access<'a> {
    actor: &'a HistoryActor,
    recorder: account::Model,
    subject: PersonId,
}

fn unavailable_subject(error: OperationError) -> OperationError {
    match error {
        OperationError::Forbidden => OperationError::NotFound,
        error => error,
    }
}

impl<'a> Access<'a> {
    pub(crate) async fn begin(
        db: &DatabaseTransaction,
        actor: &'a HistoryActor,
        requested: Option<PersonId>,
    ) -> Result<Self, OperationError> {
        let recorder = account::Entity::find_by_id(actor.account_id().get())
            .one(db)
            .await?
            .ok_or(OperationError::Unauthenticated)?;
        let subject = requested.unwrap_or_else(|| PersonId::from_database(recorder.person_id));
        let access = Self {
            actor,
            recorder,
            subject,
        };
        access.recheck(db).await?;
        let setting = Query::select()
            .expr(Func::cust("pg_catalog.set_config").args([
                Expr::val("med_tracker.referral_subject_access"),
                Expr::val("true"),
                Expr::val(true),
            ]))
            .to_owned();
        db.execute_raw(db.get_database_backend().build(&setting))
            .await?;
        Ok(access)
    }

    pub(crate) fn recorder_person(&self) -> PersonId {
        PersonId::from_database(self.recorder.person_id)
    }

    pub(crate) async fn recheck(&self, db: &DatabaseTransaction) -> Result<(), OperationError> {
        care_history::authorize_subject(db, self.actor, self.subject)
            .await
            .map_err(unavailable_subject)
    }

    pub(crate) async fn name(&self, db: &DatabaseTransaction) -> Result<String, OperationError> {
        care_history::subject_name(db, self.actor, self.subject)
            .await
            .map_err(unavailable_subject)
    }
}

pub(in crate::models::care) async fn waiting_tile(
    db: &DatabaseTransaction,
    subject: PersonId,
) -> Result<(i64, Vec<String>), OperationError> {
    use sea_orm::QueryTrait;
    let rows = referral::Entity::find()
        .filter(referral::Column::PersonId.eq(subject.get()))
        .filter(referral::Column::Status.is_in(WAITING));
    let count = rows
        .clone()
        .select_only()
        .expr(referral::Column::Id.count())
        .into_query();
    let titles = rows
        .select_only()
        .column(referral::Column::Title)
        .expr_as(
            Expr::SubQuery(None, Box::new(count.into())),
            "waiting_count",
        )
        .order_by_asc(referral::Column::Id)
        .limit(3)
        .into_tuple::<(String, i64)>()
        .all(db)
        .await?;
    let total = titles.first().map_or(0, |row| row.1);
    Ok((total, titles.into_iter().map(|row| row.0).collect()))
}

pub(crate) async fn list(
    db: &DatabaseTransaction,
    access: &Access<'_>,
    query: ListQuery,
) -> Result<Collection, OperationError> {
    const PAGE: usize = 25;
    let mut rows =
        referral::Entity::find().filter(referral::Column::PersonId.eq(access.subject.get()));
    rows = match query.section {
        Some(Section::Waiting) => rows.filter(referral::Column::Status.is_in(WAITING)),
        Some(Section::History) => rows.filter(referral::Column::Status.is_not_in(WAITING)),
        None => rows,
    };
    if let Some(after) = query.after {
        rows = rows.filter(referral::Column::Id.gt(after));
    }
    let mut rows = rows
        .order_by_asc(referral::Column::Id)
        .limit(26)
        .all(db)
        .await?;
    let next_cursor = if rows.len() > PAGE {
        rows.pop();
        rows.last().map(|row| row.id)
    } else {
        None
    };
    Ok(Collection {
        data: rows.into_iter().map(Summary::from).collect(),
        meta: Page { next_cursor },
    })
}

pub(crate) async fn read(
    db: &DatabaseTransaction,
    access: &Access<'_>,
    id: Uuid,
) -> Result<Detail, OperationError> {
    let row = find(db, access, id, false).await?;
    detail(db, row).await
}

async fn find(
    db: &DatabaseTransaction,
    access: &Access<'_>,
    id: Uuid,
    lock: bool,
) -> Result<referral::Model, OperationError> {
    let query = referral::Entity::find_by_id(id)
        .filter(referral::Column::PersonId.eq(access.subject.get()));
    let row = if lock { query.lock_exclusive() } else { query }
        .one(db)
        .await?
        .ok_or(OperationError::NotFound)?;
    if lock {
        access.recheck(db).await?;
    }
    Ok(row)
}

async fn detail(db: &DatabaseTransaction, row: referral::Model) -> Result<Detail, OperationError> {
    let evidence = entry::Entity::find()
        .filter(entry::Column::ReferralId.eq(row.id))
        .order_by_asc(entry::Column::EventDate)
        .order_by_asc(entry::Column::RecordedAt)
        .order_by_asc(entry::Column::Id)
        .all(db)
        .await?
        .into_iter()
        .map(EvidenceView::from)
        .collect();
    Ok(Detail {
        referral: row.into(),
        evidence,
    })
}

pub(crate) async fn create(
    db: &DatabaseTransaction,
    access: &Access<'_>,
    input: CreateInput,
) -> Result<Detail, OperationError> {
    create_with_id(db, access, input, Uuid::new_v4()).await
}

async fn create_with_id(
    db: &DatabaseTransaction,
    access: &Access<'_>,
    input: CreateInput,
    id: Uuid,
) -> Result<Detail, OperationError> {
    let title = required_text(input.title, "title")?;
    let evidence = Evidence::try_from(input.evidence)?;
    let row = referral::ActiveModel {
        id: Set(id),
        person_id: Set(access.subject.get()),
        title: Set(title),
        status: Set(evidence.status),
    }
    .insert(db)
    .await?;
    let entry = record(db, &access.recorder, row.id, Kind::Initial, evidence).await?;
    Ok(Detail {
        referral: row.into(),
        evidence: vec![entry.into()],
    })
}

pub(crate) async fn update(
    db: &DatabaseTransaction,
    access: &Access<'_>,
    id: Uuid,
    input: UpdateInput,
    revision: Option<Uuid>,
) -> Result<Detail, OperationError> {
    let mut row = find(db, access, id, true).await?;
    if let Some(expected) = revision
        && detail(db, row.clone()).await?.revision() != expected
    {
        return Err(browser::stale());
    }
    let evidence = Evidence::try_from(input.evidence)?;
    let kind = match input.kind {
        UpdateKind::Historical if evidence.event_date.is_none() => {
            return Err(validation(
                "event_date",
                "is required for a historical update",
            ));
        }
        UpdateKind::Current if evidence.status < row.status => {
            return Err(validation(
                "status",
                "an earlier status requires a correction",
            ));
        }
        UpdateKind::Historical => Kind::Historical,
        UpdateKind::Current => Kind::Current,
        UpdateKind::Correction => Kind::Correction,
    };
    let status = evidence.status;
    record(db, &access.recorder, id, kind, evidence).await?;
    if kind != Kind::Historical && status != row.status {
        let mut active = row.into_active_model();
        active.status = Set(status);
        row = active.update(db).await?;
    }
    detail(db, row).await
}

async fn record(
    db: &DatabaseTransaction,
    actor: &account::Model,
    referral_id: Uuid,
    kind: Kind,
    evidence: Evidence,
) -> Result<entry::Model, OperationError> {
    Ok(entry::ActiveModel {
        id: Set(Uuid::new_v4()),
        referral_id: Set(referral_id),
        kind: Set(kind),
        status: Set(evidence.status),
        source: Set(evidence.source),
        event_date: Set(evidence.event_date.map(|date| date.0)),
        factual_update: Set(evidence.factual_update),
        private_notes: Set(evidence.private_notes),
        expected_window: Set(evidence.expected_window),
        closure_reason: Set(evidence.closure_reason),
        closure_wording: Set(evidence.closure_wording),
        recorded_at: Set(Utc::now()),
        recorded_by_account_id: Set(actor.id),
        recorded_by_name: Set(actor.name.clone()),
    }
    .insert(db)
    .await?)
}
