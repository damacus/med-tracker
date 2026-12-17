use crate::models::care::treatment_command::DoseCycle;
use crate::models::{
    access::{self, HouseholdScope, PersonAccess, TenantTransaction},
    entities::{household, version},
    errors::OperationError,
};
use crate::views::ai_suggestions::{
    DoseSuggestion, Evidence, MedicationFields, Source, Suggestion,
};
use chrono::Utc;
use regex::Regex;
use scraper::{Html, Selector};
use sea_orm::{
    ActiveModelTrait, DatabaseConnection, EntityTrait, QuerySelect, Set, prelude::Decimal,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use url::Url;

const INSTRUCTIONS: &str = "Draft medication onboarding fields only from the fetched source text provided. Return JSON with medication, doses, sources, and errors. Do not guess dose guidance or cite unfetched URLs.";
const IDENTITY_FIELDS: &[&str] = &[
    "name",
    "barcode",
    "dmd_code",
    "dmd_system",
    "dmd_concept_class",
    "category",
    "description",
];

#[derive(Deserialize)]
struct SourceConfig {
    sources: Vec<TrustedSource>,
}

#[derive(Deserialize)]
struct TrustedSource {
    domains: Vec<String>,
    path_patterns: Vec<String>,
    #[serde(default)]
    seed_urls: Vec<SeedUrl>,
}

#[derive(Deserialize)]
struct SeedUrl {
    url: String,
    keywords: Vec<String>,
}

#[derive(Clone)]
struct FetchedSource {
    url: String,
    title: String,
    text: String,
}

pub(crate) struct ProviderConfig {
    pub(crate) provider: Provider,
    pub(crate) model: String,
    key: String,
    base: Url,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Provider {
    OpenAi,
    Anthropic,
    Gemini,
    OpenRouter,
}

impl Provider {
    fn name(&self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::OpenRouter => "openrouter",
        }
    }

    fn key_setting(&self) -> &'static str {
        match self {
            Self::OpenAi => "openai_api_key",
            Self::Anthropic => "anthropic_api_key",
            Self::Gemini => "gemini_api_key",
            Self::OpenRouter => "openrouter_api_key",
        }
    }

    fn default_base(&self) -> &'static str {
        match self {
            Self::OpenAi => "https://api.openai.com/v1/",
            Self::Anthropic => "https://api.anthropic.com/v1/",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta/",
            Self::OpenRouter => "https://openrouter.ai/api/v1/",
        }
    }

    fn model_matches(&self, model: &str) -> bool {
        match self {
            Self::OpenAi => {
                model.starts_with("gpt-")
                    || model.starts_with("o1")
                    || model.starts_with("o3")
                    || model.starts_with("o4")
            }
            Self::Anthropic => model.starts_with("claude-"),
            Self::Gemini => model.starts_with("gemini-"),
            Self::OpenRouter => model.contains('/') && !model.starts_with('/'),
        }
    }
}

fn setting<'a>(settings: Option<&'a Value>, key: &str) -> Option<&'a str> {
    settings?
        .get("ai_medication_help")?
        .get(key)?
        .as_str()
        .filter(|value| !value.trim().is_empty())
}

pub(crate) fn section_enabled(settings: Option<&Value>, section: &str) -> bool {
    match settings
        .and_then(|settings| settings.get(section))
        .and_then(|section| section.get("enabled"))
    {
        Some(Value::Bool(enabled)) => *enabled,
        Some(Value::String(value)) => {
            ["1", "true", "yes", "on"].contains(&value.to_ascii_lowercase().as_str())
        }
        _ => false,
    }
}

