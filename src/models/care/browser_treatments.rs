use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    care::{
        dose_occurrences::SourceKey,
        people,
        treatment_command::{DoseCycle, ScheduleType},
        treatments::projection,
    },
    entities::{
        dosage, medication, pause_period, person, person_medication, schedule, shared_pause_closure,
    },
    errors::OperationError,
    ids::PersonId,
};
use chrono::{Datelike, NaiveDate};
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    ColumnTrait, Condition, EntityTrait, FromQueryResult, PaginatorTrait, QueryFilter, QueryOrder,
    QuerySelect, QueryTrait,
    sea_query::{Expr, JoinType},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

mod read;
pub(in crate::models::care) use read::{
    page_preview_schedule, preview_schedule, read_cards, stock_schedules,
};

#[derive(Clone, Copy, Ord, PartialOrd, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum CardKind {
    Assignments,
    Schedules,
}

struct CardSource {
    source: CardTreatment,
    kind: CardKind,
    assignment_position: i32,
    schedule_type: Option<ScheduleType>,
    frequency: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
}

struct CardTreatment {
    id: i64,
    medicine: CardMedicine,
    active: bool,
    paused: bool,
    can_manage: bool,
    can_record: bool,
    dose_amount: Option<String>,
    dose_unit: Option<String>,
    max_daily_doses: Option<i32>,
    min_hours_between_doses: Option<String>,
    dose_cycle: Option<DoseCycle>,
    notes: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct TreatmentCard {
    id: i64,
    medication_id: Option<i64>,
    source_kind: CardKind,
    #[serde(skip)]
    assignment_position: i32,
    active: bool,
    paused: bool,
    can_manage: bool,
    can_record: bool,
    notes: Option<String>,
    current_pause_period: Option<CardPause>,
    medication_name: String,
    stock_label: Option<String>,
    timing_summary: Option<String>,
    dose_label: String,
    limit_summary: Option<String>,
    date_range: Option<String>,
    pause_history: Vec<PauseHistoryEntry>,
}

#[derive(Serialize)]
struct CardPause {
    reason: String,
    note: Option<String>,
}

enum CardMedicine {
    Stock(i64),
    Prescription(String),
}

#[derive(FromQueryResult)]
struct Period {
    schedule_id: Option<i64>,
    person_medication_id: Option<i64>,
    reason: String,
    note: Option<String>,
    started_at: Option<chrono::NaiveDateTime>,
    ended_at: Option<chrono::NaiveDateTime>,
}

#[derive(Serialize)]
struct PauseHistoryEntry {
    reason: String,
    note: Option<String>,
    started_at: Option<String>,
    started_at_iso: Option<String>,
    ended_at: String,
    ended_at_iso: String,
}

struct CardLabels<'a> {
    browser: &'a Value,
    limits: &'a Value,
    months: &'a Value,
}

pub(crate) async fn person_cards(
    tenant: &TenantTransaction,
    person_id: i64,
    zone: chrono_tz::Tz,
    labels: &Value,
) -> Result<Vec<TreatmentCard>, OperationError> {
    access::require_person_access(tenant, person_id, PersonAccess::View).await?;
    let cards = read_cards(tenant, person_id).await?;
    let can_manage = access::can_access_person(tenant, person_id, PersonAccess::Manage).await?;
    access::recheck(tenant).await?;
    let person = access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.eq(person_id))
        .filter(cards.disclosure(tenant)?)
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::Forbidden)?;
    if !access::can_access_loaded_person(tenant, &person, PersonAccess::View).await? {
        return Err(OperationError::Forbidden);
    }
    let can_record =
        access::can_access_loaded_person(tenant, &person, PersonAccess::Record).await?;
    Ok(cards.render(can_manage, can_record, zone, labels))
}

async fn load_medicines(
    tenant: &TenantTransaction,
    medication_ids: impl Iterator<Item = i64>,
) -> Result<BTreeMap<i64, medication::Model>, OperationError> {
    Ok(access::medication_scope(tenant)
        .filter(medication::Column::Id.is_in(medication_ids))
        .all(tenant.transaction())
        .await?
        .into_iter()
        .map(|stock| (stock.id, stock))
        .collect())
}

