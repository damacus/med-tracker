use crate::models::{
    entities::{account, version},
    errors::OperationError,
    identity::resource::HistoryActor,
    ids::PersonId,
};
use sea_orm::{
    ColumnTrait, Condition, ConnectionTrait, DatabaseTransaction, EntityTrait, QueryFilter,
    QueryOrder, QuerySelect, Set,
    sea_query::{Expr, Func, Query},
};
use serde_json::json;

pub(crate) mod taken_dose {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "personal_taken_doses")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: i64,
        pub person_id: i64,
        pub taken_at: DateTime,
        pub dose_amount: Option<Decimal>,
        pub dose_unit: Option<String>,
        pub medicine: Option<String>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

#[derive(Clone, Copy)]
pub(crate) struct Cursor {
    pub taken_at: chrono::NaiveDateTime,
    pub id: i64,
}

pub(crate) struct Page {
    pub subject: PersonId,
    pub records: Vec<taken_dose::Model>,
    pub next: Option<Cursor>,
}

pub(crate) enum AccessOutcome {
    Read,
    Write,
    Denied,
}

pub(crate) enum ReadScope {
    ConnectedServices,
    Referrals {
        subject: Option<PersonId>,
        write: bool,
    },
    SelfTakenDoses,
    CareHistory(Option<PersonId>),
}

pub(crate) async fn page(
    transaction: &DatabaseTransaction,
    actor: &HistoryActor,
    before: Option<Cursor>,
    request_id: &str,
) -> Result<Page, OperationError> {
    if !actor.permits_history() {
        return Err(OperationError::Forbidden);
    }
    let account = account::Entity::find_by_id(actor.account_id().get())
        .one(transaction)
        .await?
        .ok_or(OperationError::Unauthenticated)?;
    let enable = Query::select()
        .expr(Func::cust("pg_catalog.set_config").args([
            Expr::val("med_tracker.personal_history_access"),
            Expr::val("true"),
            Expr::val(true),
        ]))
        .to_owned();
    transaction
        .execute_raw(transaction.get_database_backend().build(&enable))
        .await?;
    let mut query =
        taken_dose::Entity::find().filter(taken_dose::Column::PersonId.eq(account.person_id));
    if let Some(before) = before {
        query = query.filter(
            Condition::any()
                .add(taken_dose::Column::TakenAt.lt(before.taken_at))
                .add(
                    Condition::all()
                        .add(taken_dose::Column::TakenAt.eq(before.taken_at))
                        .add(taken_dose::Column::Id.lt(before.id)),
                ),
        );
    }
    let mut records = query
        .order_by_desc(taken_dose::Column::TakenAt)
        .order_by_desc(taken_dose::Column::Id)
        .limit(26)
        .all(transaction)
        .await?;
    let next = if records.len() > 25 {
        records.truncate(25);
        records.last().map(|record| Cursor {
            taken_at: record.taken_at,
            id: record.id,
        })
    } else {
        None
    };
    record_access(transaction, actor, request_id, AccessOutcome::Read).await?;
    Ok(Page {
        subject: PersonId::from_database(account.person_id),
        records,
        next,
    })
}

pub(crate) async fn record_access(
    transaction: &DatabaseTransaction,
    actor: &HistoryActor,
    request_id: &str,
    outcome: AccessOutcome,
) -> Result<(), OperationError> {
    record_scoped_access(
        transaction,
        actor,
        request_id,
        outcome,
        ReadScope::SelfTakenDoses,
    )
    .await
}

pub(crate) async fn record_scoped_access(
    transaction: &DatabaseTransaction,
    actor: &HistoryActor,
    request_id: &str,
    outcome: AccessOutcome,
    scope: ReadScope,
) -> Result<(), OperationError> {
    let account_id = actor.account_id().get();
    let person_id = account::Entity::find_by_id(account_id)
        .one(transaction)
        .await?
        .map(|account| account.person_id);
    write_scopes(transaction, actor, request_id, person_id, outcome, [scope]).await
}

pub(crate) async fn record_tile_reads(
    page: &crate::models::identity::browser::BrowserPage,
    scopes: Vec<ReadScope>,
) -> Result<(), OperationError> {
    let tenant = &page.tenant;
    write_scopes(
        tenant.transaction(),
        &HistoryActor::browser(&page.principal),
        &tenant.scope().request_id,
        Some(tenant.membership().person_id),
        AccessOutcome::Read,
        scopes,
    )
    .await
}

async fn write_scopes(
    transaction: &DatabaseTransaction,
    actor: &HistoryActor,
    request_id: &str,
    person_id: Option<i64>,
    outcome: AccessOutcome,
    scopes: impl IntoIterator<Item = ReadScope>,
) -> Result<(), OperationError> {
    let account_id = actor.account_id().get();
    let (event, outcome) = match outcome {
        AccessOutcome::Read => ("personal_history_read", "success"),
        AccessOutcome::Write => ("personal_history_write", "success"),
        AccessOutcome::Denied => ("personal_history_denied", "denied"),
    };
    let provenance = actor.provenance();
    let mut entries = Vec::new();
    for scope in scopes {
        let mut audit_context = json!({"actor_account_id":account_id,"actor_person_id":person_id,"household_id":null,"request_id":request_id,"outcome":outcome,"authentication_method":provenance.method.label(),"session_reference":format!("{}:{}",provenance.method.reference_prefix(),provenance.reference),"policy_class":"PersonalClinicalAccess","policy_query":"read_self_taken_doses"});
        match scope {
            ReadScope::SelfTakenDoses => {}
            ReadScope::ConnectedServices => {
                audit_context["policy_query"] = json!("personal_connected_services");
            }
            ReadScope::Referrals { subject, write } => {
                let subject = subject.map(PersonId::get).or(person_id);
                audit_context["subject_person_id"] = json!(subject);
                audit_context["policy_query"] = json!(match (write, subject == person_id) {
                    (true, true) => "write_self_referrals",
                    (true, false) => "write_guardian_referrals",
                    (false, true) => "read_self_referrals",
                    (false, false) => "read_guardian_referrals",
                });
            }
            ReadScope::CareHistory(subject) => {
                audit_context["subject_person_id"] = json!(subject);
                audit_context["policy_query"] = json!("read_care_history");
            }
        }
        entries.push(version::ActiveModel {
            item_type: Set("AccountClinicalAccess".into()),
            item_id: Set(account_id),
            event: Set(event.into()),
            whodunnit: Set(Some(account_id.to_string())),
            request_id: Set(Some(request_id.into())),
            object: Set(Some(json!({"outcome":outcome}).to_string())),
            audit_context: Set(audit_context),
            created_at: Set(Some(chrono::Utc::now().naive_utc())),
            ..Default::default()
        });
    }
    // Append-only audit writes must not rely on INSERT ... RETURNING: FORCE RLS
    // on versions only makes the new row SELECT-visible to the audited account
    // context, which blank-context denial transactions do not carry.
    version::Entity::insert_many(entries)
        .exec_without_returning(transaction)
        .await?;
    Ok(())
}
