use super::{
    consent, due,
    records::{delivery, preference},
    report, reports,
    rules::{DeliveryState, Outcome, transition},
};
use crate::models::{
    access::{self, Actor, HouseholdScope, TenantTransaction},
    care::browser_push::scheduler::household_transaction,
    entities::{household, membership, person},
    errors::OperationError,
    identity::better_auth::schema::user,
    settings,
};
use chrono::{DateTime, Duration, Utc};
use loco_rs::{
    app::AppContext,
    bgworker::BackgroundWorker,
    mailer::Email,
    task::{Task, TaskInfo, Vars},
};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
    QueryTrait, Set,
    sea_query::{Expr, ExprTrait, LockType},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

const SEND_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
const CLAIM_LIFETIME: Duration = Duration::minutes(2);
const RETRY_DELAY: Duration = Duration::minutes(15);

fn smtp_enabled(ctx: &AppContext) -> bool {
    ctx.mailer.is_some()
        && ctx.config.mailer.as_ref().is_some_and(|mailer| {
            !mailer.stub && mailer.smtp.as_ref().is_some_and(|smtp| smtp.enable)
        })
}

#[derive(Clone, Deserialize, Serialize)]
pub struct RecapRun {
    household_id: i64,
    account_id: i64,
    membership_id: i64,
}

pub struct RecapWorker(AppContext);

#[async_trait::async_trait]
impl BackgroundWorker<RecapRun> for RecapWorker {
    fn build(ctx: &AppContext) -> Self {
        Self(ctx.clone())
    }

    async fn perform(&self, run: RecapRun) -> loco_rs::Result<()> {
        if !smtp_enabled(&self.0) {
            return Ok(());
        }
        let result = async {
            let Some((id, claim)) = claim(&self.0, &run, Utc::now()).await? else {
                return Ok(());
            };
            send(&self.0, &run, id, claim).await
        }
        .await;
        match result {
            Ok(())
            | Err(
                OperationError::Forbidden
                | OperationError::Unauthenticated
                | OperationError::NotFound,
            ) => Ok(()),
            Err(_) => Err(loco_rs::Error::string("Weekly recap delivery failed")),
        }
    }
}

pub struct RecapTask;

#[async_trait::async_trait]
impl Task for RecapTask {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "weekly-recaps".into(),
            detail: "Queue due weekly recap email using household time zones".into(),
        }
    }

    async fn run(&self, ctx: &AppContext, _vars: &Vars) -> loco_rs::Result<()> {
        if !smtp_enabled(ctx) {
            return Ok(());
        }
        schedule(ctx, Utc::now())
            .await
            .map_err(|_| loco_rs::Error::string("Weekly recap scheduling failed"))
    }
}

async fn schedule(ctx: &AppContext, now: DateTime<Utc>) -> Result<(), OperationError> {
    let mut after = 0;
    loop {
        let households = household::Entity::find()
            .filter(household::Column::Id.gt(after))
            .filter(household::Column::Status.eq("active"))
            .filter(household::Column::LifecycleState.eq("active"))
            .order_by_asc(household::Column::Id)
            .limit(100)
            .all(&ctx.db)
            .await?;
        if households.is_empty() {
            return Ok(());
        }
        for household in households {
            after = household.id;
            let Ok(zone) = household.timezone.parse() else {
                tracing::warn!(
                    household_id = household.id,
                    "Weekly recap time zone unavailable"
                );
                continue;
            };
            let (scheduled, week, _) = due(now, zone)?;
            let db = household_transaction(ctx, household.id).await?;
            let candidates = preference::Entity::find()
                .filter(preference::Column::HouseholdId.eq(household.id))
                .filter(preference::Column::EnabledAt.is_not_null())
                .filter(
                    Condition::any()
                        .add(preference::Column::NextCheckAt.lte(now))
                        .add(
                            Condition::all()
                                .add(preference::Column::EnabledAt.lte(scheduled))
                                .add(
                                    Condition::any()
                                        .add(preference::Column::EvaluatedWeek.is_null())
                                        .add(preference::Column::EvaluatedWeek.lt(week)),
                                ),
                        ),
                )
                .filter(
                    preference::Column::MembershipId.in_subquery(
                        membership::Entity::find()
                            .select_only()
                            .column(membership::Column::Id)
                            .filter(membership::Column::HouseholdId.eq(household.id))
                            .filter(membership::Column::Status.eq("active"))
                            .filter(membership::Column::RevokedAt.is_null())
                            .filter(
                                Expr::col((membership::Entity, membership::Column::JoinedAt))
                                    .equals((
                                        preference::Entity,
                                        preference::Column::MembershipJoinedAt,
                                    )),
                            )
                            .into_query(),
                    ),
                )
                .all(&db)
                .await?;
            db.commit().await?;
            for candidate in candidates {
                RecapWorker::perform_later(
                    ctx,
                    RecapRun {
                        household_id: household.id,
                        account_id: candidate.account_id,
                        membership_id: candidate.membership_id,
                    },
                )
                .await
                .map_err(|_| {
                    tracing::warn!(
                        household_id = household.id,
                        "Weekly recap job could not be queued"
                    );
                    OperationError::Unavailable
                })?;
            }
        }
    }
}

