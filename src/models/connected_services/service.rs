use super::{
    Category, CloudConnector, Connector, Content, Credentials, Observation, Registry, store,
    withings::Withings,
};
use crate::models::{access, errors::OperationError, ids::PersonId, settings};
use aes_gcm::{
    Aes256Gcm, Nonce,
    aead::{Aead, KeyInit, Payload},
};
use chrono::{DateTime, NaiveDate, Utc};
use loco_rs::app::AppContext;
use sea_orm::DatabaseTransaction;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use uuid::Uuid;

type Result<T> = std::result::Result<T, OperationError>;

pub(crate) const PROVIDER: &str = "withings";
pub(crate) struct Service {
    pub driver: Box<dyn CloudConnector>,
    pub redirect: url::Url,
    cipher: Aes256Gcm,
}

pub(crate) fn enabled(ctx: &AppContext) -> bool {
    let cfg = ctx.config.settings.as_ref();
    settings::flag(cfg, &["withings", "enabled"]) == Some(true)
        || (ctx.environment != loco_rs::environment::Environment::Production
            && settings::flag(cfg, &["withings", "simulator"]) == Some(true))
}

fn unavailable() -> OperationError {
    OperationError::unavailable("connected_service")
}

impl Category {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::Measurements => "measurements",
            Self::DailyActivity => "daily_activity",
            Self::Workouts => "workouts",
            Self::Intraday => "intraday",
            Self::SleepSummary => "sleep_summary",
            Self::Sleep => "sleep",
            Self::Heart => "heart",
            Self::Stetho => "stetho",
            Self::Readiness => "readiness",
            Self::Stress => "stress",
            Self::Annotations => "annotations",
        }
    }
}

impl Service {
    pub(crate) fn load(ctx: &AppContext) -> Result<Self> {
        if !enabled(ctx) {
            return Err(OperationError::NotFound);
        }
        let cfg = ctx.config.settings.as_ref();
        let field = |key: &str| settings::text(cfg, &["withings", key]).ok_or_else(unavailable);
        let simulator = settings::flag(cfg, &["withings", "simulator"]) == Some(true);
        let (id, secret) = if simulator {
            if ctx.environment == loco_rs::environment::Environment::Production {
                return Err(OperationError::Forbidden);
            }
            ("medtracker-local-client", "medtracker-local-secret")
        } else {
            (field("client_id")?, field("client_secret")?)
        };
        let redirect = url::Url::parse(field("redirect_uri")?).map_err(|_| unavailable())?;
        if redirect.path() != "/profile/connected-services/withings/callback"
            || redirect.query().is_some()
        {
            return Err(unavailable());
        }
        let port = if ctx.environment == loco_rs::environment::Environment::Test {
            u16::try_from(settings::integer(cfg, &["withings", "simulator_port"]).unwrap_or(8788))
                .map_err(|_| unavailable())?
        } else {
            8788
        };
        let driver = Withings::configure(
            id.to_owned(),
            secret.to_owned(),
            redirect.to_string(),
            simulator.then_some(port),
        )
        .map_err(|_| unavailable())?;
        let mut registry = Registry::default();
        registry
            .register(Connector::Cloud(Box::new(driver)))
            .map_err(|_| unavailable())?;
        let Some(Connector::Cloud(driver)) = registry.0.remove(PROVIDER) else {
            return Err(unavailable());
        };
        let key = hex::decode(field("key")?).map_err(|_| unavailable())?;
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| unavailable())?;
        Ok(Self {
            driver,
            redirect,
            cipher,
        })
    }

    pub(crate) fn seal<T: Serialize>(&self, context: &str, value: &T) -> Result<Vec<u8>> {
        let plaintext = serde_json::to_vec(value).map_err(|_| unavailable())?;
        let mut nonce = [0_u8; 12];
        getrandom::fill(&mut nonce).map_err(|_| unavailable())?;
        let bytes = self
            .cipher
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: &plaintext,
                    aad: context.as_bytes(),
                },
            )
            .map_err(|_| unavailable())?;
        let mut result = nonce.to_vec();
        result.extend(bytes);
        Ok(result)
    }

    pub(crate) fn open<T: DeserializeOwned>(&self, context: &str, data: &[u8]) -> Result<T> {
        let (nonce, bytes) = data.split_at_checked(12).ok_or_else(unavailable)?;
        let nonce: [u8; 12] = nonce.try_into().map_err(|_| unavailable())?;
        let plain = self
            .cipher
            .decrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: bytes,
                    aad: context.as_bytes(),
                },
            )
            .map_err(|_| OperationError::Forbidden)?;
        serde_json::from_slice(&plain).map_err(|_| unavailable())
    }

    pub(crate) async fn connect(
        &self,
        db: &DatabaseTransaction,
        person: PersonId,
        credentials: &Credentials,
        categories: &[Category],
        start_date: NaiveDate,
    ) -> Result<store::Connection> {
        if start_date > Utc::now().date_naive()
            || categories.is_empty()
            || categories
                .iter()
                .any(|c| !self.driver.categories().contains(c))
        {
            return Err(OperationError::Forbidden);
        }
        let previous = store::get_connection(db, person, PROVIDER).await?;
        let id = previous.map_or_else(Uuid::new_v4, |c| c.id);
        let connection = store::replace_connection(
            db,
            &store::Connection {
                id,
                person_id: person,
                provider: PROVIDER.to_owned(),
                external_profile_hash: profile_hash(&credentials.external_user),
                credentials: Some(self.seal(&format!("credentials:{id}"), credentials)?),
                categories: categories.iter().map(|c| c.code().to_owned()).collect(),
                start_date,
                generation: 1,
            },
        )
        .await?;
        if connection.id != id {
            return Err(OperationError::Forbidden);
        }
        store::reset_sync_state(db, id).await?;
        Ok(connection)
    }

    pub(crate) fn credentials(&self, connection: &store::Connection) -> Result<Credentials> {
        let encrypted = connection
            .credentials
            .as_deref()
            .ok_or(OperationError::Forbidden)?;
        self.open(&format!("credentials:{}", connection.id), encrypted)
    }

    pub(super) fn encode(
        &self,
        id: Uuid,
        category: Category,
        observation: Observation,
        fetched_at: DateTime<Utc>,
    ) -> Result<store::Observation> {
        let at = match &observation.content {
            Content::Measurement { observed_at, .. }
            | Content::Annotation { observed_at, .. }
            | Content::Recording { observed_at, .. } => *observed_at,
            Content::Session { start, .. } => *start,
            Content::Summary { day, .. } => {
                day.and_hms_opt(0, 0, 0).ok_or_else(unavailable)?.and_utc()
            }
            Content::Series { samples, .. } => samples.first().ok_or_else(unavailable)?.at,
        };
        let category = category.code().to_owned();
        let hash = hex::encode(Sha256::digest(
            format!("{id}:{}", observation.external_id).as_bytes(),
        ));
        let payload = self.seal(
            &format!("observation:{id}:{category}:{hash}"),
            &observation.content,
        )?;
        Ok(store::Observation {
            id: Uuid::new_v4(),
            category,
            external_id_hash: hash,
            modified: observation.revision(fetched_at),
            observed_at: at,
            payload,
        })
    }

    pub(crate) async fn history(
        &self,
        db: &DatabaseTransaction,
        id: Uuid,
        before: Option<store::HistoryCursor>,
    ) -> Result<History> {
        let mut rows = store::history(db, id, before, 26).await?;
        let more = rows.len() > 25;
        rows.truncate(25);
        let next_cursor = rows.last().filter(|_| more).map(|r| Pagination {
            before_id: Some(r.id),
            before_time: Some(r.observed_at),
        });
        let mut data = Vec::new();
        for row in rows {
            let content: Content = self.open(
                &format!("observation:{id}:{}:{}", row.category, row.external_id_hash),
                &row.payload,
            )?;
            data.push(Entry {
                id: row.id,
                category: row.category,
                observed_at: row.observed_at,
                content: content.into(),
            });
        }
        Ok(History {
            data,
            meta: Meta { next_cursor },
        })
    }
}