pub(crate) fn configured_provider(
    settings: Option<&Value>,
) -> Result<ProviderConfig, &'static str> {
    let selector = setting(settings, "provider").map(str::to_owned);
    let settings_key = setting(settings, "api_key").map(str::to_owned);
    let mut provided: Vec<Provider> = [
        Provider::OpenAi,
        Provider::Anthropic,
        Provider::Gemini,
        Provider::OpenRouter,
    ]
    .into_iter()
    .filter(|provider| setting(settings, provider.key_setting()).is_some())
    .collect();
    if let (Some(selector), Some(_)) = (&selector, &settings_key)
        && let Some(provider) = [
            Provider::OpenAi,
            Provider::Anthropic,
            Provider::Gemini,
            Provider::OpenRouter,
        ]
        .into_iter()
        .find(|provider| provider.name() == *selector)
        && !provided.contains(&provider)
    {
        provided.push(provider);
    }
    if provided.is_empty() {
        return Err("ruby_llm_unconfigured");
    }
    let model = setting(settings, "model")
        .map(str::to_owned)
        .ok_or("ruby_llm_unconfigured")?;
    let provider = match selector {
        Some(selector) => provided
            .into_iter()
            .find(|provider| provider.name() == selector)
            .ok_or("provider_configuration_error")?,
        None => {
            if provided.len() != 1 {
                return Err("provider_configuration_error");
            }
            provided
                .into_iter()
                .next()
                .ok_or("provider_configuration_error")?
        }
    };
    if !provider.model_matches(&model) {
        return Err("provider_configuration_error");
    }
    let key = settings_key
        .or_else(|| setting(settings, provider.key_setting()).map(str::to_owned))
        .ok_or("provider_configuration_error")?;
    let base = setting(settings, "api_base_url")
        .map(str::to_owned)
        .unwrap_or_else(|| provider.default_base().to_owned());
    let mut base = configured_url(&base, true).ok_or("provider_configuration_error")?;
    if base.scheme() == "http" && base.host_str() != Some("127.0.0.1") {
        return Err("provider_configuration_error");
    }
    if !base.path().ends_with('/') {
        let path = format!("{}/", base.path());
        base.set_path(&path);
    }
    Ok(ProviderConfig {
        provider,
        model,
        key,
        base,
    })
}

fn http_client(timeout_seconds: u64) -> Result<reqwest::Client, ()> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_seconds))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
        .map_err(|_| ())
}

fn configured_url(value: &str, allow_loopback_http: bool) -> Option<Url> {
    let url = Url::parse(value).ok()?;
    if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return None;
    }
    let loopback =
        allow_loopback_http && url.scheme() == "http" && url.host_str() == Some("127.0.0.1");
    if url.scheme() != "https" && !loopback {
        return None;
    }
    Some(url)
}

async fn bounded_json(mut response: reqwest::Response) -> Option<Value> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len().checked_add(chunk.len())? > 100_000 {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).ok()
}

fn empty_draft(error: &str) -> Suggestion {
    Suggestion {
        errors: vec![error.to_owned()],
        ..Suggestion::default()
    }
}

pub fn parse_identity(body: &[u8]) -> Option<Value> {
    let value: Value = if body.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(body).ok()?
    };
    let object = value.as_object()?;
    if object.keys().any(|key| key != "medication") {
        return None;
    }
    let Some(medication) = object.get("medication") else {
        return Some(json!({}));
    };
    let medication = medication.as_object()?;
    if medication
        .keys()
        .any(|key| !IDENTITY_FIELDS.contains(&key.as_str()))
        || medication.values().any(|value| !value.is_string())
    {
        return None;
    }
    Some(Value::Object(medication.clone()))
}

fn source_config() -> Option<SourceConfig> {
    serde_yaml_ng::from_str(include_str!(
        "../../../assets/catalogue/ai_medication_sources.yml"
    ))
    .ok()
}

fn allowed_source(url: &str, config: &SourceConfig) -> bool {
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    if url.scheme() != "https"
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    config.sources.iter().any(|source| {
        source.domains.iter().any(|domain| {
            host.eq_ignore_ascii_case(domain)
                || host
                    .to_ascii_lowercase()
                    .ends_with(&format!(".{}", domain.to_ascii_lowercase()))
        }) && source
            .path_patterns
            .iter()
            .any(|pattern| Regex::new(pattern).is_ok_and(|pattern| pattern.is_match(url.path())))
    })
}

fn query_tokens(value: &str) -> HashSet<String> {
    value
        .to_ascii_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| token.len() >= 3)
        .map(str::to_owned)
        .collect()
}

fn matching_seeds(identity: &Value, config: &SourceConfig) -> Vec<String> {
    let query = identity
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let tokens = query_tokens(query);
    config
        .sources
        .iter()
        .flat_map(|source| &source.seed_urls)
        .filter(|seed| {
            seed.keywords
                .iter()
                .any(|keyword| !query_tokens(keyword).is_disjoint(&tokens))
        })
        .filter(|seed| allowed_source(&seed.url, config))
        .map(|seed| seed.url.clone())
        .take(3)
        .collect()
}

