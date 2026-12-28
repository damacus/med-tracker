#[cfg(test)]
mod simulator;
mod wire;

use std::{fmt, time::Duration};

use chrono::{DateTime, TimeDelta, Utc};
use oauth2::{
    AuthType, AuthUrl, AuthorizationCode, Client, ClientId, ClientSecret, CsrfToken,
    EndpointNotSet, EndpointSet, ExtraTokenFields, HttpRequest, HttpResponse, RedirectUrl,
    RefreshToken, RequestTokenError, Scope, StandardRevocableToken, StandardTokenResponse,
    TokenResponse, TokenUrl,
    basic::{
        BasicErrorResponse, BasicErrorResponseType, BasicRevocationErrorResponse,
        BasicTokenIntrospectionResponse, BasicTokenType,
    },
};
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::{
    Category, ConnectorError, Credentials, FetchRequest, HealthConnector, OAuthConnector, Page,
    PullConnector,
};
use wire::{DataPage, Identifier, RecordingPage, Result};

const CONFIGURATION: ConnectorError = ConnectorError::InvalidConfiguration;
const INVALID: ConnectorError = ConnectorError::InvalidResponse;
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

const CATEGORIES: &[Category] = &[
    Category::Measurements,
    Category::DailyActivity,
    Category::Workouts,
    Category::Intraday,
    Category::SleepSummary,
    Category::Sleep,
    Category::Heart,
    Category::Stetho,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum WithingsNotification {
    BodyComposition = 1,
    Temperature = 2,
    BloodPressure = 4,
    Activity = 16,
    Sleep = 44,
    Profile = 46,
    Ecg = 54,
    BloodGlucose = 58,
    Stethoscope = 61,
    HeartRateVariability = 62,
    Urine = 63,
    PulseOximetry = 64,
}

impl WithingsNotification {
    #[must_use]
    pub fn for_category(category: Category) -> &'static [Self] {
        match category {
            Category::Measurements => &[
                Self::BodyComposition,
                Self::Temperature,
                Self::BloodPressure,
                Self::BloodGlucose,
                Self::HeartRateVariability,
                Self::Urine,
                Self::PulseOximetry,
            ],
            Category::DailyActivity | Category::Workouts | Category::Intraday => &[Self::Activity],
            Category::Sleep | Category::SleepSummary => &[Self::Sleep],
            Category::Heart => &[Self::Ecg],
            Category::Stetho => &[Self::Stethoscope],
            _ => &[],
        }
    }

    #[must_use]
    pub fn categories(self) -> &'static [Category] {
        match self {
            Self::Activity => &[
                Category::DailyActivity,
                Category::Workouts,
                Category::Intraday,
            ],
            Self::Sleep => &[Category::SleepSummary, Category::Sleep],
            Self::Ecg => &[Category::Heart],
            Self::Stethoscope => &[Category::Stetho],
            Self::Profile => &[],
            _ => &[Category::Measurements],
        }
    }
}

impl TryFrom<u16> for WithingsNotification {
    type Error = ConnectorError;

