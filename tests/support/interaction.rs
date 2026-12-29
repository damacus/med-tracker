use std::time::Duration;

use crate::harness::Journey;
use playwright_rs::protocol::ResponseObject;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

pub struct Interaction {
    requests: UnboundedReceiver<(String, bool, String)>,
    responses: UnboundedReceiver<ResponseObject>,
}

impl Interaction {
    pub async fn observe(journey: &Journey) -> Self {
        Self::observe_requests(journey, false).await
    }

    pub async fn observe_with_images(journey: &Journey) -> Self {
        Self::observe_requests(journey, true).await
    }

    async fn observe_requests(journey: &Journey, include_images: bool) -> Self {
        let (send, requests) = unbounded_channel();
        journey
            .page
            .on_request(move |request| {
                if request.is_navigation_request()
                    || matches!(request.resource_type(), "xhr" | "fetch")
                    || (include_images && request.resource_type() == "image")
                {
                    let _ = send.send((
                        request.method(),
                        request.is_navigation_request(),
                        request.url(),
                    ));
                }
                async { Ok(()) }
            })
            .await
            .unwrap();
        let (send, responses) = unbounded_channel();
        journey
            .page
            .on_response(move |response| {
                let _ = send.send(response);
                async { Ok(()) }
            })
            .await
            .unwrap();
        Self {
            requests,
            responses,
        }
    }

    pub fn begin(&mut self) {
        while self.requests.try_recv().is_ok() {}
        while self.responses.try_recv().is_ok() {}
    }

    pub async fn assert_save(
        &mut self,
        journey: &Journey,
        action: &str,
        navigate: bool,
        limit: u64,
    ) {
        self.assert_requests(
            journey,
            action,
            &[("POST", false), ("GET", navigate)],
            limit,
        )
        .await;
    }

    pub async fn assert_requests(
        &mut self,
        journey: &Journey,
        action: &str,
        expected: &[(&str, bool)],
        limit: u64,
    ) {
        tokio::time::timeout(
            Duration::from_secs(3),
            self.verify(journey, action, expected, limit),
        )
        .await
        .unwrap_or_else(|_| panic!("{action}: incomplete browser or database evidence"));
    }

    async fn verify(
        &mut self,
        journey: &Journey,
        action: &str,
        expected: &[(&str, bool)],
        limit: u64,
    ) {
        let mut events = Vec::with_capacity(expected.len());
        for _ in expected {
            events.push(self.requests.recv().await.expect("request observer closed"));
        }
        let observed: Vec<_> = events
            .iter()
            .map(|(method, nav, _)| (method.as_str(), *nav))
            .collect();
        assert_eq!(observed, expected, "{action}");
        let mut ids = Vec::new();
        for (method, _, url) in &events {
            assert!(
                url.starts_with(&format!("{}/", journey.origin)),
                "{action}: unexpected origin"
            );
            let response = loop {
                let response = self
                    .responses
                    .recv()
                    .await
                    .expect("response observer closed");
                if response.url() == url {
                    break response;
                }
            };
            let status = response.status();
            assert!(
                matches!(
                    (method.as_str(), status),
                    ("POST", 204 | 303) | ("GET", 200)
                ),
                "{action}: unexpected {method} status {status}"
            );
            let header = response
                .raw_headers()
                .await
                .unwrap_or_else(|_| panic!("{action}: could not read response headers"))
                .into_iter()
                .find(|h| h.name.eq_ignore_ascii_case("x-medtracker-trace-id"))
                .unwrap_or_else(|| panic!("{action}: missing trace header"));
            ids.push(header.value);
        }
        let count = complete(&mut self.requests, || {
            check(&journey.log_tail(), &ids, limit)
        })
        .await
        .unwrap_or_else(|error| panic!("{action}: {error:?}"));
        println!("{action}: {observed:?}, {count}/{limit} database callbacks");
    }
}

async fn complete(
    requests: &mut UnboundedReceiver<(String, bool, String)>,
    evidence: impl Fn() -> Result<u64, EvidenceError>,
) -> Result<u64, EvidenceError> {
    let count = loop {
        if !requests.is_empty() {
            return Err("unexpected follow-up request".into());
        }
        match evidence() {
            Err(EvidenceError::Pending) => tokio::time::sleep(Duration::from_millis(10)).await,
            result => break result?,
        }
    };
    expect_no_follow_up(requests).await?;
    Ok(count)
}