fn source_proxy_url(original: &str, proxy: &str) -> Result<Url, ()> {
    let mut proxy = configured_url(proxy, true).ok_or(())?;
    if proxy.host_str() != Some("127.0.0.1") || proxy.path() != "/" || proxy.query().is_some() {
        return Err(());
    }
    proxy.set_path("/fetch");
    proxy.query_pairs_mut().append_pair("url", original);
    Ok(proxy)
}

async fn fetch_source(
    client: &reqwest::Client,
    source_url: &str,
    proxy_origin: Option<&str>,
) -> Option<FetchedSource> {
    let request_url = if let Some(proxy) = proxy_origin {
        source_proxy_url(source_url, proxy).ok()?
    } else {
        Url::parse(source_url).ok()?
    };
    let host = request_url.host_str().unwrap_or_default().to_owned();
    let mut response = crate::telemetry::units::send(client.get(request_url), &host, "GET")
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > 100_000 {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    let html = String::from_utf8(bytes).ok()?;
    let parsed = Html::parse_document(&html);
    let title = Selector::parse("title")
        .ok()
        .and_then(|selector| parsed.select(&selector).next())
        .map(|element| element.text().collect::<Vec<_>>().join(" "))
        .unwrap_or_default();
    let text = Selector::parse("body")
        .ok()
        .and_then(|selector| parsed.select(&selector).next())
        .map(|element| element.text().collect::<Vec<_>>().join(" "))
        .unwrap_or_default();
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = text.chars().take(30_000).collect::<String>();
    if title.is_empty() || text.is_empty() {
        return None;
    }
    Some(FetchedSource {
        url: source_url.to_owned(),
        title,
        text,
    })
}

pub(crate) async fn call_provider_with_instructions(
    config: &ProviderConfig,
    instructions: &str,
    prompt: &str,
) -> Result<String, ()> {
    let client = http_client(10)?;
    let (path, request) = match config.provider {
        Provider::OpenAi | Provider::OpenRouter => {
            let path = "chat/completions".to_owned();
            let body = json!({"model": config.model, "messages": [{"role":"system","content": instructions},{"role":"user","content":prompt}]});
            (path, body)
        }
        Provider::Anthropic => {
            let path = "messages".to_owned();
            let body = json!({"model": config.model, "max_tokens": 1024, "system": instructions, "messages":[{"role":"user","content":prompt}]});
            (path, body)
        }
        Provider::Gemini => {
            let path = format!("models/{}:generateContent", config.model);
            let body = json!({"systemInstruction":{"parts":[{"text":instructions}]},"contents":[{"parts":[{"text":prompt}]}],"generationConfig":{"responseMimeType":"application/json"}});
            (path, body)
        }
    };
    let url = config.base.join(&path).map_err(|_| ())?;
    let host = url.host_str().unwrap_or_default().to_owned();
    let mut request = client.post(url).json(&request);
    request = match config.provider {
        Provider::OpenAi | Provider::OpenRouter => request.bearer_auth(&config.key),
        Provider::Anthropic => request
            .header("x-api-key", &config.key)
            .header("anthropic-version", "2023-06-01"),
        Provider::Gemini => request.header("x-goog-api-key", &config.key),
    };
    let response = crate::telemetry::units::send(request, &host, "POST")
        .await
        .map_err(|_| ())?;
    if !response.status().is_success() {
        return Err(());
    }
    let body = bounded_json(response).await.ok_or(())?;
    let content = match config.provider {
        Provider::OpenAi | Provider::OpenRouter => body
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str),
        Provider::Anthropic => body.pointer("/content/0/text").and_then(Value::as_str),
        Provider::Gemini => body
            .pointer("/candidates/0/content/parts/0/text")
            .and_then(Value::as_str),
    };
    content.map(str::to_owned).ok_or(())
}

async fn call_provider(config: &ProviderConfig, prompt: &str) -> Result<String, ()> {
    call_provider_with_instructions(config, INSTRUCTIONS, prompt).await
}

