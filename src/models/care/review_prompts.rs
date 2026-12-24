use loco_rs::model::TenantQueryExt;
pub(crate) mod edit;
pub(crate) mod evidence;
pub(crate) mod page;
pub mod refresh;

use crate::models::{
    access::{self, TenantTransaction},
    care::{doses, sync},
    entities::{medication, person, person_medication, review_evidence, review_prompt, schedule},
    errors::OperationError,
};
use crate::views::review_prompts::{
    ReviewCollection, ReviewCounts, ReviewDetail, ReviewMeta, ReviewPrompt,
};
use chrono::{NaiveDate, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, ConnectionTrait, DatabaseTransaction, DbBackend,
    EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Set, Statement,
};
use serde_json::json;
use std::collections::{HashMap, HashSet};

fn display_name(record: &medication::Model) -> String {
    record
        .friendly_name
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .or(record.name.as_deref())
        .unwrap_or("")
        .to_owned()
}

pub(crate) fn value(record: &review_prompt::Model) -> ReviewPrompt {
    ReviewPrompt {
        id: record.id.to_string(),
        person_id: record.person_id.to_string(),
        primary_medication_id: record.primary_medication_id.to_string(),
        interacting_medication_id: record.interacting_medication_id.to_string(),
        evidence_record_id: record.evidence_record_id.to_string(),
        primary_medication_name: record.primary_medication_name.clone(),
        interacting_medication_name: record.interacting_medication_name.clone(),
        evidence_source_name: record.evidence_source_name.clone(),
        evidence_source_url: record.evidence_source_url.clone(),
        evidence_source_version: record.evidence_source_version.clone(),
        matched_term: record.matched_term.clone(),
        match_type: record.match_type.clone(),
        source_instruction: record.source_instruction.clone(),
        match_reason: record.match_reason.clone(),
        evidence_text: record.evidence_text.clone(),
        etag: sync::review_prompts::tag(record),
        evidence_source_checked_on: record.evidence_source_checked_on,
        evidence_source_effective_on: record.evidence_source_effective_on,
        risk_level: record.risk_level.clone(),
        match_confidence: record.match_confidence.clone(),
        status: record.status.clone(),
        practitioner_name: record.practitioner_name.clone(),
        practitioner_role: record.practitioner_role.clone(),
        review_note: record.review_note.clone(),
        reviewed_on: record.reviewed_on,
        reviewed_by_membership_id: record.reviewed_by_membership_id.map(|id| id.to_string()),
        updated_at: record.updated_at.and_utc().to_rfc3339(),
    }
}

#[derive(serde::Deserialize, Default)]
pub struct ListQuery {
    pub page: Option<String>,
    pub per_page: Option<String>,
    pub review_status: Option<String>,
    pub priority: Option<String>,
    pub show_hidden: Option<String>,
    pub updated: Option<String>,
}

pub struct Filters {
    page: u64,
    size: u64,
    review_status: String,
    priority: String,
    show_hidden: bool,
}

impl Filters {
    pub fn parse(query: ListQuery) -> Option<Self> {
        let page = query
            .page
            .map_or(Some(1), |value| value.parse::<u64>().ok())?;
        let size = query
            .per_page
            .map_or(Some(20), |value| value.parse::<u64>().ok())?;
        let review_status = query
            .review_status
            .unwrap_or_else(|| "needs_review".to_owned());
        let priority = query.priority.unwrap_or_else(|| "all".to_owned());
        let show_hidden = query.show_hidden.unwrap_or_else(|| "0".to_owned());
        if page == 0
            || size == 0
            || size > 100
            || page
                .checked_sub(1)
                .and_then(|page| page.checked_mul(size))
                .is_none_or(|offset| offset > i64::MAX as u64)
            || !matches!(review_status.as_str(), "needs_review" | "reviewed" | "all")
            || !matches!(
                priority.as_str(),
                "all" | "discuss_soon" | "ask_when_convenient" | "low_confidence"
            )
            || !matches!(show_hidden.as_str(), "0" | "1")
        {
            return None;
        }
        Some(Self {
            page,
            size,
            review_status,
            priority,
            show_hidden: show_hidden == "1",
        })
    }
}

fn today_in_app_zone(settings: Option<&serde_json::Value>) -> NaiveDate {
    Utc::now()
        .with_timezone(&doses::app_zone(settings))
        .date_naive()
}

pub(crate) async fn index(
    tenant: &TenantTransaction,
    query: Option<ListQuery>,
) -> Result<ReviewCollection, OperationError> {
    Ok(index_records(tenant, query).await?.0)
}

