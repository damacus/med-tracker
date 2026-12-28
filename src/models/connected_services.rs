use chrono::{DateTime, NaiveDate, Utc};
use sea_orm::prelude::Decimal;
use serde::{Deserialize, Serialize};

pub(crate) mod service;
pub(crate) mod store;
pub mod withings;
pub(crate) mod worker;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Measurements,
    DailyActivity,
    Workouts,
    Intraday,
    SleepSummary,
    Sleep,
    Heart,
    Stetho,
    Readiness,
    Stress,
    Annotations,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metric {
    pub code: String,
    pub value: Decimal,
    pub unit: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    pub at: DateTime<Utc>,
    pub value: Option<Decimal>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Content {
    Measurement {
        observed_at: DateTime<Utc>,
        components: Vec<Metric>,
    },
    Summary {
        day: NaiveDate,
        metrics: Vec<Metric>,
    },
    Session {
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        kind: String,
        metrics: Vec<Metric>,
    },
    Series {
        kind: String,
        unit: String,
        samples: Vec<Sample>,
    },
    Recording {
        observed_at: DateTime<Utc>,
        kind: String,
        data: Vec<u8>,
    },
    Annotation {
        observed_at: DateTime<Utc>,
        text: String,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    pub external_id: String,
    pub modified: Option<DateTime<Utc>>,
    pub content: Content,
}

impl Observation {
    pub(crate) fn revision(&self, fetched_at: DateTime<Utc>) -> DateTime<Utc> {
        self.modified.unwrap_or(fetched_at)
    }
}

#[derive(Serialize, Deserialize)]
pub struct Credentials {
    pub external_user: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug)]
pub struct Page {
    pub observations: Vec<Observation>,
    pub next: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FetchRequest {
    pub category: Category,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub modified_since: Option<DateTime<Utc>>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectorError {
    InvalidResponse,
    Unavailable,
    Unauthorized,
    InvalidAccessToken,
    RateLimited,
    InvalidConfiguration,
    Unsupported,
}

pub trait HealthConnector: Send + Sync {
    fn provider(&self) -> &'static str;
    fn categories(&self) -> &'static [Category];
}

pub trait CloudConnector: OAuthConnector + PullConnector {
    fn notifications(&self) -> Option<&dyn NotificationConnector> {
        None
    }
}

#[async_trait::async_trait]
pub trait NotificationConnector: Send + Sync {
    fn profile_topic(&self) -> Option<&'static str> {
        None
    }
    fn topics(&self, category: Category) -> Vec<String>;
    async fn set_subscription(
        &self,
        credentials: &Credentials,
        callback: &url::Url,
        topic: &str,
        enabled: bool,
    ) -> Result<(), ConnectorError>;
}

pub enum Connector {
    Cloud(Box<dyn CloudConnector>),
    Device(Box<dyn HealthConnector>),
}

impl Connector {
    fn metadata(&self) -> &dyn HealthConnector {
        match self {
            Self::Cloud(c) => c.as_ref(),
            Self::Device(c) => c.as_ref(),
        }
    }

    #[must_use]
    pub fn cloud(&self) -> Option<&dyn CloudConnector> {
        if let Self::Cloud(c) = self {
            Some(c.as_ref())
        } else {
            None
        }
    }

    #[must_use]
    pub fn supports(&self, category: Category) -> bool {
        self.metadata().categories().contains(&category)
    }
}

#[derive(Default)]
pub struct Registry(std::collections::HashMap<&'static str, Connector>);

impl Registry {
    /// # Errors
    /// Rejects unnamed, empty or duplicate providers.
    pub fn register(&mut self, connector: Connector) -> Result<(), ConnectorError> {
        let metadata = connector.metadata();
        let key = metadata.provider();
        if key.is_empty() || metadata.categories().is_empty() || self.0.contains_key(key) {
            return Err(ConnectorError::InvalidConfiguration);
        }
        self.0.insert(key, connector);
        Ok(())
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Connector> {
        self.0.get(key)
    }
}

#[async_trait::async_trait]
pub trait OAuthConnector: HealthConnector {
    fn authorize(&self, state: &str, categories: &[Category]) -> Result<String, ConnectorError>;
    async fn exchange(&self, code: &str) -> Result<Credentials, ConnectorError>;
    async fn refresh(&self, credentials: &Credentials) -> Result<Credentials, ConnectorError>;
}

#[async_trait::async_trait]
pub trait PullConnector: HealthConnector {
    async fn fetch(
        &self,
        credentials: &Credentials,
        request: &FetchRequest,
    ) -> Result<Page, ConnectorError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Device;
    impl HealthConnector for Device {
        fn provider(&self) -> &'static str {
            "synthetic"
        }
        fn categories(&self) -> &'static [Category] {
            &[
                Category::Readiness,
                Category::Sleep,
                Category::Stress,
                Category::Annotations,
            ]
        }
    }

    #[test]
    fn connected_services_device_can_supply_relative_metrics_and_distinct_intervals() {
        let mut registry = Registry::default();
        registry
            .register(Connector::Device(Box::new(Device)))
            .unwrap();
        assert!(
            registry
                .register(Connector::Device(Box::new(Device)))
                .is_err()
        );
        assert!(registry.get("withings").is_none());
        let device = registry.get("synthetic").unwrap();
        assert!(device.cloud().is_none());
        assert!(device.supports(Category::Readiness));
        assert!(!device.supports(Category::Measurements));
        let start = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let end = start + chrono::Duration::hours(7);
        let items = [
            Content::Summary {
                day: start.date_naive(),
                metrics: vec![
                    Metric {
                        code: "readiness".into(),
                        unit: "score".into(),
                        value: Decimal::new(73, 0),
                    },
                    Metric {
                        code: "rest_contributor".into(),
                        unit: "score".into(),
                        value: Decimal::new(84, 0),
                    },
                    Metric {
                        code: "temperature_deviation_from_baseline".into(),
                        unit: "°C".into(),
                        value: Decimal::new(-25, 2),
                    },
                ],
            },
            Content::Session {
                start,
                end,
                kind: "sleep".into(),
                metrics: vec![],
            },
            Content::Session {
                start: end,
                end: end + chrono::Duration::minutes(15),
                kind: "nap".into(),
                metrics: vec![],
            },
            Content::Annotation {
                observed_at: start,
                text: "Training".into(),
            },
        ];
        let encoded = serde_json::to_vec(&items).unwrap();
        assert_eq!(
            serde_json::from_slice::<Vec<Content>>(&encoded).unwrap(),
            items
        );
    }
    #[test]
    fn connected_services_preserve_exact_and_missing_samples() {
        let timestamp = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let series = Content::Series {
            kind: "heart_rate_variability".into(),
            unit: "ms".into(),
            samples: vec![
                Sample {
                    at: timestamp,
                    value: None,
                },
                Sample {
                    at: timestamp + chrono::Duration::seconds(30),
                    value: Some(Decimal::new(12345, 3)),
                },
            ],
        };
        let bytes = serde_json::to_vec(&series).unwrap();
        assert_eq!(serde_json::from_slice::<Content>(&bytes).unwrap(), series);
    }
}
