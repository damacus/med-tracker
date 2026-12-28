use std::{
    collections::BTreeSet,
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::Arc,
};

use axum::{Router, extract::RawForm, routing::head};
use sea_orm::prelude::Decimal;
use tokio::{net::TcpListener, sync::Mutex, task::JoinHandle};

use super::super::Content;
use super::*;

struct Simulator(Child);

impl Simulator {
    async fn start() -> (Self, Url) {
        let child = Command::new("node")
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args([
                "--input-type=module",
                "-e",
                "import { createSimulator } from './scripts/withings/server.mjs';\n\
                 const server = createSimulator();\n\
                 server.listen(0, '127.0.0.1', () => console.log(server.address().port));",
            ])
            .stdout(Stdio::piped())
            .spawn()
            .expect("start the local Withings simulator using Node");
        let mut simulator = Self(child);
        let stdout = simulator.0.stdout.take().expect("simulator stdout");
        let first_line = tokio::task::spawn_blocking(move || {
            let mut line = String::new();
            BufReader::new(stdout).read_line(&mut line).map(|_| line)
        });
        let port = tokio::time::timeout(Duration::from_secs(5), first_line)
            .await
            .expect("simulator starts promptly")
            .expect("stdout reader")
            .expect("simulator startup output")
            .trim()
            .parse::<u16>()
            .expect("ephemeral simulator port");
        let origin = Url::parse(&format!("http://127.0.0.1:{port}")).expect("simulator URL");
        (simulator, origin)
    }
}