async fn index_records(
    tenant: &TenantTransaction,
    query: Option<ListQuery>,
) -> Result<
    (
        ReviewCollection,
        Vec<review_prompt::Model>,
        Vec<person::Model>,
    ),
    OperationError,
> {
    access::recheck(tenant).await?;
    let context = sync::review_prompts::AuthContext { tenant };
    if !sync::review_prompts::actor_adult(tenant.transaction(), &context).await? {
        return Err(OperationError::Forbidden);
    }
    let Some(filters) = query.and_then(Filters::parse) else {
        return Err(OperationError::Validation {
            details: json!({"error":"Review filters are invalid"}),
        });
    };
    sync::lock(tenant).await?;
    if !sync::review_prompts::actor_adult(tenant.transaction(), &context).await? {
        return Err(OperationError::Forbidden);
    }
    let people = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.in_subquery(access::participating_people(tenant.membership())))
        .all(tenant.transaction())
        .await?;
    let ids: Vec<i64> = people.iter().map(|row| row.id).collect();
    refresh_many(tenant, &ids, today_in_app_zone(tenant.settings())).await?;
    let mut query = review_prompt::Entity::find()
        .filter(review_prompt::Column::HouseholdId.eq(tenant.scope().household_id))
        .filter(
            review_prompt::Column::PersonId
                .in_subquery(access::participating_people(tenant.membership())),
        );
    let counts = query
        .clone()
        .select_only()
        .column(review_prompt::Column::Status)
        .column_as(review_prompt::Column::Id.count(), "total")
        .group_by(review_prompt::Column::Status)
        .into_tuple::<(String, i64)>()
        .all(tenant.transaction())
        .await?;
    let mut hidden_count = 0;
    let mut review_counts = ReviewCounts {
        needs_review: 0,
        reviewed: 0,
        all: 0,
    };
    for (status, count) in counts {
        let count = u64::try_from(count).map_err(|_| OperationError::Unavailable)?;
        match status.as_str() {
            "hidden_low_signal" => {
                hidden_count = count;
                if !filters.show_hidden {
                    continue;
                }
                review_counts.needs_review += count;
            }
            "needs_review" => review_counts.needs_review += count,
            _ => review_counts.reviewed += count,
        }
        review_counts.all += count;
    }
    if !filters.show_hidden {
        query = query.filter(review_prompt::Column::Status.ne("hidden_low_signal"));
    }
    query = match filters.review_status.as_str() {
        "needs_review" if filters.show_hidden => {
            query.filter(review_prompt::Column::Status.is_in(["needs_review", "hidden_low_signal"]))
        }
        "needs_review" => query.filter(review_prompt::Column::Status.eq("needs_review")),
        "reviewed" => query
            .filter(review_prompt::Column::Status.is_not_in(["needs_review", "hidden_low_signal"])),
        _ => query,
    };
    query = match filters.priority.as_str() {
        "discuss_soon" => query.filter(review_prompt::Column::RiskLevel.eq("high")),
        "ask_when_convenient" => query.filter(review_prompt::Column::RiskLevel.eq("moderate")),
        "low_confidence" => query.filter(
            Condition::any()
                .add(review_prompt::Column::RiskLevel.is_in(["low", "unknown"]))
                .add(review_prompt::Column::MatchConfidence.is_in(["low", "unknown"])),
        ),
        _ => query,
    };
    let total = if filters.priority == "all" {
        match filters.review_status.as_str() {
            "needs_review" => review_counts.needs_review,
            "reviewed" => review_counts.reviewed,
            _ => review_counts.all,
        }
    } else {
        query.clone().count(tenant.transaction()).await?
    };
    let rows = query
        .order_by_asc(review_prompt::Column::PersonId)
        .order_by_asc(review_prompt::Column::CreatedAt)
        .order_by_asc(review_prompt::Column::Id)
        .offset((filters.page - 1) * filters.size)
        .limit(filters.size)
        .all(tenant.transaction())
        .await?;
    Ok((
        ReviewCollection {
            data: rows.iter().map(value).collect(),
            meta: ReviewMeta {
                page: filters.page,
                per_page: filters.size,
                total_count: total,
                hidden_count,
                review_counts,
                active_status: filters.review_status,
                active_priority: filters.priority,
                show_hidden: filters.show_hidden,
            },
        },
        rows,
        people,
    ))
}

