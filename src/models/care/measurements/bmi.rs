use chrono::{Months, NaiveDate};
use sea_orm::prelude::Decimal;

use super::{HistoryQuery, Kind, Reading, store};
use crate::models::{access::TenantTransaction, errors::OperationError};

pub(crate) struct Bmi {
    pub value: Decimal,
    pub weight: Reading,
    pub height: Reading,
}

pub(crate) async fn latest(
    tenant: &TenantTransaction,
    person: &str,
    birth: Option<NaiveDate>,
) -> Result<Option<Bmi>, OperationError> {
    let Some(adult_from) = birth.and_then(|birth| birth.checked_add_months(Months::new(18 * 12)))
    else {
        return Ok(None);
    };
    let Some(weight) = latest_reading(tenant, person, Kind::BodyWeight, Some(adult_from)).await?
    else {
        return Ok(None);
    };
    let Some(height) = latest_reading(tenant, person, Kind::Height, None).await? else {
        return Ok(None);
    };
    let metres = quantity(&height)? / Decimal::from(100);
    let value = quantity(&weight)?
        .checked_div(metres * metres)
        .ok_or_else(|| OperationError::unavailable("measurement_bmi"))?;
    Ok(Some(Bmi {
        value: value.round_dp(1),
        weight,
        height,
    }))
}

async fn latest_reading(
    tenant: &TenantTransaction,
    person: &str,
    kind: Kind,
    from: Option<NaiveDate>,
) -> Result<Option<Reading>, OperationError> {
    let query = HistoryQuery {
        kind,
        from,
        until: None,
        before: None,
        limit: 1,
    };
    store::list(tenant, person, &query)
        .await?
        .into_iter()
        .next()
        .map(Reading::try_from)
        .transpose()
}

fn quantity(reading: &Reading) -> Result<Decimal, OperationError> {
    reading
        .normalised_components
        .first()
        .and_then(|part| part.value.parse().ok())
        .ok_or_else(|| OperationError::unavailable("measurement_bmi_component"))
}
