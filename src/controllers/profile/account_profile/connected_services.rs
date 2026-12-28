use super::*;
use crate::controllers::shell::HistoryView;
use crate::models::{
    connected_services::{
        Category, Credentials,
        service::{self, Pagination, Service},
        store,
        worker::{self, Target},
    },
    identity::resource::HistoryActor,
    profile::personal_history::{self, AccessOutcome, ReadScope},
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use uuid::Uuid;

const PATH: &str = "/profile/connected-services";
const ATTEMPT: &str = "withings_attempt";
const PENDING: &str = "withings_confirmation";
#[derive(Serialize, Deserialize)]
struct Attempt {
    person: crate::models::ids::PersonId,
    account: i64,
    session: String,
    state: Uuid,
    expires: DateTime<Utc>,
    categories: Vec<Category>,
    start: NaiveDate,
}

impl Attempt {
    fn valid(&self, p: &browser::BrowserPrincipal) -> bool {
        self.account == p.account_id()
            && self.session == p.provenance().reference
            && self.expires > Utc::now()
    }
}

#[derive(Serialize, Deserialize)]
struct Pending {
    attempt: Attempt,
    encrypted: Vec<u8>,
}

fn redirect(url: &str) -> Response {
    (
        StatusCode::SEE_OTHER,
        [
            (header::LOCATION, url),
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
    )
        .into_response()
}

pub(super) async fn index(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    HistoryView(view, _): HistoryView,
    request: Option<Extension<LocoRequestId>>,
    Query(query): Query<Pagination>,
) -> Response {
    let (principal, db) = match begin(&ctx, &session, false).await {
        Ok(v) => v,
        Err(e) => return authentication_error(e),
    };
    let result = async {
        let service = Service::load(&ctx)?;
        let person = service::owner(&db, principal.account_id()).await?;
        let link = store::get_connection(&db, person, service::PROVIDER).await?;
        let mut data = crate::controllers::medications::rendering::appearance_context();
        data["title"] = json!("Connected services");
        data["labels"] = report_pdf::translations("en").map_err(|_| OperationError::Unavailable)?;
        data["lang"] = json!("en");
        let csrf = token
            .authenticity_token()
            .map_err(|_| OperationError::Unavailable)?;
        data["authenticity_token"] = json!(csrf);
        data["today"] = json!(Utc::now().date_naive());
        data["categories"] = json!(service.driver.categories());
        data["pending"] = Value::Null;
        if let Some(pending) = session
            .get::<Pending>(PENDING)
            .filter(|p| p.attempt.valid(&principal) && p.attempt.person == person)
        {
            let credentials: Credentials = service.open(
                &format!("pending:{}", pending.attempt.state),
                &pending.encrypted,
            )?;
            data["pending"] = json!({
                "profile": credentials.external_user,
                "start": pending.attempt.start,
                "categories": pending.attempt.categories,
                "state": pending.attempt.state,
            });
        }
        data["connection"] = Value::Null;
        if let Some(link) = link {
            data["connection"] = json!({
                "active": link.credentials.is_some(),
                "id": link.id,
                "generation": link.generation,
                "categories": link.categories,
                "start": link.start_date,
            });
            data["history"] = json!(service.history(&db, link.id, query.cursor()?).await?);
            data["progress"] = json!(store::progress(&db, link.id).await?);
        }
        personal_history::record_scoped_access(
            &db,
            &HistoryActor::browser(&principal),
            &request_id(request),
            AccessOutcome::Read,
            ReadScope::ConnectedServices,
        )
        .await?;
        view.check_history(&principal, &db).await?;
        let response = format::render()
            .view(&view, "profile/connected-services.html", data)
            .map_err(|_| OperationError::unavailable("render"))?;
        db.commit().await?;
        Ok::<_, OperationError>(response)
    }
    .await;
    match result {
        Ok(response) => (
            token,
            [
                (header::CACHE_CONTROL, "no-store"),
                (header::REFERRER_POLICY, "no-referrer"),
            ],
            response,
        )
            .into_response(),
        Err(e) => operation_error(e),
    }
}

pub(super) async fn save(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
    token: CsrfToken,
    request: Option<Extension<LocoRequestId>>,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    if token
        .verify(form.get("authenticity_token").map_or("", String::as_str))
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let (p, db) = match begin(&ctx, &session, true).await {
        Ok(v) => v,
        Err(e) => return authentication_error(e),
    };
    let result = async {
        let service = Service::load(&ctx)?;
        let person = service::owner(&db, p.account_id()).await?;
        let mut dest = PATH.to_owned();
        let mut withdrawal = None;
        match form.get("action").map(String::as_str) {
            Some("connect") => {
                let categories: Vec<_> = service
                    .driver
                    .categories()
                    .iter()
                    .copied()
                    .filter(|c| form.contains_key(c.code()))
                    .collect();
                let start = form
                    .get("start")
                    .and_then(|v| v.parse::<NaiveDate>().ok())
                    .filter(|d| *d <= Utc::now().date_naive())
                    .ok_or_else(|| profile::validation("start", "Choose a date up to today"))?;
                if categories.is_empty() {
                    return Err(profile::validation(
                        "categories",
                        "Choose at least one category",
                    ));
                }
                let state = Uuid::new_v4();
                let expires = Utc::now() + chrono::Duration::minutes(10);
                store::begin_attempt(
                    &db,
                    person,
                    service::PROVIDER,
                    AccountId::from_database(p.account_id()),
                    state,
                    expires,
                )
                .await?;
                dest = service
                    .driver
                    .authorize(&state.to_string(), &categories)
                    .map_err(|_| OperationError::Unavailable)?;
                session.remove(PENDING);
                session.set_store(true);
                session.set(
                    ATTEMPT,
                    Attempt {
                        person,
                        account: p.account_id(),
                        session: p.provenance().reference.clone(),
                        state,
                        expires,
                        categories,
                        start,
                    },
                );
            }
            Some("cancel") => {
                store::cancel_attempt(&db, person, service::PROVIDER).await?;
                session.remove(ATTEMPT);
                session.remove(PENDING);
            }
            Some("confirm") => {
                let pending = session
                    .get_remove::<Pending>(PENDING)
                    .filter(|v| {
                        v.attempt.valid(&p)
                            && form.get("state").and_then(|s| s.parse::<Uuid>().ok())
                                == Some(v.attempt.state)
                    })
                    .ok_or(OperationError::Forbidden)?;
                if pending.attempt.person != person
                    || !store::consume_attempt(
                        &db,
                        person,
                        service::PROVIDER,
                        AccountId::from_database(p.account_id()),
                        pending.attempt.state,
                    )
                    .await?
                {
                    return Err(OperationError::Forbidden);
                }
                let credentials = service.open(
                    &format!("pending:{}", pending.attempt.state),
                    &pending.encrypted,
                )?;
                let link = service
                    .connect(
                        &db,
                        person,
                        &credentials,
                        &pending.attempt.categories,
                        pending.attempt.start,
                    )
                    .await?;
                let target = Target::new(p.account_id(), &link);
                for category in pending.attempt.categories {
                    target.queue(&db, category, true).await?
                }
            }
            Some(action @ ("disconnect" | "delete" | "sync")) => {
                if action != "sync" {
                    store::cancel_attempt(&db, person, service::PROVIDER).await?;
                }
                let id = form
                    .get("id")
                    .and_then(|s| s.parse().ok())
                    .ok_or(OperationError::Forbidden)?;
                let generation = form
                    .get("generation")
                    .and_then(|s| s.parse().ok())
                    .ok_or(OperationError::Forbidden)?;
                let link = store::lock_connection(&db, id, generation)
                    .await?
                    .filter(|link| link.person_id == person && link.provider == service::PROVIDER)
                    .ok_or(OperationError::Forbidden)?;
                if action != "sync" {
                    withdrawal = worker::Withdrawal::prepare(&db, &service, &link).await?;
                }
                if action == "sync" && link.credentials.is_some() {
                    for category in service
                        .driver
                        .categories()
                        .iter()
                        .filter(|c| link.categories.iter().any(|name| name == c.code()))
                    {
                        Target::new(p.account_id(), &link)
                            .queue(&db, *category, false)
                            .await?;
                    }
                } else if action == "delete" {
                    store::delete_observations(&db, id).await?;
                    store::remove_connection(&db, id).await?;
                } else if action == "disconnect" {
                    store::clear_credentials(&db, id).await?;
                    store::reset_sync_state(&db, id).await?;
                } else {
                    return Err(OperationError::Forbidden);
                }
                session.remove(PENDING);
                session.remove(ATTEMPT);
            }
            _ => return Err(OperationError::Forbidden),
        }
        personal_history::record_scoped_access(
            &db,
            &HistoryActor::browser(&p),
            &request_id(request),
            AccessOutcome::Write,
            ReadScope::ConnectedServices,
        )
        .await?;
        db.commit().await?;
        if let Some(withdrawal) = withdrawal {
            withdrawal.revoke(&service).await;
        }
        Ok::<_, OperationError>(dest)
    }
    .await;
    match result {
        Ok(url) => redirect(&url),
        Err(e) => operation_error(e),
    }
}

#[derive(Deserialize)]
pub(super) struct Callback {
    state: Uuid,
    code: Option<String>,
}
pub(super) async fn callback(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
    Query(query): Query<Callback>,
) -> Response {
    let (p, db) = match begin(&ctx, &session, false).await {
        Ok(v) => v,
        Err(e) => return authentication_error(e),
    };
    let Some(mut attempt) = session
        .get::<Attempt>(ATTEMPT)
        .filter(|a| a.state == query.state && a.valid(&p))
    else {
        return operation_error(OperationError::Forbidden);
    };
    let account = AccountId::from_database(p.account_id());
    if !matches!(
        store::consume_attempt(
            &db,
            attempt.person,
            service::PROVIDER,
            account,
            attempt.state
        )
        .await,
        Ok(true)
    ) {
        return operation_error(OperationError::Forbidden);
    }
    session.remove(ATTEMPT);
    attempt.state = Uuid::new_v4();
    if query.code.is_some()
        && store::begin_attempt(
            &db,
            attempt.person,
            service::PROVIDER,
            account,
            attempt.state,
            attempt.expires,
        )
        .await
        .is_err()
    {
        return unavailable();
    }
    if db.commit().await.is_err() {
        return unavailable();
    }
    let Some(code) = query.code else {
        return redirect(PATH);
    };
    let Ok(service) = Service::load(&ctx) else {
        return unavailable();
    };
    let Ok(credentials) = service.driver.exchange(&code).await else {
        return unavailable();
    };
    let (fresh, db) = match begin(&ctx, &session, false).await {
        Ok(v) => v,
        Err(e) => return authentication_error(e),
    };
    if !attempt.valid(&fresh) || db.commit().await.is_err() {
        return operation_error(OperationError::Forbidden);
    }
    let Ok(encrypted) = service.seal(&format!("pending:{}", attempt.state), &credentials) else {
        return unavailable();
    };
    session.set_store(true);
    session.set(PENDING, Pending { attempt, encrypted });
    redirect(PATH)
}

#[derive(Deserialize)]
struct CallbackToken {
    token: String,
}
#[derive(Deserialize)]
struct Event {
    userid: String,
    appli: u16,
    startdate: Option<i64>,
    action: Option<String>,
}
async fn notify(
    State(ctx): State<AppContext>,
    Query(query): Query<CallbackToken>,
    Form(event): Form<Event>,
) -> StatusCode {
    match worker::notify(
        &ctx,
        &query.token,
        &event.userid,
        event.appli,
        event.action.as_deref(),
        event.startdate,
    )
    .await
    {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(OperationError::Unavailable) => StatusCode::SERVICE_UNAVAILABLE,
        Err(_) => StatusCode::FORBIDDEN,
    }
}
pub(crate) fn callbacks() -> Routes {
    Routes::new().add(
        "/callbacks/withings",
        post(notify).head(|| async { StatusCode::NO_CONTENT }),
    )
}