pub(crate) async fn show(
    tenant: &TenantTransaction,
    id: &str,
) -> Result<(ReviewDetail, String), OperationError> {
    let (body, record) = show_record(tenant, id).await?;
    Ok((body, sync::review_prompts::tag(&record)))
}

async fn show_record(
    tenant: &TenantTransaction,
    id: &str,
) -> Result<(ReviewDetail, review_prompt::Model), OperationError> {
    access::recheck(tenant).await?;
    let context = sync::review_prompts::AuthContext { tenant };
    if !sync::review_prompts::actor_adult(tenant.transaction(), &context).await? {
        return Err(OperationError::Forbidden);
    }
    sync::lock(tenant).await?;
    if !sync::review_prompts::actor_adult(tenant.transaction(), &context).await? {
        return Err(OperationError::Forbidden);
    }
    let Some(record) =
        sync::review_prompts::visible_prompt(tenant.transaction(), &context, id).await?
    else {
        return Err(OperationError::NotFound);
    };
    refresh(
        tenant,
        record.person_id,
        today_in_app_zone(tenant.settings()),
    )
    .await?;
    let record = sync::review_prompts::visible_prompt(tenant.transaction(), &context, id)
        .await?
        .ok_or(OperationError::NotFound)?;
    let history = edit::history(tenant, &record).await?;
    Ok((
        ReviewDetail {
            data: value(&record),
            history,
        },
        record,
    ))
}

pub async fn refresh(
    tenant: &TenantTransaction,
    person_id: i64,
    today: NaiveDate,
) -> Result<(), OperationError> {
    refresh_many(tenant, &[person_id], today).await
}

