use super::administration::request_id;
use super::*;
use crate::models::access::{self, PersonAccess};
use crate::models::care::{browser_treatments, dose_slots};
use chrono::NaiveTime;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SlotTimes {
    revision: i64,
    breakfast: String,
    lunch: String,
    tea_time: String,
    bedtime: String,
}

impl SlotTimes {
    fn parse(&self) -> std::result::Result<dose_slots::Times, response::Failure> {
        let mut times = dose_slots::Times::default();
        for (dest, value) in
            times
                .0
                .iter_mut()
                .zip([&self.breakfast, &self.lunch, &self.tea_time, &self.bedtime])
        {
            if !value.is_empty() {
                let time = NaiveTime::parse_from_str(value, "%H:%M")
                    .ok()
                    .filter(|time| time.format("%H:%M").to_string() == *value)
                    .ok_or_else(|| response::Failure::validation("Enter a valid time"))?;
                *dest = Some(time);
            }
        }
        Ok(times)
    }
}

async fn settings(
    tenant: &TenantTransaction,
    person: &str,
) -> std::result::Result<browser_treatments::SlotSettings, response::Failure> {
    let row = browser_treatments::slot_settings(tenant, person)
        .await
        .map_err(response::operation)?;
    access::require_person_access(tenant, row.person_id.get(), PersonAccess::Manage)
        .await
        .map_err(response::operation)?;
    Ok(row)
}

fn render(settings: &browser_treatments::SlotSettings) -> SlotTimes {
    let [breakfast, lunch, tea_time, bedtime] = settings.times.0.map(|time| {
        time.map(|v| v.format("%H:%M").to_string())
            .unwrap_or_default()
    });
    SlotTimes {
        revision: settings.revision,
        breakfast,
        lunch,
        tea_time,
        bedtime,
    }
}

pub(super) async fn show(
    State(ctx): State<AppContext>,
    ApiPath((household, person)): ApiPath<(i64, String)>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
) -> Response {
    let id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &headers, household, &id).await {
        Ok(context) => context,
        Err(error) => return response::error(error, &id),
    };
    let result = settings(&tenant, &person)
        .await
        .map(|row| (StatusCode::OK, render(&row), None));
    finish_typed(
        tenant,
        principal.provenance(),
        audit::RequestAudit::person("GET", "show"),
        result,
        &id,
    )
    .await
}

pub(super) async fn update(
    State(ctx): State<AppContext>,
    ApiPath((household, person)): ApiPath<(i64, String)>,
    headers: HeaderMap,
    request: Option<Extension<LocoRequestId>>,
    body: std::result::Result<AxumJson<SlotTimes>, JsonRejection>,
) -> Response {
    let id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &headers, household, &id).await {
        Ok(context) => context,
        Err(error) => return response::error(error, &id),
    };
    let Ok(savepoint) = tenant.transaction().begin().await else {
        return response::error(response::unavailable(), &id);
    };
    let result = async {
        let row = settings(&tenant, &person).await?;
        let AxumJson(input) =
            body.map_err(|_| response::Failure::bad_request("Invalid dose slots"))?;
        dose_slots::update(&tenant, row.person_id.get(), input.revision, input.parse()?)
            .await
            .map_err(response::operation)?;
        Ok((
            StatusCode::OK,
            render(&settings(&tenant, &person).await?),
            None,
        ))
    }
    .await;
    let restored = if result.is_ok() {
        savepoint.commit().await
    } else {
        savepoint.rollback().await
    };
    if restored.is_err() {
        return response::error(response::unavailable(), &id);
    }
    finish_typed(
        tenant,
        principal.provenance(),
        audit::RequestAudit::person("PUT", "update"),
        result,
        &id,
    )
    .await
}