fn candidate_urls(content: &str, config: &SourceConfig) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<Value>(content) else {
        return vec![];
    };
    value
        .get("candidate_urls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|url| allowed_source(url, config))
        .map(str::to_owned)
        .take(3)
        .collect()
}

fn decimal_string(value: &Value, positive: bool) -> Option<String> {
    let raw = value
        .as_str()
        .map(str::trim)
        .map(str::to_owned)
        .or_else(|| value.as_number().map(ToString::to_string))?;
    let decimal = raw.parse::<Decimal>().ok()?;
    if positive && decimal <= Decimal::ZERO || !positive && decimal < Decimal::ZERO {
        return None;
    }
    Some(decimal.normalize().to_string())
}

fn positive_integer(value: &Value) -> Option<u64> {
    let raw = value
        .as_str()
        .map(str::to_owned)
        .or_else(|| value.as_number().map(ToString::to_string))?;
    if !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u64>().ok().filter(|value| *value > 0)
}

fn validated_draft(content: &str, fetched: &[FetchedSource]) -> Suggestion {
    let Ok(raw) = serde_json::from_str::<Value>(content) else {
        return empty_draft("invalid_model_response");
    };
    let Some(raw) = raw.as_object() else {
        return empty_draft("invalid_model_response");
    };
    let fetched_by_url = fetched
        .iter()
        .map(|source| (source.url.as_str(), source))
        .collect::<std::collections::HashMap<_, _>>();
    let sources = raw
        .get("sources")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|source| {
            let url = source.get("url")?.as_str()?;
            let fetched = fetched_by_url.get(url)?;
            Some(Source {
                url: url.to_owned(),
                title: fetched.title.clone(),
            })
        })
        .collect::<Vec<_>>();
    if sources.is_empty() {
        return empty_draft("trusted_source_unavailable");
    }
    let medication = raw
        .get("medication")
        .and_then(Value::as_object)
        .map(|medication| {
            let field = |name| medication.get(name).and_then(Value::as_str);
            let supported = |name| {
                field(name)
                    .filter(|value| {
                        fetched.iter().any(|source| {
                            source
                                .text
                                .to_ascii_lowercase()
                                .contains(&value.to_ascii_lowercase())
                        })
                    })
                    .map(str::to_owned)
            };
            MedicationFields {
                name: field("name").map(str::to_owned),
                category: supported("category"),
                description: supported("description"),
                warnings: supported("warnings"),
            }
        })
        .unwrap_or_default();
    let doses = raw
        .get("doses")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|dose| {
            let dose = dose.as_object()?;
            let amount = decimal_string(dose.get("amount")?, true)?;
            let unit = dose.get("unit")?.as_str()?;
            if ![
                "tablet", "capsule", "gummy", "mg", "ml", "g", "mcg", "IU", "spray", "drop",
                "sachet", "pad",
            ]
            .contains(&unit)
            {
                return None;
            }
            let max_doses = positive_integer(dose.get("default_max_daily_doses")?)?;
            let min_hours = decimal_string(dose.get("default_min_hours_between_doses")?, false)?;
            let cycle = DoseCycle::parse(dose.get("default_dose_cycle")?.as_str()?)?;
            let evidence = dose.get("evidence")?.as_object()?;
            let url = evidence.get("url")?.as_str()?;
            let source = fetched_by_url.get(url)?;
            let text = evidence.get("text")?.as_str()?.trim();
            if text.is_empty()
                || !source
                    .text
                    .to_ascii_lowercase()
                    .contains(&text.to_ascii_lowercase())
            {
                return None;
            }
            let amount_unit = Regex::new(&format!(
                r"(?i)\b{}\s*{}\b",
                regex::escape(&amount),
                regex::escape(unit)
            ))
            .ok()?;
            let maximum = Regex::new(&format!(r"(?i)\b{}\s+doses?\b", max_doses)).ok()?;
            let spacing = Regex::new(&format!(
                r"(?i)\b{}\s*(?:(?:to|or|[-–/])\s*[\d.]+\s*)?(?:hours?|hrs?)\b",
                regex::escape(&min_hours)
            ))
            .ok()?;
            let period = match cycle {
                DoseCycle::Daily => Regex::new(r"(?i)\b(daily|days?|24\s*hours?)\b").ok()?,
                DoseCycle::Weekly => Regex::new(r"(?i)\b(weekly|weeks?|7\s*days?)\b").ok()?,
                DoseCycle::Monthly => Regex::new(r"(?i)\b(monthly|months?|30\s*days?)\b").ok()?,
            };
            if !amount_unit.is_match(text)
                || !maximum.is_match(text)
                || !spacing.is_match(text)
                || !period.is_match(text)
            {
                return None;
            }
            Some(DoseSuggestion {
                amount,
                unit: unit.to_owned(),
                default_max_daily_doses: max_doses,
                default_min_hours_between_doses: min_hours,
                default_dose_cycle: cycle,
                evidence: Evidence {
                    url: url.to_owned(),
                    title: source.title.clone(),
                    text: text.to_owned(),
                },
                description: dose
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            })
        })
        .collect::<Vec<_>>();
    let errors = raw
        .get("errors")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|error| !error.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    Suggestion {
        medication,
        doses,
        sources,
        errors,
    }
}