    fn try_from(topic: u16) -> Result<Self> {
        match topic {
            1 => Ok(Self::BodyComposition),
            2 => Ok(Self::Temperature),
            4 => Ok(Self::BloodPressure),
            16 => Ok(Self::Activity),
            44 => Ok(Self::Sleep),
            46 => Ok(Self::Profile),
            54 => Ok(Self::Ecg),
            58 => Ok(Self::BloodGlucose),
            61 => Ok(Self::Stethoscope),
            62 => Ok(Self::HeartRateVariability),
            63 => Ok(Self::Urine),
            64 => Ok(Self::PulseOximetry),
            _ => Err(ConnectorError::Unsupported),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
struct WithingsFields {
    userid: Option<Identifier>,
}

impl ExtraTokenFields for WithingsFields {}

type WithingsToken = StandardTokenResponse<WithingsFields, BasicTokenType>;
type WithingsOAuth = Client<
    BasicErrorResponse,
    WithingsToken,
    BasicTokenIntrospectionResponse,
    StandardRevocableToken,
    BasicRevocationErrorResponse,
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointSet,
>;

pub struct Withings {
    oauth: WithingsOAuth,
    client: reqwest::Client,
    api: Url,
    simulator: bool,
}

impl Withings {
    /// Constructs the provider client and checks the configured credentials and endpoints.
    ///
    /// # Errors
    ///
    /// Returns an error if any setting is invalid or the client could not be created.
    pub fn new(
        client_id: String,
        client_secret: String,
        redirect_uri: String,
        simulator: bool,
    ) -> Result<Self> {
        Self::configure(
            client_id,
            client_secret,
            redirect_uri,
            simulator.then_some(8788),
        )
    }

    pub(super) fn configure(
        client_id: String,
        client_secret: String,
        redirect_uri: String,
        port: Option<u16>,
    ) -> Result<Self> {
        let simulator = port.is_some();
        let redirect = Url::parse(&redirect_uri).map_err(|_| CONFIGURATION)?;
        let local_redirect = simulator
            && redirect.scheme() == "http"
            && matches!(
                redirect.host_str(),
                Some("127.0.0.1" | "localhost" | "[::1]")
            );
        if client_id.trim().is_empty()
            || client_secret.trim().is_empty()
            || redirect.host_str().is_none()
            || !(redirect.scheme() == "https" || local_redirect)
            || redirect.fragment().is_some()
            || !redirect.username().is_empty()
            || redirect.password().is_some()
        {
            return Err(CONFIGURATION);
        }
        let local;
        let (authorization_base, api_base) = if let Some(port) = port {
            local = format!("http://127.0.0.1:{port}");
            (local.as_str(), local.as_str())
        } else {
            (
                "https://account.withings.com",
                "https://wbsapi.withings.net",
            )
        };
        let oauth = Client::new(ClientId::new(client_id))
            .set_client_secret(ClientSecret::new(client_secret))
            .set_auth_type(AuthType::RequestBody)
            .set_redirect_uri(RedirectUrl::new(redirect_uri).map_err(|_| CONFIGURATION)?)
            .set_auth_uri(
                AuthUrl::new(format!("{authorization_base}/oauth2_user/authorize2"))
                    .map_err(|_| CONFIGURATION)?,
            )
            .set_token_uri(
                TokenUrl::new(format!("{api_base}/v2/oauth2")).map_err(|_| CONFIGURATION)?,
            );
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|_| CONFIGURATION)?;
        let api = Url::parse(api_base).map_err(|_| CONFIGURATION)?;
        Ok(Self {
            oauth,
            client,
            api,
            simulator,
        })
    }

    /// Subscribes to one notification topic for the connected account.
    ///
    /// # Errors
    ///
    /// Returns an error if the callback URL is invalid or Withings denied the request.
    pub async fn subscribe(
        &self,
        credentials: &Credentials,
        callback: &Url,
        topic: WithingsNotification,
    ) -> Result<()> {
        self.notification(credentials, callback, topic, "subscribe")
            .await
    }

    /// Revokes the specified notification subscription.
    ///
    /// # Errors
    ///
    /// Returns an error if the callback URL is invalid or Withings denied the request.
    pub async fn revoke(
        &self,
        credentials: &Credentials,
        callback: &Url,
        topic: WithingsNotification,
    ) -> Result<()> {
        self.notification(credentials, callback, topic, "revoke")
            .await
    }

    async fn notification(
        &self,
        credentials: &Credentials,
        callback: &Url,
        topic: WithingsNotification,
        action: &str,
    ) -> Result<()> {
        let live_host = matches!(callback.host(), Some(oauth2::url::Host::Domain(domain)) if domain.contains('.') && !domain.ends_with(".localhost"));
        if callback.as_str().len() > 255
            || callback.fragment().is_some()
            || !callback.username().is_empty()
            || callback.password().is_some()
            || !(self.simulator
                && callback.scheme() == "http"
                && matches!(
                    callback.host_str(),
                    Some("127.0.0.1" | "localhost" | "[::1]")
                )
                || callback.scheme() == "https"
                    && live_host
                    && matches!(callback.port_or_known_default(), Some(80 | 443)))
        {
            return Err(CONFIGURATION);
        }
        let form = [
            ("action", action.into()),
            ("callbackurl", callback.as_str().into()),
            ("appli", (topic as u16).to_string()),
        ];
        let bytes = self
            .query("/notify", &credentials.access_token, &form)
            .await?;
        wire::ensure_success(&bytes)
    }

    async fn query(
        &self,
        path: &str,
        access_token: &str,
        params: &[(&str, String)],
    ) -> Result<Vec<u8>> {
        let url = self.api.join(path).map_err(|_| CONFIGURATION)?;
        send(self.client.post(url).bearer_auth(access_token).form(params)).await
    }

    async fn recordings(
        &self,
        path: &str,
        token: &str,
        category: Category,
        bytes: &[u8],
        offset: Option<u64>,
    ) -> Result<Page> {
        let page: RecordingPage = wire::body(bytes)?;
        let next = page
            .pagination
            .next(offset)?
            .map(|offset| offset.to_string());
        let mut observations = Vec::new();
        for entry in page.series {
            let recording = entry.into_recording(category)?;
            let form = [
                ("action", "get".into()),
                ("signalid", recording.signal_id.clone()),
            ];
            let detail = self.query(path, token, &form).await?;
            observations.extend(recording.into_observations(category, &wire::body(&detail)?)?);
        }
        Ok(Page { observations, next })
    }
}

async fn request_token(
    client: reqwest::Client,
    request: HttpRequest,
) -> std::result::Result<HttpResponse, TransportError> {
    let (parts, mut form) = request.into_parts();
    form.extend_from_slice(b"&action=requesttoken");
    let bytes = send(
        client
            .request(parts.method, parts.uri.to_string())
            .headers(parts.headers)
            .body(form),
    )
    .await
    .map_err(TransportError)?;
    let body: Box<RawValue> = wire::body(&bytes).map_err(TransportError)?;
    oauth2::http::Response::builder()
        .header(oauth2::http::header::CONTENT_TYPE, "application/json")
        .body(body.get().as_bytes().to_vec())
        .map_err(|_| TransportError(INVALID))
}

#[derive(Debug)]
struct TransportError(ConnectorError);

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Withings token transport: {:?}", self.0)
    }
}