pub(crate) fn dose_stock_disclosure(
    tenant: &TenantTransaction,
    original: &medication::Model,
    choices: &[medication::Model],
    subject: Option<i64>,
) -> Result<Expr, OperationError> {
    use sea_orm::sea_query::ExprTrait;
    let expected = |row: &medication::Model| {
        read::stock_identity(row)
            .add(medication::Column::UpdatedAt.eq(row.updated_at))
            .add(medication::Column::LocationId.eq(row.location_id))
            .add(match row.current_supply {
                Some(value) => medication::Column::CurrentSupply.eq(value),
                None => medication::Column::CurrentSupply.is_null(),
            })
    };
    let mut identities = Condition::any().add(expected(original));
    let mut count = 1;
    for row in choices {
        if row.id == original.id {
            if row != original {
                return Err(OperationError::Forbidden);
            }
        } else {
            identities = identities.add(expected(row));
            count += 1;
        }
    }
    let mut rows = access::medication_scope(tenant).filter(identities);
    if count > 1 && !access::can_manage_household(tenant) {
        let person_id = subject.ok_or(OperationError::Forbidden)?;
        let schedules = schedule::Entity::find()
            .in_tenant(tenant.scope().household_id)
            .filter(schedule::Column::PersonId.eq(person_id))
            .select_only()
            .column(schedule::Column::MedicationId)
            .into_query();
        let assignments = person_medication::Entity::find()
            .in_tenant(tenant.scope().household_id)
            .filter(person_medication::Column::PersonId.eq(person_id))
            .select_only()
            .column(person_medication::Column::MedicationId)
            .into_query();
        rows = rows.filter(
            medication::Column::Id
                .eq(original.id)
                .or(medication::Column::Id.in_subquery(schedules))
                .or(medication::Column::Id.in_subquery(assignments)),
        );
    }
    read::visible(rows, count)
}

async fn load_periods(
    tenant: &TenantTransaction,
    schedule_ids: Vec<i64>,
    assignment_ids: Vec<i64>,
) -> Result<Vec<Period>, OperationError> {
    if schedule_ids.is_empty() && assignment_ids.is_empty() {
        return Ok(Vec::new());
    }
    let has_schedules = !schedule_ids.is_empty();
    let mut periods = pause_period::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(
            Condition::any()
                .add(pause_period::Column::ScheduleId.is_in(schedule_ids))
                .add(pause_period::Column::PersonMedicationId.is_in(assignment_ids)),
        )
        .order_by_desc(pause_period::Column::CreatedAt)
        .order_by_desc(pause_period::Column::Id)
        .select_only()
        .columns([
            pause_period::Column::ScheduleId,
            pause_period::Column::PersonMedicationId,
            pause_period::Column::Reason,
            pause_period::Column::Note,
            pause_period::Column::StartedAt,
        ]);
    if has_schedules {
        use sea_orm::sea_query::ExprTrait;
        let linked = access::schedule_scope(tenant)
            .select_only()
            .column(schedule::Column::Id)
            .filter(
                Expr::col(schedule::Column::Id.as_column_ref())
                    .equals(pause_period::Column::ScheduleId.as_column_ref()),
            )
            .filter(
                Expr::col(schedule::Column::PersonScheduleId.as_column_ref())
                    .equals(pause_period::Column::CanonicalPersonScheduleId.as_column_ref()),
            )
            .into_query();
        QueryTrait::query(&mut periods)
            .join(
                JoinType::LeftJoin,
                shared_pause_closure::Entity,
                Condition::all()
                    .add(pause_period::Column::EndedAt.is_null())
                    .add(
                        Expr::col(pause_period::Column::PortableId.as_column_ref())
                            .equals(shared_pause_closure::Column::PauseInstanceId.as_column_ref()),
                    )
                    .add(
                        Expr::col(pause_period::Column::CanonicalPersonScheduleId.as_column_ref())
                            .equals(shared_pause_closure::Column::PersonScheduleId.as_column_ref()),
                    )
                    .add(Expr::exists(linked)),
            )
            .expr_as(
                Expr::col(pause_period::Column::EndedAt.as_column_ref()).if_null(Expr::col(
                    shared_pause_closure::Column::EndedAt.as_column_ref(),
                )),
                "ended_at",
            );
    } else {
        periods = periods.column(pause_period::Column::EndedAt);
    }
    Ok(periods
        .into_model::<Period>()
        .all(tenant.transaction())
        .await?)
}