pub(crate) struct Outbound<'a> {
    pub(crate) db: &'a DatabaseConnection,
    pub(crate) scope: &'a HouseholdScope,
    pub(crate) settings: Option<&'a Value>,
}

impl Outbound<'_> {
    pub(crate) async fn run_for_section<T>(
        &self,
        section: &str,
        action: impl std::future::Future<Output = T>,
    ) -> Result<T, OperationError> {
        let tenant = access::begin(self.db, self.scope, self.settings).await?;
        household::Entity::find_by_id(self.scope.household_id)
            .lock_shared()
            .one(tenant.transaction())
            .await?
            .ok_or(OperationError::NotFound)?;
        authorize_section(&tenant, self.settings, section).await?;
        let result = action.await;
        tenant.rollback().await?;
        Ok(result)
    }

    async fn run<T>(
        &self,
        action: impl std::future::Future<Output = T>,
    ) -> Result<T, OperationError> {
        self.run_for_section("ai_medication_help", action).await
    }
}

pub(crate) async fn generate(
    db: &DatabaseConnection,
    scope: &HouseholdScope,
    settings: Option<&Value>,
    identity: &Value,
) -> Result<Suggestion, OperationError> {
    let outbound = Outbound {
        db,
        scope,
        settings,
    };
    let config = match configured_provider(settings) {
        Ok(config) => config,
        Err(error) => return Ok(empty_draft(error)),
    };
    let Some(source_config) = source_config() else {
        return Ok(empty_draft("trusted_source_unavailable"));
    };
    let mut urls = matching_seeds(identity, &source_config);
    if urls.is_empty() {
        let prompt = json!({"task":"Suggest up to three likely public medication guidance URLs from the configured trusted domains. Return JSON with candidate_urls only. Do not provide clinical guidance.","medication_identity":identity,"allowed_domains":source_config.sources.iter().flat_map(|source| &source.domains).collect::<Vec<_>>()}).to_string();
        let candidates = match outbound.run(call_provider(&config, &prompt)).await? {
            Ok(content) => content,
            Err(()) => return Ok(empty_draft("suggestion_unavailable")),
        };
        urls = candidate_urls(&candidates, &source_config);
    }
    let client = match http_client(5) {
        Ok(client) => client,
        Err(_) => return Ok(empty_draft("trusted_source_unavailable")),
    };
    let proxy_origin = setting(settings, "source_proxy_origin").map(str::to_owned);
    let mut fetched = Vec::new();
    for url in urls {
        if !allowed_source(&url, &source_config) {
            continue;
        }
        if let Some(source) = outbound
            .run(fetch_source(&client, &url, proxy_origin.as_deref()))
            .await?
        {
            fetched.push(source);
        }
    }
    if fetched.is_empty() {
        return Ok(empty_draft("trusted_source_unavailable"));
    }
    let prompt = json!({
        "task": "Find trusted source evidence and draft medication onboarding fields. Return JSON with medication, doses, sources, errors. Cite only the fetched URLs and quote exact evidence text.",
        "medication_identity": identity,
        "fetched_sources": fetched.iter().map(|source| json!({"url":source.url,"title":source.title,"text":source.text})).collect::<Vec<_>>()
    }).to_string();
    Ok(match outbound.run(call_provider(&config, &prompt)).await? {
        Ok(content) => validated_draft(&content, &fetched),
        Err(()) => empty_draft("suggestion_unavailable"),
    })
}