impl std::error::Error for TransportError {}

fn token_error(error: RequestTokenError<TransportError, BasicErrorResponse>) -> ConnectorError {
    match error {
        RequestTokenError::Request(error) => error.0,
        RequestTokenError::ServerResponse(error)
            if matches!(
                error.error(),
                BasicErrorResponseType::InvalidGrant | BasicErrorResponseType::InvalidClient
            ) =>
        {
            ConnectorError::Unauthorized
        }
        _ => INVALID,
    }
}

fn credentials_from(
    token: &WithingsToken,
    previous_user: Option<&str>,
    now: DateTime<Utc>,
) -> Result<Credentials> {
    let external_user = token
        .extra_fields()
        .userid
        .as_ref()
        .map(|id| id.as_string())
        .transpose()?
        .or_else(|| previous_user.map(str::to_owned))
        .ok_or(INVALID)?;
    if previous_user.is_some_and(|previous| previous != external_user) {
        return Err(INVALID);
    }
    if token.token_type() != &BasicTokenType::Bearer {
        return Err(INVALID);
    }
    let refresh_token = token
        .refresh_token()
        .map(RefreshToken::secret)
        .filter(|secret| !secret.is_empty())
        .ok_or(INVALID)?;
    let access_token = token.access_token().secret();
    if access_token.is_empty() {
        return Err(INVALID);
    }
    let expires_in = token
        .expires_in()
        .filter(|duration| !duration.is_zero())
        .ok_or(INVALID)?;
    let expires_at = now
        .checked_add_signed(TimeDelta::from_std(expires_in).map_err(|_| INVALID)?)
        .ok_or(INVALID)?;
    Ok(Credentials {
        external_user,
        access_token: access_token.clone(),
        refresh_token: refresh_token.clone(),
        expires_at,
    })
}

