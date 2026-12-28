use super::{
    Category, ConnectorError, Credentials, FetchRequest,
    service::{self, Service},
    store,
};
use crate::models::{entities::account, errors::OperationError, identity::browser, ids::AccountId};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Duration, Utc};
use loco_rs::{app::AppContext, bgworker::BackgroundWorker};
use sea_orm::{
    ConnectionTrait, DatabaseTransaction, EntityTrait, QuerySelect,
    sea_query::{Expr, Func, OnConflict, Query},
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

type Result<T> = std::result::Result<T, OperationError>;

#[derive(Clone, Copy, Deserialize, Serialize)]
pub(crate) struct Target(AccountId, Uuid, i64);

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Job {
    target: Target,
    category: Category,
    register: bool,
    #[serde(default)]
    recovery: bool,
    #[serde(default)]
    pull: Pull,
}

#[derive(Clone, Default, Deserialize, Serialize)]
enum Pull {
    #[default]
    Full,
    Notification(Vec<u8>),
    Continue,
}

impl Pull {
    fn next(&self, resumed: bool, more: bool) -> Option<Self> {
        if resumed && !matches!(self, Self::Continue) {
            Some(Self::Full)
        } else {
            more.then_some(Self::Continue)
        }
    }
}

pub(crate) struct SyncWorker(AppContext);

impl Target {
    async fn audit(
        self,
        db: &DatabaseTransaction,
        link: &store::Connection,
        event: &'static str,
        changed: u64,
    ) -> Result<()> {
        use crate::models::entities::version;
        use sea_orm::Set;
        let request_id = Uuid::new_v4().to_string();
        let context = serde_json::json!({
            "actor_account_id": self.0,
            "subject_person_id": link.person_id,
            "request_id": request_id,
            "authentication_method":"connected_service",
            "policy_class":"PersonalClinicalAccess",
            "policy_query":"personal_connected_services",
            "outcome":"success",
            "changed":changed,
        });
        version::Entity::insert(version::ActiveModel {
            item_type: Set("AccountClinicalAccess".into()),
            item_id: Set(self.0.get()),
            event: Set(event.to_owned()),
            whodunnit: Set(Some("connected_service".into())),
            request_id: Set(Some(request_id)),
            audit_context: Set(context),
            created_at: Set(Some(Utc::now().naive_utc())),
            ..Default::default()
        })
        .exec_without_returning(db)
        .await?;
        Ok(())
    }

    pub(crate) fn new(account: i64, connection: &store::Connection) -> Self {
        Self(
            AccountId::from_database(account),
            connection.id,
            connection.generation,
        )
    }

    async fn current(&self, ctx: &AppContext) -> Result<(DatabaseTransaction, store::Connection)> {
        let (db, link) = self.linked(ctx, false).await?;
        if link.person_id != service::owner(&db, self.0.get()).await? {
            return Err(OperationError::Forbidden);
        }
        Ok((db, link))
    }

    async fn linked(
        &self,
        ctx: &AppContext,
        lock_account: bool,
    ) -> Result<(DatabaseTransaction, store::Connection)> {
        let db = browser::transaction(&ctx.db)
            .await
            .map_err(|_| OperationError::Unavailable)?;
        let scope = Query::select()
            .expr(Func::cust("pg_catalog.set_config").args([
                Expr::val("med_tracker.current_account_id"),
                Expr::val(self.0.to_string()),
                Expr::val(true),
            ]))
            .to_owned();
        db.execute(&scope).await?;
        if lock_account {
            account::Entity::find_by_id(self.0.get())
                .lock(sea_orm::sea_query::LockType::NoKeyUpdate)
                .one(&db)
                .await?
                .ok_or(OperationError::Forbidden)?;
        }
        let link = store::lock_connection(&db, self.1, self.2)
            .await?
            .ok_or(OperationError::Forbidden)?;
        if link.credentials.is_none() || link.provider != service::PROVIDER {
            return Err(OperationError::Forbidden);
        }
        Ok((db, link))
    }

    fn callback(self, service: &Service) -> Result<url::Url> {
        let mut url = service.redirect.clone();
        url.set_path("/callbacks/withings");
        url.query_pairs_mut().append_pair(
            "token",
            &URL_SAFE_NO_PAD.encode(service.seal("withings:callback", &self)?),
        );
        Ok(url)
    }

    pub(crate) async fn queue(
        self,
        db: &DatabaseTransaction,
        category: Category,
        register: bool,
    ) -> Result<()> {
        self.schedule(db, category, false, false, Pull::Full)
            .await?;
        if register {
            self.schedule(db, category, true, false, Pull::Full).await?;
            self.schedule(db, category, false, true, Pull::Full).await?;
        }
        Ok(())
    }

    async fn schedule(
        self,
        db: &DatabaseTransaction,
        category: Category,
        register: bool,
        recovery: bool,
        pull: Pull,
    ) -> Result<()> {
        let job = Job {
            target: self,
            category,
            register,
            recovery,
            pull,
        };
        let delay = if recovery {
            Duration::hours(12)
        } else {
            Duration::seconds(1)
        };
        let unique = format!(
            "{}:{}:{}:{register}:{recovery}",
            self.1,
            self.2,
            category.code()
        );
        if !register && !recovery {
            use sea_orm::sea_query::ExprTrait;
            let full = serde_json::to_value(Job {
                pull: Pull::Full,
                ..job.clone()
            })
            .map_err(|_| OperationError::Unavailable)?;
            let coalesce = Query::update()
                .table("pg_loco_queue")
                .value("task_data", full)
                .and_where(Expr::col("name").eq(SyncWorker::class_name()))
                .and_where(Expr::col("unique_key").eq(unique.clone()))
                .and_where(Expr::col("status").eq("queued"))
                .to_owned();
            if db.execute(&coalesce).await?.rows_affected() > 0 {
                return Ok(());
            }
        }
        let args = serde_json::to_value(job).map_err(|_| OperationError::Unavailable)?;
        let query = Query::insert()
            .into_table("pg_loco_queue")
            .columns([
                "id",
                "task_data",
                "name",
                "run_at",
                "priority",
                "unique_key",
            ])
            .values_panic([
                ulid::Ulid::generate().to_string().into(),
                args.into(),
                SyncWorker::class_name().into(),
                (Utc::now().naive_utc() + delay).into(),
                0.into(),
                unique.into(),
            ])
            .on_conflict(OnConflict::new().do_nothing().to_owned())
            .to_owned();
        db.execute(&query).await?;
        Ok(())
    }
}

pub(crate) async fn notify(
    ctx: &AppContext,
    token: &str,
    user: &str,
    topic: u16,
    action: Option<&str>,
    start: Option<i64>,
) -> Result<()> {
    let service = Service::load(ctx)?;
    let encoded = URL_SAFE_NO_PAD
        .decode(token)
        .map_err(|_| OperationError::Forbidden)?;
    let target: Target = service.open("withings:callback", &encoded)?;
    let (db, link) = target.linked(ctx, true).await?;
    if link.external_profile_hash != service::profile_hash(user) {
        return Err(OperationError::Forbidden);
    }
    let remote = service
        .driver
        .notifications()
        .ok_or(OperationError::Forbidden)?;
    let topic = topic.to_string();
    if remote.profile_topic() == Some(topic.as_str()) {
        let primary = selected(&service, &link)
            .next()
            .ok_or(OperationError::Forbidden)?;
        let encrypted = store::get_sync_state(&db, link.id, primary.code())
            .await?
            .and_then(|s| s.subscription)
            .ok_or(OperationError::Forbidden)?;
        let callback = callback_url(&service, link.id, &encrypted)?;
        if !callback
            .query_pairs()
            .any(|(key, value)| key == "token" && value == token)
        {
            return Err(OperationError::Forbidden);
        }
        match action {
            Some("update") => (),
            Some("delete" | "unlink") => {
                store::cancel_attempt(&db, link.person_id, service::PROVIDER).await?;
                if action == Some("delete") {
                    let count = store::delete_observations(&db, link.id).await?;
                    store::remove_connection(&db, link.id).await?;
                    target
                        .audit(&db, &link, "connected_service_erasure", count)
                        .await?;
                } else {
                    store::clear_credentials(&db, link.id).await?;
                    store::reset_sync_state(&db, link.id).await?;
                    target
                        .audit(&db, &link, "connected_service_unlink", 0)
                        .await?;
                }
            }
            _ => return Err(OperationError::Forbidden),
        }
        db.commit().await?;
        return Ok(());
    }
    if link.person_id != service::owner(&db, target.0.get()).await? {
        return Err(OperationError::Forbidden);
    }
    let mut accepted = false;
    for category in selected(&service, &link) {
        if remote.topics(category).contains(&topic) {
            let hint = start
                .map(|v| service.seal(&format!("notification:{}", link.id), &v))
                .transpose()?;
            target
                .schedule(
                    &db,
                    category,
                    false,
                    false,
                    hint.map_or(Pull::Full, Pull::Notification),
                )
                .await?;
            accepted = true;
        }
    }
    if !accepted {
        return Err(OperationError::Forbidden);
    }
    db.commit().await?;
    Ok(())
}

#[async_trait::async_trait]
impl BackgroundWorker<Job> for SyncWorker {
    fn build(ctx: &AppContext) -> Self {
        Self(ctx.clone())
    }
    fn max_retries() -> u32 {
        3
    }
    async fn perform(&self, job: Job) -> loco_rs::Result<()> {
        match job.run(&self.0).await {
            Ok(())
            | Err(
                OperationError::Forbidden
                | OperationError::Unauthenticated
                | OperationError::NotFound,
            ) => Ok(()),
            Err(_) => Err(loco_rs::Error::string(
                "Health service synchronisation failed",
            )),
        }
    }
}

impl Job {
    async fn credentials(
        service: &Service,
        db: &DatabaseTransaction,
        link: &store::Connection,
        rejected: Option<&str>,
    ) -> Result<Credentials> {
        let mut credentials: Credentials = service.credentials(link)?;
        if credentials.expires_at <= Utc::now() + Duration::minutes(5)
            || rejected == Some(credentials.access_token.as_str())
        {
            credentials = service
                .driver
                .refresh(&credentials)
                .await
                .map_err(|_| OperationError::unavailable("health_refresh"))?;
            if service::profile_hash(&credentials.external_user) != link.external_profile_hash {
                return Err(OperationError::Forbidden);
            }
            let encrypted = service.seal(&format!("credentials:{}", link.id), &credentials)?;
            if !store::update_credentials(db, link.id, encrypted).await? {
                return Err(OperationError::Forbidden);
            }
        }
        Ok(credentials)
    }

    async fn run(&self, ctx: &AppContext) -> Result<()> {
        let service = Service::load(ctx)?;
        let target = self.target;
        let category = self.category;
        if self.recovery {
            let (db, link) = target.linked(ctx, false).await?;
            if link.categories.iter().any(|c| c == category.code()) {
                target.queue(&db, category, true).await?;
            }
            db.commit().await?;
            return Ok(());
        }
        let (db, link) = target.current(ctx).await?;
        if !link.categories.iter().any(|c| c == category.code())
            || !service.driver.categories().contains(&category)
        {
            return Err(OperationError::Forbidden);
        }
        let now = Utc::now();
        let credentials = Self::credentials(&service, &db, &link, None).await?;
        let state = store::get_sync_state(&db, link.id, category.code()).await?;
        if self.register {
            let mut state = state.unwrap_or_else(|| store::SyncState {
                category: category.code().to_owned(),
                cursor: None,
                modified_since: None,
                last_success: None,
                window_end: None,
                high_water: None,
                subscription: None,
            });
            let subscription = if let Some(blob) = &state.subscription {
                Subscription::open(&service, link.id, blob)?
            } else {
                let pending = topics(&service, &link, category);
                if pending.is_empty() {
                    db.commit().await?;
                    return Ok(());
                }
                let value = Subscription {
                    url: target.callback(&service)?.to_string(),
                    pending,
                };
                state.subscription = Some(value.seal(&service, link.id)?);
                store::write_sync_state(&db, link.id, state).await?;
                value
            };
            db.commit().await?;
            return self
                .subscribe(ctx, &service, &credentials, subscription)
                .await;
        }
        db.commit().await?;
        let consent_start = link
            .start_date
            .and_hms_opt(0, 0, 0)
            .ok_or(OperationError::Forbidden)?
            .and_utc();
        let previous = state.as_ref().and_then(|s| s.last_success);
        let since = state.as_ref().and_then(|s| s.modified_since);
        let cursor = state.as_ref().and_then(|s| s.cursor.clone());
        let start = match (&self.pull, category) {
            (
                Pull::Notification(hint),
                Category::Intraday | Category::Sleep | Category::Heart | Category::Stetho,
            ) if cursor.is_none() && previous.is_some() => {
                let hint = service.open::<i64>(&format!("notification:{}", link.id), hint)?;
                DateTime::from_timestamp(hint, 0)
                    .filter(|date| *date <= now)
                    .unwrap_or(consent_start)
                    .max(consent_start)
            }
            _ => consent_start,
        };
        let request = FetchRequest {
            category,
            start,
            end: state.as_ref().and_then(|s| s.window_end).unwrap_or(now),
            modified_since: since.map(|v| v - Duration::seconds(1)),
            cursor,
        };
        let page = match service.driver.fetch(&credentials, &request).await {
            Err(ConnectorError::InvalidAccessToken) => {
                let (db, current) = target.current(ctx).await?;
                let renewed =
                    Self::credentials(&service, &db, &current, Some(&credentials.access_token))
                        .await?;
                db.commit().await?;
                service.driver.fetch(&renewed, &request).await
            }
            result => result,
        }
        .map_err(|_| OperationError::unavailable("health_fetch"))?;
        if page.next.is_some() && page.next == request.cursor {
            return Err(OperationError::unavailable("health_pagination"));
        }
        let (db, latest) = target.current(ctx).await?;
        let current = store::get_sync_state(&db, link.id, category.code()).await?;
        if current.as_ref().and_then(|s| s.cursor.as_ref()) != request.cursor.as_ref()
            || current.as_ref().and_then(|s| s.last_success) != previous
        {
            if !matches!(self.pull, Pull::Continue) {
                target.queue(&db, category, false).await?;
            }
            db.commit().await?;
            return Ok(());
        }
        let mut modified = state.as_ref().and_then(|s| s.high_water).or(since);
        let mut changed = 0;
        for observation in page.observations {
            let provider_modified = observation.modified;
            let row = service.encode(link.id, category, observation, request.end)?;
            if row.observed_at.date_naive() < latest.start_date {
                continue;
            }
            if let Some(revision) = provider_modified {
                modified = Some(modified.map_or(revision, |v: DateTime<Utc>| v.max(revision)));
            }
            if store::upsert_observation(&db, link.id, row).await? {
                changed += 1;
            }
        }
        let more = page.next.is_some();

        store::write_sync_state(
            &db,
            link.id,
            store::SyncState {
                category: category.code().into(),
                cursor: page.next,
                modified_since: if more { since } else { modified },
                last_success: if more { previous } else { Some(request.end) },
                window_end: more.then_some(request.end),
                high_water: if more { modified } else { None },
                subscription: current.and_then(|s| s.subscription),
            },
        )
        .await?;
        if let Some(pull) = self.pull.next(request.cursor.is_some(), more) {
            target.schedule(&db, category, false, false, pull).await?;
        }
        target
            .audit(&db, &link, "connected_service_import", changed)
            .await?;
        db.commit().await?;
        Ok(())
    }

    async fn subscribe(
        &self,
        ctx: &AppContext,
        service: &Service,
        credentials: &Credentials,
        mut subscription: Subscription,
    ) -> Result<()> {
        let Some(remote) = service.driver.notifications() else {
            return Ok(());
        };
        let callback = subscription.callback()?;
        let mut failed = false;
        for topic in subscription.pending.clone() {
            let (check, _) = self.target.current(ctx).await?;
            check.commit().await?;
            if remote
                .set_subscription(credentials, &callback, &topic, true)
                .await
                .is_err()
            {
                failed = true;
                continue;
            }
            let current = self.target.current(ctx).await;
            let (db, link) = match current {
                Ok(value) => value,
                Err(err) => {
                    let _ = remote
                        .set_subscription(credentials, &callback, &topic, false)
                        .await;
                    return Err(err);
                }
            };
            subscription.pending.retain(|value| value != &topic);
            let mut state = store::get_sync_state(&db, link.id, self.category.code())
                .await?
                .ok_or(OperationError::Forbidden)?;
            state.subscription = Some(subscription.seal(service, link.id)?);
            store::write_sync_state(&db, link.id, state).await?;
            db.commit().await?;
        }
        if failed {
            return Err(OperationError::unavailable("health_subscription"));
        }
        Ok(())
    }
}

fn selected(service: &Service, link: &store::Connection) -> impl Iterator<Item = Category> {
    service
        .driver
        .categories()
        .iter()
        .copied()
        .filter(move |c| link.categories.iter().any(|name| name == c.code()))
}

fn topics(service: &Service, link: &store::Connection, category: Category) -> Vec<String> {
    let Some(remote) = service.driver.notifications() else {
        return vec![];
    };
    let mut topics = remote.topics(category);
    if selected(service, link).next() == Some(category)
        && let Some(topic) = remote.profile_topic()
    {
        topics.insert(0, topic.to_owned());
    }
    for earlier in selected(service, link).take_while(|c| *c != category) {
        let registered = remote.topics(earlier);
        topics.retain(|t| !registered.contains(t));
    }
    topics
}

#[derive(Serialize, Deserialize)]
struct Subscription {
    url: String,
    pending: Vec<String>,
}
impl Subscription {
    fn callback(&self) -> Result<url::Url> {
        url::Url::parse(&self.url).map_err(|_| OperationError::Forbidden)
    }
    fn open(service: &Service, id: Uuid, encrypted: &str) -> Result<Self> {
        let bytes = URL_SAFE_NO_PAD
            .decode(encrypted)
            .map_err(|_| OperationError::Forbidden)?;
        service.open(&format!("subscription:{id}"), &bytes)
    }
    fn seal(&self, service: &Service, id: Uuid) -> Result<String> {
        Ok(URL_SAFE_NO_PAD.encode(service.seal(&format!("subscription:{id}"), self)?))
    }
}
fn callback_url(service: &Service, id: Uuid, encrypted: &str) -> Result<url::Url> {
    Subscription::open(service, id, encrypted)?.callback()
}

pub(crate) struct Withdrawal {
    credentials: Credentials,
    subscriptions: Vec<(url::Url, String)>,
}

impl Withdrawal {
    pub(crate) async fn prepare(
        db: &DatabaseTransaction,
        service: &Service,
        link: &store::Connection,
    ) -> Result<Option<Self>> {
        let Ok(credentials) = service.credentials(link) else {
            return Ok(None);
        };
        let mut subscriptions = Vec::new();
        for category in selected(service, link) {
            if let Some(encrypted) = store::get_sync_state(db, link.id, category.code())
                .await?
                .and_then(|s| s.subscription)
                && let Ok(callback) = callback_url(service, link.id, &encrypted)
            {
                for topic in topics(service, link, category) {
                    subscriptions.push((callback.clone(), topic));
                }
            }
        }
        Ok(Some(Self {
            credentials,
            subscriptions,
        }))
    }

    pub(crate) async fn revoke(self, service: &Service) {
        let Some(remote) = service.driver.notifications() else {
            return;
        };
        let tasks = self.subscriptions.iter().map(|(callback, topic)| {
            remote.set_subscription(&self.credentials, callback, topic, false)
        });
        let results = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            futures_util::future::join_all(tasks),
        )
        .await;
        if !matches!(results,Ok(items) if items.iter().all(std::result::Result::is_ok)) {
            tracing::warn!(error.type="health_revocation","Some remote subscriptions could not be removed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Pull;

    #[test]
    fn connected_services_preserves_a_new_request_during_pagination() {
        let continuation = Pull::Full.next(false, true).expect("next page");
        assert!(matches!(continuation, Pull::Continue));
        assert!(continuation.next(true, false).is_none());
        let pending = Pull::Notification(vec![1])
            .next(true, true)
            .expect("continue with rescan pending");
        let rescan = pending.next(true, false).expect("rescan after final page");
        assert!(matches!(rescan, Pull::Full));
        assert!(rescan.next(false, false).is_none());
    }
}