pub(crate) async fn record_suggestion(
    tenant: &TenantTransaction,
    identity: &Value,
    draft: &Suggestion,
) -> Result<(), OperationError> {
    let identity_hash = hex::encode(Sha256::digest(
        identity.to_string().trim().to_ascii_lowercase().as_bytes(),
    ));
    let source_count = draft.sources.len();
    let dose_count = draft.doses.len();
    let error_count = draft.errors.len();
    let object = json!({
        "identity_hash": identity_hash,
        "source_count": source_count,
        "dose_count": dose_count,
        "error_count": error_count,
        "result_status": if error_count > 0 { "error" } else { "found" }
    });
    let request_id = tenant.scope().request_id.clone();
    version::ActiveModel {
        item_type: Set("AiMedicationSuggestion".to_owned()),
        item_id: Set(0),
        event: Set("ai_medication/suggestion".to_owned()),
        object: Set(Some(object.to_string())),
        object_changes: Set(None),
        whodunnit: Set(Some(tenant.scope().actor.account_id.to_string())),
        request_id: Set(Some(request_id.clone())),
        household_id: Set(Some(tenant.scope().household_id)),
        actor_membership_id: Set(Some(tenant.membership().id)),
        audit_context: Set(json!({"request_id": request_id, "actor_account_id": tenant.scope().actor.account_id, "actor_person_id": tenant.membership().person_id, "household_id": tenant.scope().household_id})),
        created_at: Set(Some(Utc::now().naive_utc())),
        ..Default::default()
    }
    .insert(tenant.transaction())
    .await?;
    Ok(())
}

pub(crate) async fn authorize_section(
    tenant: &TenantTransaction,
    settings: Option<&Value>,
    section: &str,
) -> Result<(), OperationError> {
    access::recheck(tenant).await?;
    let allowed = access::can_manage_household(tenant)
        || access::has_person_access(tenant, PersonAccess::View).await?;
    if !allowed {
        return Err(OperationError::Forbidden);
    }
    let household = household::Entity::find_by_id(tenant.scope().household_id)
        .one(tenant.transaction())
        .await?;
    if !section_enabled(settings, section)
        || household.is_none_or(|household| {
            household.subscription_plan != "family_plus" || !household.ai_suggestions_enabled
        })
    {
        return Err(OperationError::NotFound);
    }
    Ok(())
}

pub(crate) async fn authorize(
    tenant: &TenantTransaction,
    settings: Option<&Value>,
) -> Result<(), OperationError> {
    authorize_section(tenant, settings, "ai_medication_help").await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_suggestion_keeps_empty_fields_and_machine_code() -> Result<(), serde_json::Error>
    {
        let draft = empty_draft("synthetic_unavailable");
        assert!(draft.doses.is_empty());
        assert_eq!(
            serde_json::to_value(draft)?,
            json!({
                "medication": {}, "doses": [], "sources": [], "errors": ["synthetic_unavailable"]
            })
        );
        Ok(())
    }

    fn configured(settings: Value) -> Result<ProviderConfig, &'static str> {
        configured_provider(Some(&json!({"ai_medication_help": settings})))
    }

    #[test]
    fn configured_provider_accepts_api_key_from_settings_with_explicit_provider() {
        let config = configured(json!({
            "provider": "openai",
            "api_key": "synthetic-settings-key",
            "model": "gpt-4o",
            "api_base_url": "https://llm.example.test/v1/",
        }))
        .unwrap();
        assert_eq!(config.provider.name(), "openai");
        assert_eq!(config.key, "synthetic-settings-key");
        assert_eq!(config.model, "gpt-4o");
        assert_eq!(config.base.as_str(), "https://llm.example.test/v1/");
    }

    #[test]
    fn configured_provider_settings_key_still_enforces_model_match() {
        let result = configured(json!({
            "provider": "openai",
            "api_key": "synthetic-settings-key",
            "model": "claude-sonnet-4",
        }));
        assert!(matches!(result, Err("provider_configuration_error")));
    }
}