fn build_cards(
    sources: impl Iterator<Item = CardSource>,
    medicines: BTreeMap<i64, medication::Model>,
    periods: Vec<Period>,
    zone: chrono_tz::Tz,
    labels: &Value,
) -> Vec<TreatmentCard> {
    let labels = CardLabels {
        browser: &labels["people"]["show"]["browser"],
        limits: &labels["medications"]["show"]["browser"],
        months: &labels["reports"]["medication_review"]["months"],
    };
    let stock_untracked = labels.browser["stock_untracked"]
        .as_str()
        .unwrap_or("Supply not tracked");
    let stock_remaining = labels.browser["stock_remaining"]
        .as_str()
        .unwrap_or("%{amount} in stock");
    let medications: HashMap<i64, (String, String)> = medicines
        .into_values()
        .map(|record| {
            let name = record
                .friendly_name
                .filter(|value| !value.is_empty())
                .or(record.name)
                .unwrap_or_else(|| "Medication".into());
            let supply = record.current_supply.map_or_else(
                || stock_untracked.to_owned(),
                |amount| {
                    let amount = amount.normalize().to_string();
                    let unit = record.dose_unit.as_deref().unwrap_or("units");
                    stock_remaining.replace("%{amount}", &amount_and_unit(&amount, unit))
                },
            );
            (record.id, (name, supply))
        })
        .collect();
    let mut pause_history: HashMap<SourceKey, Vec<PauseHistoryEntry>> = HashMap::new();
    let mut current = HashMap::new();
    for period in periods {
        let Some(source) = period
            .schedule_id
            .map(SourceKey::Schedule)
            .or_else(|| period.person_medication_id.map(SourceKey::Assignment))
        else {
            continue;
        };
        if let Some(ended_at) = period.ended_at {
            let display = |value: chrono::NaiveDateTime| {
                value
                    .and_utc()
                    .with_timezone(&zone)
                    .format("%d %b %Y")
                    .to_string()
            };
            pause_history
                .entry(source)
                .or_default()
                .push(PauseHistoryEntry {
                    reason: period.reason,
                    note: period.note,
                    started_at: period.started_at.map(display),
                    started_at_iso: period.started_at.map(|value| value.and_utc().to_rfc3339()),
                    ended_at: display(ended_at),
                    ended_at_iso: ended_at.and_utc().to_rfc3339(),
                });
        } else {
            current.entry(source).or_insert(CardPause {
                reason: period.reason,
                note: period.note,
            });
        }
    }
    let mut cards: Vec<_> = sources
        .filter_map(|card| {
            build_card(
                card,
                &medications,
                &mut current,
                &mut pause_history,
                &labels,
            )
        })
        .collect();
    cards.sort_unstable_by(|left, right| card_order(left).cmp(&card_order(right)));
    cards
}

fn card_order(card: &TreatmentCard) -> (bool, &str, CardKind, i32, i64) {
    (
        card.paused,
        &card.medication_name,
        card.source_kind,
        card.assignment_position,
        card.id,
    )
}

fn build_card(
    card: CardSource,
    medications: &HashMap<i64, (String, String)>,
    current: &mut HashMap<SourceKey, CardPause>,
    pause_history: &mut HashMap<SourceKey, Vec<PauseHistoryEntry>>,
    labels: &CardLabels<'_>,
) -> Option<TreatmentCard> {
    let source = card.source;
    let (medication_id, medication_name, stock_label) = match source.medicine {
        CardMedicine::Stock(id) => {
            let (name, supply) = medications.get(&id)?;
            (Some(id), name.clone(), Some(supply.clone()))
        }
        CardMedicine::Prescription(name) => (None, name, None),
    };
    let key = match card.kind {
        CardKind::Schedules => SourceKey::Schedule(source.id),
        CardKind::Assignments => SourceKey::Assignment(source.id),
    };
    Some(TreatmentCard {
        id: source.id,
        medication_id,
        source_kind: card.kind,
        assignment_position: card.assignment_position,
        active: source.active,
        paused: source.paused,
        can_manage: source.can_manage && medication_id.is_some(),
        can_record: source.can_record && medication_id.is_some(),
        dose_label: dose_label(source.dose_amount.as_deref(), source.dose_unit.as_deref()),
        limit_summary: limit_summary(
            source.max_daily_doses,
            source.min_hours_between_doses.as_deref(),
            source.dose_cycle,
            labels.limits,
        ),
        notes: source.notes,
        current_pause_period: current.remove(&key),
        medication_name,
        stock_label,
        timing_summary: timing_summary(
            card.schedule_type,
            card.frequency.as_deref(),
            labels.browser,
        ),
        date_range: date_range(card.start_date.as_deref(), card.end_date.as_deref(), labels),
        pause_history: pause_history.remove(&key).unwrap_or_default(),
    })
}