pub async fn refresh_many(
    tenant: &TenantTransaction,
    person_ids: &[i64],
    today: NaiveDate,
) -> Result<(), OperationError> {
    if person_ids.is_empty() {
        return Ok(());
    }
    let db = tenant.transaction();
    let household_id = tenant.scope().household_id;
    reconcile_existing(tenant, person_ids).await?;
    let assignments = person_medication::Entity::find()
        .in_tenant(household_id)
        .filter(person_medication::Column::PersonId.is_in(person_ids.to_vec()))
        .filter(person_medication::Column::Active.eq(true))
        .filter(person_medication::Column::RetiredAt.is_null())
        .all(db)
        .await?;
    let schedules = schedule::Entity::find()
        .in_tenant(household_id)
        .filter(schedule::Column::PersonId.is_in(person_ids.to_vec()))
        .filter(schedule::Column::Active.eq(true))
        .filter(schedule::Column::RetiredAt.is_null())
        .filter(schedule::Column::StartDate.lte(today))
        .filter(super::treatments::end_on_or_after(today))
        .all(db)
        .await?;
    let all_medication_ids: Vec<i64> = assignments
        .iter()
        .map(|row| row.medication_id)
        .chain(schedules.iter().map(|row| row.medication_id))
        .collect();
    let mut all_medication_ids = all_medication_ids;
    all_medication_ids.sort_unstable();
    all_medication_ids.dedup();
    if all_medication_ids.len() < 2 {
        return Ok(());
    }
    let medications: HashMap<i64, medication::Model> = medication::Entity::find()
        .in_tenant(household_id)
        .filter(medication::Column::Id.is_in(all_medication_ids))
        .all(db)
        .await?
        .into_iter()
        .map(|row| (row.id, row))
        .collect();
    let evidence = review_evidence::Entity::find()
        .filter(review_evidence::Column::MatchStatus.is_in(["unreviewed", "reviewed_pair"]))
        .order_by_asc(review_evidence::Column::Id)
        .all(db)
        .await?;
    let mut existing: HashSet<(i64, i64, i64, i64)> = review_prompt::Entity::find()
        .in_tenant(household_id)
        .filter(review_prompt::Column::PersonId.is_in(person_ids.to_vec()))
        .all(db)
        .await?
        .into_iter()
        .map(|row| {
            (
                row.person_id,
                row.primary_medication_id,
                row.interacting_medication_id,
                row.evidence_record_id,
            )
        })
        .collect();
    for &person_id in person_ids {
        let mut medication_ids: Vec<i64> = assignments
            .iter()
            .filter(|row| row.person_id == person_id)
            .map(|row| row.medication_id)
            .chain(
                schedules
                    .iter()
                    .filter(|row| row.person_id == person_id)
                    .map(|row| row.medication_id),
            )
            .collect();
        medication_ids.sort_unstable();
        medication_ids.dedup();
        for (first_index, first_id) in medication_ids.iter().enumerate() {
            for second_id in medication_ids.iter().skip(first_index + 1) {
                let (Some(first), Some(second)) =
                    (medications.get(first_id), medications.get(second_id))
                else {
                    continue;
                };
                let first_name = display_name(first);
                let second_name = display_name(second);
                for matched in evidence::matches(&first_name, &second_name, &evidence) {
                    let (primary, interacting, primary_name, interacting_name) =
                        if matched.primary_is_first {
                            (first, second, &first_name, &second_name)
                        } else {
                            (second, first, &second_name, &first_name)
                        };
                    if !existing.insert((
                        person_id,
                        primary.id,
                        interacting.id,
                        matched.evidence.id,
                    )) {
                        continue;
                    }
                    let now = Utc::now().naive_utc();
                    let created = review_prompt::ActiveModel {
                        household_id: Set(household_id),
                        person_id: Set(person_id),
                        primary_medication_id: Set(primary.id),
                        interacting_medication_id: Set(interacting.id),
                        evidence_record_id: Set(matched.evidence.id),
                        primary_medication_name: Set(primary_name.clone()),
                        interacting_medication_name: Set(interacting_name.clone()),
                        evidence_source_name: Set(matched.evidence.source_name.clone()),
                        evidence_source_url: Set(matched.evidence.source_url.clone()),
                        evidence_source_checked_on: Set(matched.evidence.retrieved_on),
                        evidence_source_effective_on: Set(matched
                            .evidence
                            .source_effective_on
                            .unwrap_or(matched.evidence.retrieved_on)),
                        evidence_source_version: Set(matched
                            .evidence
                            .source_version
                            .clone()
                            .unwrap_or_else(|| "unknown".to_owned())),
                        evidence_text: Set(matched.excerpt),
                        matched_term: Set(matched.matched_term),
                        match_type: Set(matched.match_type.to_owned()),
                        source_instruction: Set(matched.instruction.to_owned()),
                        match_reason: Set(matched.reason),
                        risk_level: Set(matched.risk.clone()),
                        match_confidence: Set(matched.confidence.clone()),
                        status: Set(if matched.risk == "low" || matched.confidence == "low" {
                            "hidden_low_signal"
                        } else {
                            "needs_review"
                        }
                        .to_owned()),
                        created_at: Set(now),
                        updated_at: Set(now),
                        ..Default::default()
                    }
                    .insert(db)
                    .await?;
                    db.execute_raw(Statement::from_sql_and_values(
                        DbBackend::Postgres,
                        "UPDATE medication_review_prompts p SET evidence_source_fingerprint=md5(jsonb_build_array(e.source_name,e.source_url,e.source_version,e.source_effective_on,e.evidence_text,e.risk_level,e.match_confidence)::text) FROM medication_review_evidence_records e WHERE p.id=$1 AND e.id=p.evidence_record_id",
                        [created.id.into()],
                    )).await?;
                }
            }
        }
    }
    Ok(())
}

async fn reconcile_existing(
    tenant: &TenantTransaction,
    person_ids: &[i64],
) -> Result<(), OperationError> {
    reconcile(
        tenant.transaction(),
        tenant.scope().household_id,
        Some(person_ids),
    )
    .await
}

pub(crate) async fn reconcile_person(
    tenant: &TenantTransaction,
    person_id: i64,
) -> Result<(), OperationError> {
    reconcile_existing(tenant, &[person_id]).await
}

pub(crate) async fn reconcile_household(
    db: &DatabaseTransaction,
    household_id: i64,
) -> Result<(), OperationError> {
    reconcile(db, household_id, None).await
}