pub(super) async fn expect_no_follow_up<T>(
    requests: &mut UnboundedReceiver<T>,
) -> Result<(), &'static str> {
    match tokio::time::timeout(Duration::from_millis(150), requests.recv()).await {
        Err(_) => Ok(()),
        Ok(Some(_)) => Err("unexpected follow-up request"),
        Ok(None) => Err("request observer closed"),
    }
}

#[derive(Debug, PartialEq)]
enum EvidenceError {
    Pending,
    Invalid(String),
}

impl From<&str> for EvidenceError {
    fn from(message: &str) -> Self {
        Self::Invalid(message.to_owned())
    }
}

fn check(log: &str, ids: &[String], limit: u64) -> Result<u64, EvidenceError> {
    let mut pending: std::collections::HashSet<_> = ids.iter().map(String::as_str).collect();
    if pending.len() != ids.len() || pending.is_empty() {
        return Err("missing or repeated response trace".into());
    }
    let mut total = 0_u64;
    for line in log
        .lines()
        .filter(|line| line.contains("http.server.request"))
    {
        let Ok(record) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let Some(id) = record["trace_id"].as_str() else {
            continue;
        };
        let fields = &record["attributes"];
        if fields["event.name"] != "http.server.request" || !ids.iter().any(|trace| trace == id) {
            continue;
        }
        if !pending.remove(id) {
            return Err("duplicate server request evidence".into());
        }
        if fields["medtracker.db.failed_query_count"].as_u64() != Some(0) {
            return Err("failed queries or missing failure count".into());
        }
        let count = fields["medtracker.db.query_count"]
            .as_u64()
            .filter(|v| *v > 0)
            .ok_or("missing or empty callback count")?;
        total = total.checked_add(count).ok_or("callback count overflow")?;
    }
    if !pending.is_empty() {
        return Err(EvidenceError::Pending);
    }
    if total > limit {
        return Err(EvidenceError::Invalid(format!(
            "{total} database callbacks exceed {limit}"
        )));
    }
    Ok(total)
}

#[test]
#[ignore = "browser journeys run through task host:test:browser"]
fn interaction_budget_rejects_regressions_and_missing_evidence() {
    let ids = ["write".to_owned(), "read".to_owned()];
    let log = r#"{"trace_id":"write","attributes":{"event.name":"http.server.request","medtracker.db.query_count":52,"medtracker.db.failed_query_count":0}}
{"trace_id":"other","attributes":{"event.name":"http.server.request","medtracker.db.query_count":999,"medtracker.db.failed_query_count":0}}
{"trace_id":"read","attributes":{"event.name":"http.server.request","medtracker.db.query_count":25,"medtracker.db.failed_query_count":0}}"#;
    assert_eq!(check(log, &ids, 77), Ok(77));
    assert!(check(log, &ids, 76).is_err());
    assert_eq!(check("", &ids, 77), Err(EvidenceError::Pending));
    assert!(check(&log.replace("query_count\":0", "query_count\":1"), &ids, 77).is_err());
    assert!(
        check(
            &log.replace("query_count\":25", "query_count\":null"),
            &ids,
            77
        )
        .is_err()
    );
    assert!(check(&format!("{log}\n{log}"), &ids, 77).is_err());
    assert!(check(log, &[ids[0].clone(), ids[0].clone()], 104).is_err());
}

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn interaction_budget_rejects_a_late_duplicate_after_trace_completion() {
    let (send, mut requests) = unbounded_channel();
    let ready = tokio::sync::Notify::new();
    let evidence = || {
        ready.notify_one();
        Ok(25)
    };
    let extra = async {
        ready.notified().await;
        send.send(("GET".to_owned(), false, "/overview".to_owned()))
            .unwrap();
    };
    let (result, ()) = tokio::join!(biased; complete(&mut requests, evidence), extra);
    assert_eq!(
        result,
        Err(EvidenceError::Invalid(
            "unexpected follow-up request".into()
        ))
    );
}

#[tokio::test]
#[ignore = "browser journeys run through task host:test:browser"]
async fn interaction_budget_accepts_a_clean_completion() {
    let (_send, mut requests) = unbounded_channel();
    assert_eq!(complete(&mut requests, || Ok(25)).await, Ok(25));
}
