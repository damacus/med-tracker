use std::time::Duration;

pub(crate) fn boot_failure(preparation: Duration, boot: Duration, reason: &str) -> String {
    format!(
        "care API application boot failed ({reason}) after {} ms (fixture preparation completed in {} ms)",
        boot.as_millis(),
        preparation.as_millis(),
    )
}

#[cfg(test)]
mod tests {
    use super::boot_failure;
    use std::time::Duration;

    #[test]
    fn identifies_fixture_preparation_and_boot_timings() {
        assert_eq!(
            boot_failure(
                Duration::from_millis(12),
                Duration::from_millis(34),
                "database pool timeout"
            ),
            "care API application boot failed (database pool timeout) after 34 ms (fixture preparation completed in 12 ms)"
        );
    }
}

pub(crate) fn boot_error_category(error: &loco_rs::Error) -> &'static str {
    use loco_rs::Error;
    use sea_orm::{ConnAcquireErr, DbErr, SqlxError};

    match error {
        Error::Any(inner) => {
            if let Some(error) = inner.downcast_ref::<Error>() {
                boot_error_category(error)
            } else if let Some(error) = inner.downcast_ref::<SqlxError>() {
                if matches!(error, SqlxError::PoolTimedOut) {
                    "database pool timeout"
                } else {
                    "database driver error"
                }
            } else {
                "wrapped startup error"
            }
        }
        Error::WithBacktrace { inner, .. } => boot_error_category(inner),
        Error::Sqlx(SqlxError::PoolTimedOut)
        | Error::DB(DbErr::ConnectionAcquire(ConnAcquireErr::Timeout)) => "database pool timeout",
        Error::DB(_) | Error::Sqlx(_) => "database error",
        Error::Worker(_) | Error::QueueProviderMissing => "queue error",
        Error::Storage(_) => "storage error",
        Error::IO(_) => "I/O error",
        _ => "other startup error",
    }
}

#[test]
fn classifies_wrapped_loco_pool_timeout_without_exposing_error_payloads() {
    let timeout = loco_rs::Error::wrap(loco_rs::Error::Sqlx(sea_orm::SqlxError::PoolTimedOut));
    assert_eq!(boot_error_category(&timeout), "database pool timeout");
    let queue = loco_rs::Error::Worker("must not be logged".into());
    assert_eq!(boot_error_category(&queue), "queue error");
}