async fn send(request: reqwest::RequestBuilder) -> Result<Vec<u8>> {
    let mut response = request
        .send()
        .await
        .map_err(|_| ConnectorError::Unavailable)?;
    match response.status() {
        StatusCode::UNAUTHORIZED => return Err(ConnectorError::InvalidAccessToken),
        StatusCode::FORBIDDEN => {
            return Err(ConnectorError::Unauthorized);
        }
        StatusCode::TOO_MANY_REQUESTS => return Err(ConnectorError::RateLimited),
        status if status.is_server_error() => return Err(ConnectorError::Unavailable),
        StatusCode::OK => (),
        _ => return Err(INVALID),
    }
    if response
        .content_length()
        .is_some_and(|size| size > MAX_RESPONSE_BYTES as u64)
    {
        return Err(INVALID);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| ConnectorError::Unavailable)?
    {
        if chunk.len() > MAX_RESPONSE_BYTES - bytes.len() {
            return Err(INVALID);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

impl super::CloudConnector for Withings {
    fn notifications(&self) -> Option<&dyn super::NotificationConnector> {
        Some(self)
    }
}

#[async_trait::async_trait]
impl super::NotificationConnector for Withings {
    fn profile_topic(&self) -> Option<&'static str> {
        Some("46")
    }
    fn topics(&self, category: Category) -> Vec<String> {
        WithingsNotification::for_category(category)
            .iter()
            .map(|v| (*v as u16).to_string())
            .collect()
    }

    async fn set_subscription(
        &self,
        credentials: &Credentials,
        callback: &Url,
        topic: &str,
        enabled: bool,
    ) -> Result<()> {
        let topic =
            WithingsNotification::try_from(topic.parse::<u16>().map_err(|_| CONFIGURATION)?)?;
        if enabled {
            self.subscribe(credentials, callback, topic).await
        } else {
            self.revoke(credentials, callback, topic).await
        }
    }
}

impl HealthConnector for Withings {
    fn provider(&self) -> &'static str {
        "withings"
    }

    fn categories(&self) -> &'static [Category] {
        CATEGORIES
    }
}

#[async_trait::async_trait]
impl OAuthConnector for Withings {
    fn authorize(&self, state: &str, categories: &[Category]) -> Result<String> {
        if state.is_empty() || categories.is_empty() {
            return Err(CONFIGURATION);
        }
        if categories
            .iter()
            .any(|category| !CATEGORIES.contains(category))
        {
            return Err(ConnectorError::Unsupported);
        }
        let mut scopes = Vec::new();
        if categories.iter().any(|category| {
            matches!(
                category,
                Category::Measurements | Category::Heart | Category::Stetho
            )
        }) {
            scopes.push("user.metrics");
        }
        if categories.iter().any(|category| {
            matches!(
                category,
                Category::DailyActivity
                    | Category::Workouts
                    | Category::Intraday
                    | Category::Sleep
                    | Category::SleepSummary
            )
        }) {
            scopes.push("user.activity");
        }
        scopes.push("user.info");
        let (url, _) = self
            .oauth
            .authorize_url(|| CsrfToken::new(state.into()))
            .add_scope(Scope::new(scopes.join(",")))
            .url();
        Ok(url.into())
    }

    async fn exchange(&self, code: &str) -> Result<Credentials> {
        if code.is_empty() {
            return Err(ConnectorError::Unauthorized);
        }
        let now = Utc::now();
        let client = self.client.clone();
        let token = self
            .oauth
            .exchange_code(AuthorizationCode::new(code.into()))
            .request_async(&move |request| request_token(client.clone(), request))
            .await
            .map_err(token_error)?;
        credentials_from(&token, None, now)
    }

    async fn refresh(&self, credentials: &Credentials) -> Result<Credentials> {
        let now = Utc::now();
        let client = self.client.clone();
        let refresh = RefreshToken::new(credentials.refresh_token.clone());
        let token = self
            .oauth
            .exchange_refresh_token(&refresh)
            .request_async(&move |request| request_token(client.clone(), request))
            .await
            .map_err(token_error)?;
        credentials_from(&token, Some(&credentials.external_user), now)
    }
}

#[async_trait::async_trait]
impl PullConnector for Withings {
    async fn fetch(&self, credentials: &Credentials, request: &FetchRequest) -> Result<Page> {
        let query = Query::new(request)?;
        let response = self
            .query(query.path, &credentials.access_token, &query.params)
            .await?;
        let mut page = match request.category {
            Category::Heart | Category::Stetho => {
                let mut page = self
                    .recordings(
                        query.path,
                        &credentials.access_token,
                        request.category,
                        &response,
                        query.offset,
                    )
                    .await?;
                let (start, _) = range_cursor(request)?;
                page.next = page
                    .next
                    .map(|offset| format!("{}:{offset}", start.timestamp()));
                page
            }
            _ => decode_page(request, &response)?,
        };
        if let Some(next_start) = query.next_start.filter(|_| page.next.is_none()) {
            page.next = Some(format!("{next_start}:"));
        }
        Ok(page)
    }
}