async fn reconcile(
    db: &DatabaseTransaction,
    household_id: i64,
    person_ids: Option<&[i64]>,
) -> Result<(), OperationError> {
    let person_filter = person_ids.map_or_else(String::new, |ids| {
        let ids = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        format!("AND p.person_id IN ({ids})")
    });
    let changed = format!(
        "SELECT p.id,p.evidence_source_fingerprint IS DISTINCT FROM
             md5(jsonb_build_array(e.source_name,e.source_url,e.source_version,
                 e.source_effective_on,e.evidence_text,e.risk_level,e.match_confidence)::text)
             AS source_changed FROM medication_review_prompts p
         JOIN medication_review_evidence_records e ON e.id=p.evidence_record_id
         WHERE p.household_id=$1 {person_filter} AND p.evidence_source_fingerprint IS NOT NULL
         FOR UPDATE OF p"
    );
    let rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            changed,
            [household_id.into()],
        ))
        .await?;
    let mut source_changes = HashMap::new();
    for row in rows {
        source_changes.insert(
            row.try_get::<i64>("", "id")?,
            row.try_get::<bool>("", "source_changed")?,
        );
    }
    if !source_changes.is_empty() {
        let prompts = review_prompt::Entity::find()
            .in_tenant(household_id)
            .filter(review_prompt::Column::Id.is_in(source_changes.keys().copied()))
            .all(db)
            .await?;
        let medication_ids: HashSet<i64> = prompts
            .iter()
            .flat_map(|prompt| {
                [
                    prompt.primary_medication_id,
                    prompt.interacting_medication_id,
                ]
            })
            .collect();
        let medications: HashMap<i64, medication::Model> = medication::Entity::find()
            .in_tenant(household_id)
            .filter(medication::Column::Id.is_in(medication_ids))
            .all(db)
            .await?
            .into_iter()
            .map(|row| (row.id, row))
            .collect();
        let evidence_rows = review_evidence::Entity::find()
            .order_by_asc(review_evidence::Column::Id)
            .all(db)
            .await?;
        let evidence: Vec<_> = evidence_rows
            .iter()
            .filter(|row| matches!(row.match_status.as_str(), "unreviewed" | "reviewed_pair"))
            .cloned()
            .collect();
        let sql = format!(
        "WITH changed AS (
            SELECT p.id,p.household_id,
                (to_jsonb(p) - 'household_id' - 'created_at' - 'evidence_source_fingerprint') ||
                jsonb_build_object(
                    'id',p.id::text,
                    'person_id',p.person_id::text,
                    'primary_medication_id',p.primary_medication_id::text,
                    'interacting_medication_id',p.interacting_medication_id::text,
                    'evidence_record_id',p.evidence_record_id::text,
                    'reviewed_by_membership_id',p.reviewed_by_membership_id::text,
                    'updated_at',to_char(p.updated_at,'YYYY-MM-DD') || 'T' || to_char(p.updated_at,'HH24:MI:SS.US') || '+00:00',
                    'etag',chr(34) || encode(public.digest(
                        'MedicationReviewPrompt:' || p.id::text || ':' ||
                        floor(extract(epoch from p.updated_at))::bigint::text || '.' ||
                        to_char(p.updated_at,'US'),'sha256'),'hex') || chr(34)
                ) AS snapshot
            FROM medication_review_prompts p
            JOIN medication_review_evidence_records e ON e.id=p.evidence_record_id
            WHERE p.household_id=$1 AND p.id=$2 {person_filter} AND p.evidence_source_fingerprint IS NOT NULL
            FOR UPDATE OF p
        ), archived AS (
            INSERT INTO medication_review_histories (household_id,prompt_id,event_type,snapshot)
            SELECT household_id,id,'evidence',snapshot FROM changed RETURNING prompt_id
        ), audited AS (
            INSERT INTO security_audit_events (household_id,event_type,request_id,audit_context,metadata,created_at,updated_at)
            SELECT household_id,'medication_review_prompt.evidence_refreshed','medication-review-refresh',
                '{{}}'::jsonb,jsonb_build_object('prompt_id',id),
                timezone('UTC',clock_timestamp()),timezone('UTC',clock_timestamp()) FROM changed
            RETURNING id
        ) UPDATE medication_review_prompts p SET
            evidence_source_name=e.source_name,evidence_source_url=e.source_url,
            evidence_source_version=COALESCE(e.source_version,'unknown'),
            evidence_source_effective_on=COALESCE(e.source_effective_on,e.retrieved_on),
            evidence_text=$3,evidence_source_checked_on=e.retrieved_on,
            evidence_source_fingerprint=md5(jsonb_build_array(e.source_name,e.source_url,
                e.source_version,e.source_effective_on,e.evidence_text,e.risk_level,e.match_confidence)::text),
            matched_term=$4,match_type=$5,source_instruction=$6,match_reason=$7,
            risk_level=$8,match_confidence=$9,status=$10,
            practitioner_name=NULL,practitioner_role=NULL,reviewed_on=NULL,
            review_note=NULL,reviewed_by_membership_id=NULL,
            updated_at=timezone('UTC',clock_timestamp())
        FROM medication_review_evidence_records e,archived a
        WHERE p.id=a.prompt_id AND e.id=p.evidence_record_id"
        );
        for prompt in prompts {
            let matched = medications
                .get(&prompt.primary_medication_id)
                .zip(medications.get(&prompt.interacting_medication_id))
                .and_then(|(first, second)| {
                    evidence::matches(&display_name(first), &display_name(second), &evidence)
                        .into_iter()
                        .find(|candidate| {
                            candidate.evidence.id == prompt.evidence_record_id
                                && candidate.primary_is_first
                        })
                });
            let supported = matched.is_some();
            let (text, term, match_type, instruction, reason, risk, confidence, status) =
                if let Some(matched) = matched {
                    let status = if matched.risk == "low" || matched.confidence == "low" {
                        "hidden_low_signal"
                    } else {
                        "needs_review"
                    };
                    (
                        matched.excerpt,
                        matched.matched_term,
                        matched.match_type.to_owned(),
                        matched.instruction.to_owned(),
                        matched.reason,
                        matched.risk,
                        matched.confidence,
                        status.to_owned(),
                    )
                } else {
                    let text = evidence_rows
                        .iter()
                        .find(|row| row.id == prompt.evidence_record_id)
                        .map(|row| row.evidence_text.clone())
                        .unwrap_or_else(|| prompt.evidence_text.clone());
                    (
                        text,
                        "No current match".to_owned(),
                        "unsupported".to_owned(),
                        "unclassified".to_owned(),
                        "Updated evidence no longer identifies this medicine pair.".to_owned(),
                        "unknown".to_owned(),
                        "low".to_owned(),
                        "hidden_low_signal".to_owned(),
                    )
                };
            let equivalent = prompt.evidence_text == text
                && prompt.matched_term == term
                && prompt.match_type == match_type
                && prompt.source_instruction == instruction
                && prompt.match_reason == reason
                && prompt.risk_level == risk
                && prompt.match_confidence == confidence
                && (supported || prompt.status == "hidden_low_signal");
            if !source_changes[&prompt.id] && equivalent {
                continue;
            }
            db.execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                sql.clone(),
                [
                    household_id.into(),
                    prompt.id.into(),
                    text.into(),
                    term.into(),
                    match_type.into(),
                    instruction.into(),
                    reason.into(),
                    risk.into(),
                    confidence.into(),
                    status.into(),
                ],
            ))
            .await?;
        }
    }
    let checked = format!(
        "UPDATE medication_review_prompts p SET evidence_source_checked_on=e.retrieved_on FROM medication_review_evidence_records e WHERE p.household_id=$1 {person_filter} AND e.id=p.evidence_record_id AND p.evidence_source_checked_on IS DISTINCT FROM e.retrieved_on"
    );
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        checked,
        [household_id.into()],
    ))
    .await?;
    Ok(())
}

