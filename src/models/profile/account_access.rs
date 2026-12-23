use crate::models::{errors::OperationError, ids::AccountId, platform};
use sea_orm::DatabaseConnection;
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct AccountAccess {
    platform_admin: bool,
    support_access: bool,
}

pub(crate) async fn load(
    db: &DatabaseConnection,
    account_id: AccountId,
    lookup: crate::models::access::MembershipLookup,
) -> Result<AccountAccess, OperationError> {
    let transaction = platform::begin(db).await?;
    let administrator = match lookup {
        crate::models::access::MembershipLookup::BrowserRead => {
            platform::episode_layout_administrator(&transaction, account_id.get()).await
        }
        crate::models::access::MembershipLookup::Standard => {
            platform::administrator(&transaction, account_id.get()).await
        }
    };
    let platform_admin = match administrator {
        Ok(_) => true,
        Err(OperationError::Forbidden | OperationError::Unauthenticated) => false,
        Err(error) => return Err(error),
    };
    let support_access = platform::support::support_link(&transaction, account_id.get()).await?;
    transaction.commit().await?;
    Ok(AccountAccess {
        platform_admin,
        support_access,
    })
}