async fn tenant(ctx: &AppContext, run: &RecapRun) -> Result<TenantTransaction, OperationError> {
    let scope = HouseholdScope {
        actor: Actor {
            account_id: run.account_id,
        },
        household_id: run.household_id,
        request_id: format!("weekly-recap:{}", Uuid::new_v4()),
    };
    let tenant = access::begin(&ctx.db, &scope, ctx.config.settings.as_ref()).await?;
    if tenant.membership().id != run.membership_id {
        return Err(OperationError::Forbidden);
    }
    Ok(tenant)
}

async fn lock_authority(
    tenant: &TenantTransaction,
    household_lock: LockType,
) -> Result<(String, household::Model), OperationError> {
    let db = tenant.transaction();
    let account = user::Entity::find_by_id(tenant.scope().actor.account_id)
        .lock(LockType::NoKeyUpdate)
        .one(db)
        .await?
        .filter(|account| account.email_verified)
        .ok_or(OperationError::Forbidden)?;
    let household = household::Entity::find_by_id(tenant.scope().household_id)
        .lock(household_lock)
        .one(db)
        .await?
        .ok_or(OperationError::Forbidden)?;
    membership::Entity::find_by_id(tenant.membership().id)
        .lock(LockType::NoKeyUpdate)
        .one(db)
        .await?
        .ok_or(OperationError::Forbidden)?;
    person::Entity::find_by_id(tenant.membership().person_id)
        .lock(LockType::Share)
        .one(db)
        .await?
        .ok_or(OperationError::Forbidden)?;
    access::recheck(tenant).await?;
    let email = account
        .email
        .filter(|email| !email.is_empty())
        .ok_or(OperationError::Forbidden)?;
    Ok((email, household))
}

async fn claim(
    ctx: &AppContext,
    run: &RecapRun,
    now: DateTime<Utc>,
) -> Result<Option<(Uuid, Uuid)>, OperationError> {
    let tenant = tenant(ctx, run).await?;
    let (_, household) = lock_authority(&tenant, LockType::Update).await?;
    let db = tenant.transaction();
    let pref = preference::Entity::find_by_id(run.membership_id)
        .lock_exclusive()
        .one(db)
        .await?;
    let Some(pref) = pref else {
        tenant.commit().await?;
        return Ok(None);
    };
    let Some(subscribed_at) = consent(&pref, &tenant) else {
        tenant.commit().await?;
        return Ok(None);
    };
    let zone = household
        .timezone
        .parse()
        .map_err(|_| OperationError::Unavailable)?;
    let (scheduled, week, next) = due(now, zone)?;
    let evaluate =
        scheduled >= subscribed_at && pref.evaluated_week.is_none_or(|evaluated| week > evaluated);
    if !evaluate && pref.next_check_at > now {
        tenant.commit().await?;
        return Ok(None);
    }
    let mut update: preference::ActiveModel = pref.clone().into();
    let mut pending = delivery::Entity::find()
        .filter(delivery::Column::MembershipId.eq(run.membership_id))
        .filter(delivery::Column::State.eq(DeliveryState::Pending.label()))
        .order_by_desc(delivery::Column::WeekStart)
        .lock_exclusive()
        .one(db)
        .await?;
    if let Some(existing) = &pending
        && let Some(attempt) = existing.claim
    {
        if existing.claim_until.is_some_and(|until| until > now) {
            tenant.commit().await?;
            return Ok(None);
        }
        audit(
            &tenant,
            existing.id,
            json!({
                "rule":"claim_expired", "from":"pending", "to":"pending",
                "attempt":attempt, "outcome":"acceptance_unknown",
            }),
        )
        .await?;
    }
    if evaluate {
        update.evaluated_week = Set(Some(week));
        if report(&tenant, week, now, zone).await?.has_content() {
            let id = Uuid::new_v4();
            if let Some(older) = pending.take() {
                finish(&tenant, older, Outcome::Replaced, Some(id)).await?;
            }
            pending = Some(
                delivery::ActiveModel {
                    id: Set(id),
                    membership_id: Set(run.membership_id),
                    household_id: Set(run.household_id),
                    account_id: Set(run.account_id),
                    state: Set(DeliveryState::Pending.label().into()),
                    week_start: Set(week),
                    subscribed_at: Set(subscribed_at),
                    ..Default::default()
                }
                .insert(db)
                .await?,
            );
            audit(&tenant, id, json!({"rule":"eligible_recap","to":"pending"})).await?;
        }
    }
    let result = if let Some(row) = pending.filter(|row| row.subscribed_at == subscribed_at) {
        let id = row.id;
        let claim = Uuid::new_v4();
        let mut active: delivery::ActiveModel = row.into();
        active.claim = Set(Some(claim));
        active.claim_until = Set(Some(now + CLAIM_LIFETIME));
        active.update(db).await?;
        audit(
            &tenant,
            id,
            json!({"rule":"claim","from":"pending","to":"pending","attempt":claim}),
        )
        .await?;
        update.next_check_at = Set(now + CLAIM_LIFETIME);
        Some((id, claim))
    } else {
        update.next_check_at = Set(next);
        None
    };
    update.update(db).await?;
    tenant.commit().await?;
    Ok(result)
}