#[cfg(test)]
mod response_tests {
    use super::*;

    #[test]
    fn review_prompt_projection_keeps_string_ids_dates_and_nulls() -> Result<(), serde_json::Error>
    {
        let date = NaiveDate::from_ymd_opt(2026, 11, 16).unwrap();
        let timestamp = date.and_hms_opt(0, 0, 0).unwrap();
        let row = review_prompt::Model {
            household_id: 6,
            created_at: timestamp,
            id: 1,
            person_id: 2,
            primary_medication_id: 3,
            interacting_medication_id: 4,
            evidence_record_id: 5,
            primary_medication_name: "primary_medication_name".into(),
            interacting_medication_name: "interacting_medication_name".into(),
            evidence_source_name: "evidence_source_name".into(),
            evidence_source_url: "evidence_source_url".into(),
            evidence_source_version: "evidence_source_version".into(),
            matched_term: "matched_term".into(),
            match_type: "match_type".into(),
            source_instruction: "source_instruction".into(),
            match_reason: "match_reason".into(),
            evidence_text: "evidence_text".into(),
            evidence_source_checked_on: date,
            evidence_source_effective_on: date,
            risk_level: "risk_level".into(),
            match_confidence: "match_confidence".into(),
            status: "status".into(),
            practitioner_name: None,
            practitioner_role: None,
            review_note: None,
            reviewed_on: None,
            reviewed_by_membership_id: Some(42),
            updated_at: timestamp,
        };
        let response = value(&row);
        assert_eq!(response.id, "1");
        assert_eq!(response.reviewed_by_membership_id.as_deref(), Some("42"));
        let body = serde_json::to_value(response)?;
        assert_eq!(body["evidence_source_checked_on"], "2026-11-16");
        assert_eq!(body["etag"], sync::review_prompts::tag(&row));
        assert!(body["reviewed_on"].is_null());
        Ok(())
    }
}