impl Drop for Simulator {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Callback {
    task: JoinHandle<std::io::Result<()>>,
    url: Url,
    received: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl Callback {
    async fn start() -> Self {
        let received = Arc::new(Mutex::new(Vec::new()));
        let deliveries = Arc::clone(&received);
        let app = Router::new().route(
            "/callback",
            head(|| async { StatusCode::NO_CONTENT }).post(move |RawForm(body): RawForm| {
                let deliveries = Arc::clone(&deliveries);
                async move {
                    deliveries.lock().await.push(body.to_vec());
                    StatusCode::NO_CONTENT
                }
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("callback port");
        let address = listener.local_addr().expect("callback address");
        let url = Url::parse(&format!("http://{address}/callback?token=local-test"))
            .expect("callback URL");
        let task = tokio::spawn(async move { axum::serve(listener, app).await });
        Self {
            task,
            url,
            received,
        }
    }
}

impl Drop for Callback {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn test_driver(origin: Url, callback: &Url) -> Withings {
    let mut driver = Withings::new(
        "medtracker-local-client".into(),
        "medtracker-local-secret".into(),
        callback.as_str().into(),
        true,
    )
    .expect("simulator driver");
    driver.oauth = driver
        .oauth
        .set_auth_uri(
            AuthUrl::new(
                origin
                    .join("/oauth2_user/authorize2")
                    .expect("auth endpoint")
                    .into(),
            )
            .expect("auth URL"),
        )
        .set_token_uri(
            TokenUrl::new(origin.join("/v2/oauth2").expect("token endpoint").into())
                .expect("token URL"),
        );
    driver.api = origin;
    driver
}

async fn authorized_credentials(driver: &Withings) -> Credentials {
    let url = driver
        .authorize("synthetic+state", driver.categories())
        .expect("authorization URL");
    let response = driver
        .client
        .get(url)
        .send()
        .await
        .expect("authorization redirect");
    assert_eq!(response.status(), StatusCode::FOUND);
    let callback = Url::parse(
        response.headers()[reqwest::header::LOCATION]
            .to_str()
            .expect("Location"),
    )
    .expect("callback URL");
    let params: std::collections::BTreeMap<_, _> = callback.query_pairs().collect();
    assert_eq!(params["state"], "synthetic+state");
    let credentials = driver
        .exchange(&params["code"])
        .await
        .expect("exchange simulator grant");
    assert_eq!(credentials.external_user, "900001");
    assert!(matches!(
        driver.exchange(&params["code"]).await,
        Err(ConnectorError::Unauthorized)
    ));
    let renewed = driver
        .refresh(&credentials)
        .await
        .expect("rotate simulator grant");
    assert_eq!(renewed.external_user, credentials.external_user);
    assert_ne!(renewed.access_token, credentials.access_token);
    assert_ne!(renewed.refresh_token, credentials.refresh_token);
    renewed
}

async fn control(driver: &Withings, path: &str, action: &[(&str, &str)]) {
    let endpoint = driver.api.join(path).expect("simulator controls URL");
    let bytes = send(driver.client.post(endpoint).form(action))
        .await
        .expect("simulator controls");
    wire::ensure_success(&bytes).expect("simulator control success");
}

fn request(category: Category) -> FetchRequest {
    let start = wire::stamp(1_767_225_600).expect("2026-01-01");
    FetchRequest {
        category,
        start,
        end: start + TimeDelta::days(9),
        modified_since: None,
        cursor: None,
    }
}

#[tokio::test]
async fn withings_simulator_authorizes_fetches_all_families_and_delivers_updates() {
    let (_simulator, origin) = Simulator::start().await;
    let callback = Callback::start().await;
    let driver = test_driver(origin, &callback.url);
    let credentials = authorized_credentials(&driver).await;
    control(&driver, "/sim/seed", &[]).await;
    control(&driver, "/sim/scenario", &[("name", "pagination")]).await;

    let mut weight = None;
    for (category, expected) in [
        (Category::Measurements, 5),
        (Category::DailyActivity, 1),
        (Category::Workouts, 1),
        (Category::Intraday, 3),
        (Category::SleepSummary, 1),
        (Category::Sleep, 1),
        (Category::Heart, 2),
        (Category::Stetho, 1),
    ] {
        let mut request = request(category);
        let mut keys = BTreeSet::new();
        for _ in 0..12 {
            let page = driver
                .fetch(&credentials, &request)
                .await
                .expect("simulator page");
            for observation in page.observations {
                assert!(
                    keys.insert(observation.external_id.clone()),
                    "{category:?} duplicate ID"
                );
                validate_shape(category, &observation.content);
                if category == Category::Measurements && observation.external_id == "9" {
                    weight = Some(observation);
                }
            }
            request.cursor = page.next;
            if request.cursor.is_none() {
                break;
            }
        }
        assert!(request.cursor.is_none(), "{category:?} cursor exhausted");
        assert_eq!(keys.len(), expected, "{category:?} result count");
    }

    let before = weight.expect("last synthetic weight");
    let topic = WithingsNotification::BodyComposition;
    driver
        .subscribe(&credentials, &callback.url, topic)
        .await
        .expect("register callback");
    control(&driver, "/sim/scenario", &[("name", "correction")]).await;
    let mut changes = request(Category::Measurements);
    changes.modified_since = Some(before.modified);
    let page = driver
        .fetch(&credentials, &changes)
        .await
        .expect("corrected reading");
    let [correction] = page.observations.as_slice() else {
        panic!("expected exactly one corrected reading");
    };
    assert_eq!(correction.external_id, before.external_id);
    assert!(correction.modified > before.modified);
    assert!(
        matches!(&correction.content, Content::Measurement { components, .. }
        if components[0].value == Decimal::new(72_700, 3))
    );

    driver
        .revoke(&credentials, &callback.url, topic)
        .await
        .expect("remove callback");
    control(&driver, "/sim/measure", &[("family", "weight")]).await;
    let notifications = callback.received.lock().await;
    let [notification] = notifications.as_slice() else {
        panic!("expected one registered callback delivery before revoke");
    };
    let fields: std::collections::BTreeMap<_, _> =
        oauth2::url::form_urlencoded::parse(notification).collect();
    assert_eq!(fields["userid"], credentials.external_user);
    assert_eq!(fields["appli"], "1");
    assert_eq!(fields["startdate"], "1767916800");
}

fn validate_shape(category: Category, content: &Content) {
    match (category, content) {
        (Category::DailyActivity, Content::Summary { metrics, .. }) => {
            assert!(
                metrics
                    .iter()
                    .any(|metric| metric.code == "steps" && metric.value == Decimal::new(3600, 0))
            );
        }
        (
            Category::Workouts | Category::SleepSummary | Category::Sleep,
            Content::Session { start, end, .. },
        ) => {
            assert!(start < end);
        }
        (Category::Intraday, Content::Series { samples, .. }) => {
            assert_eq!(samples.len(), 1);
            assert!(samples[0].value.is_some());
        }
        (Category::Heart, Content::Recording { kind, data, .. }) => {
            assert_eq!(kind, "ecg_uv");
            assert!(data.starts_with(br#"{"signal":[0,10,0,-10,0]"#));
        }
        (Category::Stetho, Content::Recording { kind, data, .. }) => {
            assert_eq!(kind, "stetho_g711_alaw");
            assert!(data.starts_with(br#"{"signal":[213,212,213,85,213]"#));
        }
        (Category::Measurements | Category::Heart, Content::Measurement { components, .. }) => {
            assert!(!components.is_empty());
        }
        _ => panic!("unexpected observation type for {category:?}"),
    }
}