struct Query {
    path: &'static str,
    params: Vec<(&'static str, String)>,
    offset: Option<u64>,
    next_start: Option<i64>,
}

impl Query {
    fn new(request: &FetchRequest) -> Result<Self> {
        let (path, action) = match request.category {
            Category::Measurements => ("/measure", "getmeas"),
            Category::DailyActivity => ("/v2/measure", "getactivity"),
            Category::Workouts => ("/v2/measure", "getworkouts"),
            Category::Intraday => ("/v2/measure", "getintradayactivity"),
            Category::SleepSummary => ("/v2/sleep", "getsummary"),
            Category::Sleep => ("/v2/sleep", "get"),
            Category::Heart => ("/v2/heart", "list"),
            Category::Stetho => ("/v2/stetho", "list"),
            _ => return Err(ConnectorError::Unsupported),
        };
        let mut params = vec![("action", action.into())];
        let (start, offset) = range_cursor(request)?;
        if request.category == Category::Measurements {
            params.push(("category", "1".into()));
        }
        if let Some(offset) = offset {
            params.push(("offset", offset.to_string()));
        }
        if request.category == Category::Sleep {
            params.push(("data_fields", "hr,rr,snoring,sdnn_1,rmssd,hrv_quality,mvt_score,chest_movement_rate,withings_index,breathing_sounds".into()));
        }
        let mut next_start = None;
        match request.category {
            Category::DailyActivity | Category::Workouts | Category::SleepSummary => {
                if let Some(since) = request.modified_since {
                    params.push(("lastupdate", since.timestamp().to_string()));
                } else {
                    params.push(("startdateymd", start.date_naive().to_string()));
                    params.push(("enddateymd", request.end.date_naive().to_string()));
                }
            }
            Category::Measurements if request.modified_since.is_some() => {
                if let Some(since) = request.modified_since {
                    params.push(("lastupdate", since.timestamp().to_string()));
                }
            }
            Category::Intraday | Category::Sleep => {
                let end = request.end.timestamp().min(start.timestamp() + 86_399);
                if end < request.end.timestamp() {
                    next_start = Some(end + 1);
                }
                params.push(("startdate", start.timestamp().to_string()));
                params.push(("enddate", end.to_string()));
            }
            _ => {
                params.push(("startdate", start.timestamp().to_string()));
                params.push(("enddate", request.end.timestamp().to_string()));
            }
        }
        Ok(Self {
            path,
            params,
            offset,
            next_start,
        })
    }
}

fn range_cursor(request: &FetchRequest) -> Result<(DateTime<Utc>, Option<u64>)> {
    if request.end < request.start {
        return Err(CONFIGURATION);
    }
    let Some(cursor) = &request.cursor else {
        return Ok((request.start, None));
    };
    if matches!(request.category, Category::Sleep | Category::Intraday)
        || (matches!(request.category, Category::Heart | Category::Stetho) && cursor.contains(':'))
    {
        let (start, offset) = cursor.split_once(':').ok_or(CONFIGURATION)?;
        let start = wire::stamp(start.parse().map_err(|_| CONFIGURATION)?)?;
        if start.timestamp() < request.start.timestamp() || start > request.end {
            return Err(CONFIGURATION);
        }
        let offset = if offset.is_empty() {
            None
        } else {
            Some(offset.parse().map_err(|_| CONFIGURATION)?)
        };
        return Ok((start, offset));
    }
    Ok((
        request.start,
        Some(cursor.parse().map_err(|_| CONFIGURATION)?),
    ))
}

fn decode_page(request: &FetchRequest, bytes: &[u8]) -> Result<Page> {
    let (window, offset) = range_cursor(request)?;
    let mut page: DataPage = wire::body(bytes)?;
    let more = std::mem::take(&mut page.pagination).next(offset)?;
    let observations = page.into_observations(request.category)?;
    let next = if matches!(request.category, Category::Sleep | Category::Intraday) {
        more.map(|next| format!("{}:{next}", window.timestamp()))
    } else {
        more.map(|next| next.to_string())
    };
    Ok(Page { observations, next })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::connected_services::Content;
    use sea_orm::prelude::Decimal;

    #[test]
    fn withings_authorization_url_uses_requested_scopes_and_preserves_state() {
        let driver = Withings::new(
            "sim-client".into(),
            "sim-secret".into(),
            "https://medtracker.example/callback".into(),
            true,
        )
        .expect("simulator client settings");
        let url = driver
            .authorize("attempt+bytes", &[Category::Measurements, Category::Sleep])
            .expect("authorization URL");
        let url = reqwest::Url::parse(&url).expect("valid URL");
        let params: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(url.host_str(), Some("127.0.0.1"));
        assert_eq!(url.path(), "/oauth2_user/authorize2");
        assert_eq!(
            params.get("scope").map(|value| value.as_ref()),
            Some("user.metrics,user.activity,user.info")
        );
        assert_eq!(
            params.get("state").map(|value| value.as_ref()),
            Some("attempt+bytes")
        );
        assert_eq!(
            params.get("response_type").map(|value| value.as_ref()),
            Some("code")
        );
    }

    #[test]
    fn withings_measurement_page_groups_components_and_keeps_provider_cursor() {
        let request = FetchRequest {
            category: Category::Measurements,
            start: DateTime::<Utc>::from_timestamp(1_700_000_000, 0).expect("start time"),
            end: DateTime::<Utc>::from_timestamp(1_700_086_400, 0).expect("end time"),
            modified_since: None,
            cursor: None,
        };
        let page = decode_page(
            &request,
            br#"{"status":0,"body":{"more":1,"offset":23,"measuregrps":[
                {"grpid":9001,"date":1700000000,"modified":1700000100,"category":1,
                 "measures":[{"type":10,"value":121,"unit":0},{"type":9,"value":805,"unit":-1}]}
            ]}}"#,
        )
        .expect("valid measurement page");
        assert_eq!(page.next.as_deref(), Some("23"));
        let [observation] = page.observations.as_slice() else {
            panic!("expected one provider group");
        };
        assert_eq!(observation.external_id, "9001");
        assert_eq!(
            observation.modified.expect("provider revision").timestamp(),
            1_700_000_100
        );
        let Content::Measurement {
            observed_at,
            components,
        } = &observation.content
        else {
            panic!("expected a measurement");
        };
        assert_eq!(observed_at.timestamp(), 1_700_000_000);
        assert_eq!(components.len(), 2);
        assert_eq!(components[1].value, Decimal::new(805, 1));
        assert_eq!(components[1].unit, "mmHg");
    }

    #[test]
    fn withings_sleep_stage_and_sensor_samples_use_stable_ids() {
        let start = DateTime::<Utc>::from_timestamp(1_700_000_000, 0).expect("start");
        let request = FetchRequest {
            category: Category::Sleep,
            start,
            end: start + TimeDelta::hours(32),
            modified_since: None,
            cursor: None,
        };
        let query = Query::new(&request).expect("range split");
        assert_eq!(query.next_start, Some(1_700_086_400));
        assert!(query.params.contains(&("enddate", "1700086399".into())));
        let page = decode_page(&request, br#"{"status":0,"body":{"more":true,"offset":8,"series":[
            {"startdate":1700000000,"enddate":1700000060,"model":"ScanWatch","model_id":94,"state":3,
             "rmssd":{"1700000001":42.185965989591111,"1700000002":null}}
        ]}}"#).expect("sleep page");
        assert_eq!(page.next.as_deref(), Some("1700000000:8"));
        let [stage, variability] = page.observations.as_slice() else {
            panic!("expected a stage and its samples");
        };
        assert!(matches!(&stage.content, Content::Session {kind, ..} if kind == "sleep_stage.3"));
        assert!(
            matches!(&variability.content, Content::Series {kind, unit, samples}
            if kind == "rmssd" && unit == "ms" && samples.len() == 2
                && samples[0].value == Some(Decimal::new(42_185_965_989_591_111, 15))
                && samples[1].value.is_none())
        );
    }

    #[test]
    fn withings_daily_activity_preserves_decimal_lexeme_and_provider_errors() {
        let start = DateTime::<Utc>::from_timestamp(1_700_000_000, 0).expect("start");
        let request = FetchRequest {
            category: Category::DailyActivity,
            start,
            end: start + TimeDelta::days(2),
            modified_since: Some(start + TimeDelta::days(1)),
            cursor: None,
        };
        let query = Query::new(&request).expect("incremental range");
        assert_eq!(
            query.params,
            [
                ("action", "getactivity".into()),
                ("lastupdate", "1700086400".into())
            ]
        );
        let page = decode_page(&request, br#"{"status":0,"body":{"activities":[
            {"date":"2023-11-15","distance":123.456789012345678,"steps":320,"timezone":"Europe/London"}
        ]}}"#).expect("daily page");
        assert_eq!(page.observations[0].modified, None);
        assert_eq!(page.observations[0].revision(request.end), request.end);
        let dated = decode_page(&request, br#"{"status":0,"body":{"activities":[{"date":"2023-11-15","steps":320,"modified":1700086500}]}}"#).expect("dated totals");
        assert_eq!(
            dated.observations[0].revision(request.end).timestamp(),
            1_700_086_500
        );
        let mut later = request.clone();
        later.end += TimeDelta::hours(1);
        let update = decode_page(
            &later,
            br#"{"status":0,"body":{"activities":[{"date":"2023-11-15","steps":520}]}}"#,
        )
        .expect("updated totals");
        assert_eq!(
            update.observations[0].external_id,
            page.observations[0].external_id
        );
        assert!(
            update.observations[0].revision(later.end) > page.observations[0].revision(request.end)
        );
        assert!(matches!(page.observations.as_slice(), [observation]
            if matches!(&observation.content, Content::Summary { metrics, .. }
                if metrics[0].value == Decimal::new(123_456_789_012_345_678, 15)
                    && metrics[0].unit == "m")));
        assert!(matches!(
            decode_page(&request, br#"{"status":601}"#),
            Err(ConnectorError::RateLimited)
        ));
        assert!(matches!(
            decode_page(&request, br#"{"status":401}"#),
            Err(ConnectorError::InvalidAccessToken)
        ));
        assert!(matches!(
            decode_page(&request, br#"{"status":403}"#),
            Err(ConnectorError::Unauthorized)
        ));
    }

    #[tokio::test]
    async fn withings_token_exchange_and_refresh_follow_provider_wire_protocol() {
        use axum::{Router, extract::RawForm, routing::post};

        let app = Router::new().route(
            "/v2/oauth2",
            post(|RawForm(form): RawForm| async move {
                let params: std::collections::HashMap<_, _> =
                    oauth2::url::form_urlencoded::parse(&form).collect();
                assert_eq!(params["action"], "requesttoken");
                assert_eq!(params["client_id"], "sim-client");
                assert_eq!(params["client_secret"], "sim-secret");
                let (user, refresh) = match params["grant_type"].as_ref() {
                    "authorization_code" => {
                        assert_eq!(params["code"], "fake+code");
                        assert_eq!(
                            params["redirect_uri"],
                            "https://medtracker.example/callback"
                        );
                        (7001, "sim-refresh")
                    }
                    "refresh_token" => {
                        assert_eq!(params["refresh_token"], "sim-refresh");
                        (7001, "sim-rotated")
                    }
                    operation => panic!("unexpected grant type {operation}"),
                };
                axum::Json(serde_json::json!({"status":0,"body":{
                    "userid":user,"access_token":"sim-access","refresh_token":refresh,
                    "expires_in":10800,"token_type":"Bearer","scope":"user.metrics,user.activity"
                }}))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("loopback port");
        let endpoint = format!(
            "http://{}/v2/oauth2",
            listener.local_addr().expect("address")
        );
        let server = tokio::spawn(async move { axum::serve(listener, app).await });
        let mut driver = Withings::new(
            "sim-client".into(),
            "sim-secret".into(),
            "https://medtracker.example/callback".into(),
            true,
        )
        .expect("client");
        driver.oauth = driver
            .oauth
            .set_token_uri(TokenUrl::new(endpoint).expect("token URL"));
        let credentials = driver.exchange("fake+code").await.expect("token exchanged");
        assert_eq!(credentials.external_user, "7001");
        assert_eq!(credentials.refresh_token, "sim-refresh");
        let renewed = driver.refresh(&credentials).await.expect("token refreshed");
        assert_eq!(renewed.external_user, credentials.external_user);
        assert_eq!(renewed.refresh_token, "sim-rotated");
        assert!(renewed.expires_at > Utc::now());
        server.abort();
    }
}