fn timing_summary(
    schedule_type: Option<ScheduleType>,
    frequency: Option<&str>,
    browser: &Value,
) -> Option<String> {
    let (key, english) = match schedule_type {
        Some(ScheduleType::EveryOtherDay) => ("every_other_day", "Every other day"),
        Some(ScheduleType::MultipleDaily) => ("multiple_daily", "Several times a day"),
        Some(ScheduleType::Weekly) => ("weekly", "Weekly"),
        Some(ScheduleType::SpecificDates) => ("specific_dates", "On specific dates"),
        Some(ScheduleType::AsNeeded) => ("prn", "As needed"),
        Some(ScheduleType::Tapering) => ("tapering", "Taper plan"),
        Some(ScheduleType::Daily) => ("daily", "Daily"),
        None => ("empty", ""),
    };
    let schedule = browser["timing"][key].as_str().unwrap_or("");
    let frequency = frequency.filter(|value| !value.is_empty());
    let summary = match (schedule, frequency) {
        ("", None) => return None,
        ("", Some(frequency)) => frequency.to_owned(),
        (schedule, Some(frequency))
            if !schedule.eq_ignore_ascii_case(frequency)
                && !english.eq_ignore_ascii_case(frequency) =>
        {
            format!("{schedule} · {frequency}")
        }
        (schedule, _) => schedule.to_owned(),
    };
    Some(summary)
}

fn dose_label(amount: Option<&str>, unit: Option<&str>) -> String {
    let Some(amount) = amount else {
        return "Dose not set".into();
    };
    let amount = display_decimal(amount);
    let Some(unit) = unit else {
        return amount.into();
    };
    amount_and_unit(amount, unit)
}

fn amount_and_unit(amount: &str, unit: &str) -> String {
    let countable = matches!(
        unit,
        "tablet" | "capsule" | "drop" | "puff" | "patch" | "spray" | "unit"
    );
    let suffix = if amount != "1" && countable { "s" } else { "" };
    format!("{amount} {unit}{suffix}")
}

fn date_range(start: Option<&str>, end: Option<&str>, labels: &CardLabels<'_>) -> Option<String> {
    let start = start.map(|date| display_date(date, labels.months));
    let end = end.map(|date| display_date(date, labels.months));
    let browser = labels.browser;
    match (start, end) {
        (Some(start), Some(end)) => Some(format!(
            "{start} {} {end}",
            browser["to"].as_str().unwrap_or("to")
        )),
        (Some(start), None) => Some(format!(
            "{} {start}",
            browser["from"].as_str().unwrap_or("From")
        )),
        (None, Some(end)) => Some(format!(
            "{} {end}",
            browser["until"].as_str().unwrap_or("Until")
        )),
        (None, None) => None,
    }
}

fn display_date(value: &str, months: &Value) -> String {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").map_or_else(
        |_| value.to_owned(),
        |date| {
            let month = months[date.month0() as usize].as_str().unwrap_or("");
            format!("{} {month} {}", date.day(), date.year())
        },
    )
}

fn display_decimal(value: &str) -> &str {
    value.strip_suffix(".0").unwrap_or(value)
}

fn limit_summary(
    maximum: Option<i32>,
    spacing: Option<&str>,
    cycle: Option<DoseCycle>,
    limits: &Value,
) -> Option<String> {
    let maximum = maximum.filter(|&value| value > 0);
    let spacing = spacing.filter(|value| !matches!(*value, "0" | "0.0"));
    if maximum.is_none() && spacing.is_none() {
        return None;
    }
    let maximum = maximum.and_then(|maximum| {
        let period = match cycle {
            Some(DoseCycle::Weekly) => "weekly",
            Some(DoseCycle::Monthly) => "monthly",
            Some(DoseCycle::Daily) | None => "daily",
        };
        let form = if maximum == 1 { "one" } else { "other" };
        limits["max_doses"][period][form]
            .as_str()
            .map(|template| template.replace("%{count}", &maximum.to_string()))
    });
    let spacing = spacing.and_then(|spacing| {
        let spacing = display_decimal(spacing);
        let form = if spacing == "1" { "one" } else { "other" };
        limits["minimum_hours"][form]
            .as_str()
            .map(|template| template.replace("%{hours}", spacing))
    });
    Some(match (maximum, spacing) {
        (Some(mut maximum), Some(spacing)) => {
            maximum.push_str(" · ");
            maximum.push_str(&spacing);
            maximum
        }
        (Some(summary), None) | (None, Some(summary)) => summary,
        (None, None) => String::new(),
    })
}