async fn send(
    ctx: &AppContext,
    run: &RecapRun,
    id: Uuid,
    claim: Uuid,
) -> Result<(), OperationError> {
    let tenant = tenant(ctx, run).await?;
    let (recipient, household) = lock_authority(&tenant, LockType::Share).await?;
    let db = tenant.transaction();
    let pref = preference::Entity::find_by_id(run.membership_id)
        .lock_exclusive()
        .one(db)
        .await?;
    let row = delivery::Entity::find_by_id(id)
        .filter(delivery::Column::MembershipId.eq(run.membership_id))
        .filter(delivery::Column::State.eq(DeliveryState::Pending.label()))
        .filter(delivery::Column::Claim.eq(claim))
        .lock_exclusive()
        .one(db)
        .await?;
    let Some((row, pref)) = row.zip(pref).filter(|(row, pref)| {
        consent(pref, &tenant) == Some(row.subscribed_at)
            && row.claim_until.is_some_and(|until| until > Utc::now())
    }) else {
        tenant.commit().await?;
        return Ok(());
    };
    let now = Utc::now();
    let zone = household
        .timezone
        .parse()
        .map_err(|_| OperationError::Unavailable)?;
    reports::require_ordinary_report_access(&tenant, now.with_timezone(&zone).date_naive()).await?;
    let (_, _, next) = due(now, zone)?;
    let sender = settings::text(ctx.config.settings.as_ref(), &["weekly_recap", "from"])
        .filter(|sender| !sender.is_empty())
        .ok_or(OperationError::Unavailable)?;
    let mailer = ctx.mailer.as_ref().ok_or(OperationError::Unavailable)?;
    let link = settings::public_origin(ctx)
        .map_err(|_| OperationError::Unavailable)?
        .join(&format!(
            "/weekly-recaps/{}/{}",
            run.household_id, row.week_start
        ))
        .map_err(|_| OperationError::Unavailable)?;
    let email = Email {
        from: Some(sender.into()),
        to: recipient,
        subject: "Your MedTracker weekly recap".into(),
        text: format!("Your weekly recap is ready. Sign in to view it: {link}"),
        html: format!(
            "<p>Your weekly recap is ready.</p><p><a href=\"{link}\">View weekly recap</a></p>"
        ),
        ..Default::default()
    };
    let outcome = match tokio::time::timeout(SEND_TIMEOUT, mailer.mail(&email)).await {
        Ok(Ok(())) => Outcome::Accepted,
        Ok(Err(_)) => Outcome::SmtpFailure,
        Err(_) => Outcome::AcceptanceUnknown,
    };
    finish(&tenant, row, outcome, None).await?;
    let mut update: preference::ActiveModel = pref.into();
    update.next_check_at = Set(if matches!(outcome, Outcome::Accepted) {
        next
    } else {
        std::cmp::min(next, now + RETRY_DELAY)
    });
    update.update(db).await?;
    tenant.commit().await
}

async fn finish(
    tenant: &TenantTransaction,
    row: delivery::Model,
    outcome: Outcome,
    replacement: Option<Uuid>,
) -> Result<(), OperationError> {
    let state = match row.state.as_str() {
        "pending" => DeliveryState::Pending,
        "sent" => DeliveryState::Sent,
        "cancelled" => DeliveryState::Cancelled,
        _ => return Err(OperationError::Unavailable),
    };
    let decision = transition(state, outcome).ok_or(OperationError::Unavailable)?;
    let (id, claim) = (row.id, row.claim);
    let mut active: delivery::ActiveModel = row.into();
    active.state = Set(decision.state.label().into());
    active.claim = Set(None);
    active.claim_until = Set(None);
    active.update(tenant.transaction()).await?;
    audit(
        tenant,
        id,
        json!({
            "rule":decision.rule.label(), "from":DeliveryState::Pending.label(),
            "to":decision.state.label(), "outcome":outcome.label(), "attempt":claim,
            "replacement":replacement,
        }),
    )
    .await
}

async fn audit(
    tenant: &TenantTransaction,
    id: Uuid,
    details: serde_json::Value,
) -> Result<(), OperationError> {
    reports::record_download(
        tenant,
        "weekly_recap.delivery",
        json!({"delivery_id":id, "transition":details}),
    )
    .await
}