pub(crate) fn profile_hash(user: &str) -> String {
    hex::encode(Sha256::digest(format!("{PROVIDER}:{user}").as_bytes()))
}

pub(crate) async fn owner(db: &DatabaseTransaction, account_id: i64) -> Result<PersonId> {
    access::verify_account(db, account_id).await?;
    let person = access::person_queries::account_person(access::Actor { account_id })
        .one(db)
        .await?
        .ok_or(OperationError::Forbidden)?;
    if person.person_type != 0 || !person.has_capacity {
        return Err(OperationError::Forbidden);
    }
    Ok(PersonId::from_database(person.id))
}

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Pagination {
    before_id: Option<Uuid>,
    before_time: Option<DateTime<Utc>>,
}
impl Pagination {
    pub(crate) fn cursor(&self) -> Result<Option<store::HistoryCursor>> {
        match (self.before_id, self.before_time) {
            (Some(id), Some(observed_at)) => Ok(Some(store::HistoryCursor { id, observed_at })),
            (None, None) => Ok(None),
            _ => Err(OperationError::Validation {
                details: serde_json::json!({"cursor":"incomplete"}),
            }),
        }
    }
}
#[derive(Serialize)]
pub(crate) struct Entry {
    id: Uuid,
    category: String,
    observed_at: DateTime<Utc>,
    content: DisplayContent,
}

#[derive(Serialize)]
#[serde(untagged)]
enum DisplayContent {
    Small(Content),
    Series {
        r#type: &'static str,
        kind: String,
        unit: String,
        sample_count: usize,
        missing_count: usize,
    },
    Recording {
        r#type: &'static str,
        kind: String,
        observed_at: DateTime<Utc>,
    },
}

impl From<Content> for DisplayContent {
    fn from(value: Content) -> Self {
        match value {
            Content::Series {
                kind,
                unit,
                samples,
            } => Self::Series {
                r#type: "series",
                kind,
                unit,
                sample_count: samples.len(),
                missing_count: samples.iter().filter(|s| s.value.is_none()).count(),
            },
            Content::Recording {
                observed_at, kind, ..
            } => Self::Recording {
                r#type: "recording",
                kind,
                observed_at,
            },
            other => Self::Small(other),
        }
    }
}
#[derive(Serialize)]
struct Meta {
    next_cursor: Option<Pagination>,
}
#[derive(Serialize)]
pub(crate) struct History {
    data: Vec<Entry>,
    meta: Meta,
}