pub async fn index(
    tenant: &TenantTransaction,
    id: &str,
    page: i64,
    zone: chrono_tz::Tz,
) -> Result<Value, OperationError> {
    if page < 1 {
        return Err(OperationError::Validation {
            details: json!({"errors":{"page":["must be positive"]}}),
        });
    }
    let (person_data, _) = people::read(tenant, id, zone).await?;
    let person_id = person_data.data.id;
    let schedule_query =
        access::schedule_scope(tenant).filter(schedule::Column::PersonId.eq(person_id));
    let assignment_query = person_medication::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(person_medication::Column::PersonId.eq(person_id))
        .filter(person_medication::Column::RetiredAt.is_null());
    let schedule_count = schedule_query.clone().count(tenant.transaction()).await?;
    let assignment_count = assignment_query.clone().count(tenant.transaction()).await?;
    let offset = page.saturating_sub(1).saturating_mul(20) as u64;
    let schedules = schedule_query
        .order_by_asc(schedule::Column::Id)
        .limit(20)
        .offset(offset)
        .all(tenant.transaction())
        .await?;
    let assignments = assignment_query
        .order_by_asc(person_medication::Column::Id)
        .limit(20)
        .offset(offset)
        .all(tenant.transaction())
        .await?;
    let schedules =
        projection::serialize_schedules(tenant.transaction(), tenant, schedules).await?;
    let assignments =
        projection::serialize_assignments(tenant.transaction(), tenant, assignments).await?;
    let can_manage = access::can_access_person(tenant, person_id, PersonAccess::Manage).await?;
    let medications = super::browser_query::index(tenant).await?;
    Ok(
        json!({"person":person_data.data,"schedules":schedules,"assignments":assignments,"medications":medications,"can_manage":can_manage,"page":page,"has_next":schedule_count.max(assignment_count)>(page as u64).saturating_mul(20)}),
    )
}

pub(crate) struct SlotSettings {
    pub(crate) person_id: PersonId,
    pub(crate) person_name: String,
    pub(crate) times: super::dose_slots::Times,
    pub(crate) revision: i64,
}

pub(crate) async fn slot_settings(
    tenant: &TenantTransaction,
    person_id: &str,
) -> Result<SlotSettings, OperationError> {
    access::recheck(tenant).await?;
    let query = crate::models::access::person_queries::household_people(tenant.scope());
    let query = if let Ok(id) = person_id.parse::<i64>() {
        query.filter(person::Column::Id.eq(id))
    } else {
        query.filter(person::Column::PortableId.eq(person_id))
    };
    let row = query
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    access::require_person_access(tenant, row.id, PersonAccess::Manage).await?;
    let (times, revision) = super::dose_slots::read(tenant.transaction(), row.id).await?;
    Ok(SlotSettings {
        person_id: PersonId::from_database(row.id),
        person_name: row.name,
        times,
        revision,
    })
}

pub async fn options(tenant: &TenantTransaction, person_id: &str) -> Result<Value, OperationError> {
    let slots = slot_settings(tenant, person_id).await?;
    let medications = access::medication_scope(tenant)
        .order_by_asc(medication::Column::Name)
        .all(tenant.transaction())
        .await?;
    let ids: Vec<i64> = medications.iter().map(|row| row.id).collect();
    let dosages = dosage::Entity::find()
        .in_tenant(tenant.scope().household_id)
        .filter(dosage::Column::MedicationId.is_in(ids))
        .order_by_asc(dosage::Column::Id)
        .all(tenant.transaction())
        .await?;
    Ok(
        json!({"person_id":slots.person_id,"person_name":slots.person_name,"dose_slots":slots.times.choices(),"medications":medications.iter().map(|row| json!({"id":row.id,"name":row.friendly_name.as_deref().filter(|name| !name.is_empty()).or(row.name.as_deref()).unwrap_or("Medication")})).collect::<Vec<_>>(),"dosages":dosages.iter().map(|row|json!({"id":row.id,"medication_id":row.medication_id,"amount":row.amount.normalize().to_string(),"unit":row.unit})).collect::<Vec<_>>()}),
    )
}

pub async fn source_option(
    tenant: &TenantTransaction,
    is_schedule: bool,
    id: i64,
) -> Result<Option<i64>, OperationError> {
    if is_schedule {
        Ok(schedule::Entity::find_by_id(id)
            .in_tenant(tenant.scope().household_id)
            .one(tenant.transaction())
            .await?
            .ok_or(OperationError::NotFound)?
            .source_dosage_option_id)
    } else {
        Ok(person_medication::Entity::find_by_id(id)
            .in_tenant(tenant.scope().household_id)
            .one(tenant.transaction())
            .await?
            .ok_or(OperationError::NotFound)?
            .source_dosage_option_id)
    }
}
