//! Response types for the MedTracker API.
//!
//! Keep fixed API fields typed through the HTTP response boundary. Preserve
//! the OpenAPI field types, nullability, envelopes and headers.
//!
//! ETags retain their existing JSON encoding and key order. Idempotency
//! storage retains the original wire body for replay after current access
//! checks. Validation errors can contain variable fields. The response
//! boundary adds trace IDs to error bodies in their existing locations.
//!
//! Versioned portable documents and stored export artifacts retain their
//! JSON formats. Stored audit and review snapshots, fields from stock-removal
//! audit history, and user-defined schedule configuration also retain their
//! JSON representation. The OAuth library supplies its token and protocol
//! error bodies. Browser controllers can convert typed projections to JSON
//! for Tera templates or Finder-only fields.

pub(crate) mod account_sessions;
pub mod administration;
pub(crate) mod ai_suggestions;
pub mod audit_logs;
pub mod capabilities;
pub mod conditions;
pub mod dosages;
pub mod dose_occurrences;
pub(crate) mod guardian_declarations;
pub mod health_events;
pub mod invitations;
pub mod locations;
pub(crate) mod medication_lookup;
pub mod medication_takes;
pub mod medications;
pub(crate) mod oauth;
pub mod people;
pub(crate) mod portable;
pub(crate) mod profile;
pub(crate) mod profile_security;
pub mod rate_limit;
pub(crate) mod review_prompts;
pub(crate) mod sync;
pub mod treatments;

#[derive(serde::Serialize)]
pub struct PaginationMeta {
    pub page: i64,
    pub per_page: i64,
    pub total_count: u64,
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct DataResponse<T> {
    pub data: T,
}

#[derive(serde::Serialize)]
pub struct PaginatedResponse<T> {
    pub data: Vec<T>,
    pub meta: PaginationMeta,
}

pub(crate) fn canonical_etag(
    response: &impl serde::Serialize,
) -> Result<String, crate::models::errors::OperationError> {
    let canonical = serde_json::to_value(response)
        .map_err(|_| crate::models::errors::OperationError::Unavailable)?;
    Ok(representation_etag(canonical))
}

pub(crate) fn representation_etag(mut value: serde_json::Value) -> String {
    use sha2::{Digest, Sha256};

    value.sort_all_objects();
    format!(
        r#""{}""#,
        hex::encode(Sha256::digest(value.to_string().as_bytes()))
    )
}

pub(crate) fn local_date(date: chrono::NaiveDate, labels: &serde_json::Value) -> String {
    use chrono::Datelike;

    let report = &labels["reports"]["medication_review"];
    let month = report["months"][date.month0() as usize]
        .as_str()
        .unwrap_or_default();
    report["date_format"]
        .as_str()
        .unwrap_or_default()
        .replace("%{day}", &date.day().to_string())
        .replace("%{month}", month)
        .replace("%{year}", &date.year().to_string())
}

#[test]
fn canonical_etag_sorts_nested_objects_and_preserves_quotes() {
    let value = serde_json::json!({"z":3,"a":[{"c":2,"b":1}]});
    assert_eq!(
        representation_etag(value),
        r#""945d079d5e366c4ec0d7c8edd27edc8ac923228a65433f8eaab38c6e35b97fae""#
    );
}
