use super::*;
use crate::models::{
    connected_services::{
        service::{self, Pagination, Service},
        store,
    },
    identity::resource::HistoryActor,
    profile::personal_history::{self, AccessOutcome, ReadScope},
};
use axum::extract::Query;

pub(super) async fn index(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    request: Option<axum::Extension<LocoRequestId>>,
    Query(query): Query<Pagination>,
) -> Response {
    let trace = request_id(request);
    let principal =
        match resource::authenticate(&ctx.db, &headers, ctx.config.settings.as_ref()).await {
            Ok(value) => value,
            Err(e) => return authentication(e, &trace),
        };
    let db = match principal
        .first_party_account_transaction(&ctx.db, ctx.config.settings.as_ref(), false)
        .await
    {
        Ok(value) => value,
        Err(e) => return authentication(e, &trace),
    };
    let actor = HistoryActor::resource(&principal);
    let result = async {
        let service = Service::load(&ctx)?;
        let owner = service::owner(&db, actor.account_id().get()).await?;
        let link = store::get_connection(&db, owner, service::PROVIDER)
            .await?
            .ok_or(OperationError::NotFound)?;
        let page = service.history(&db, link.id, query).await?;
        personal_history::record_scoped_access(
            &db,
            &actor,
            &trace,
            AccessOutcome::Read,
            ReadScope::ConnectedServices,
        )
        .await?;
        db.commit().await.map_err(OperationError::from)?;
        Ok::<_, OperationError>(page)
    }
    .await;
    match result {
        Ok(page) => ([(header::CACHE_CONTROL, "no-store")], Json(page)).into_response(),
        Err(e) => operation(e, &trace),
    }
}
