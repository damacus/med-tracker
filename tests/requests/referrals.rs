use super::*;
use med_tracker::models::{_entities::versions, access};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, Set,
    sea_query::{Expr, ExprTrait, Query},
};

#[tokio::test]
async fn private_referral_access_rejects_other_accounts_and_household_credentials() {
    let (fixture, boot) = boot_request_fixture().await;
    let other = RequestFixture::new().await;
    let token = fixture.token().await;
    let other_token = other.token().await;
    let household_token = fixture.credential("referral-household");
    fixture.session(&household_token).await;
    let request = server(&boot);
    let collection = "/api/v1/auth/referrals";
    let created = request
        .post(collection)
        .add_header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "title": "Fictional hearing assessment",
            "evidence": {"status": "booked", "source": "Fictional letter", "private_notes": "Private"}
        }))
        .await;
    assert_eq!(created.status_code(), 201, "{}", created.text());
    let created = created.json::<Value>();
    let id = created["data"]["id"].as_str().unwrap();
    let foreign = request
        .get(&format!("{collection}/{id}"))
        .add_header("authorization", format!("Bearer {other_token}"))
        .await;
    assert_eq!(foreign.status_code(), 404);
    assert!(!foreign.text().contains("Fictional hearing assessment"));
    let denial = versions::Entity::find()
        .filter(versions::Column::RequestId.eq(foreign.header("x-request-id").to_str().unwrap()))
        .filter(versions::Column::Event.eq("personal_history_denied"))
        .one(&other.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(denial.item_id, other.account.id);
    assert_eq!(denial.audit_context["policy_query"], "read_self_referrals");
    let foreign_write = request
        .post(&format!("{collection}/{id}/evidence"))
        .add_header("authorization", format!("Bearer {other_token}"))
        .json(&json!({"kind": "current", "evidence": {"status": "closed", "source": "Fictional letter"}}))
        .await;
    assert_eq!(foreign_write.status_code(), 404);
    let foreign_list = request
        .get(collection)
        .add_header("authorization", format!("Bearer {other_token}"))
        .await;
    assert_eq!(foreign_list.status_code(), 200);
    assert_eq!(foreign_list.json::<Value>()["data"], json!([]));
    let household = request
        .get(collection)
        .add_header("authorization", format!("Bearer {household_token}"))
        .await;
    assert_eq!(household.status_code(), 403);
    let referral_id = uuid::Uuid::parse_str(id).unwrap();
    for (scope, visible) in [(fixture.scope(), true), (other.scope(), false)] {
        let tenant = access::begin(&fixture.runtime, &scope, None).await.unwrap();
        let db = tenant.transaction();
        for (table, column) in [("referrals", "id"), ("referral_evidence", "referral_id")] {
            let query = Query::select()
                .column("id")
                .from(table)
                .and_where(Expr::col(column).eq(referral_id))
                .to_owned();
            let row = db
                .query_one_raw(db.get_database_backend().build(&query))
                .await
                .unwrap();
            assert_eq!(row.is_some(), visible, "{table}");
        }
        tenant.commit().await.unwrap();
    }
    let mut membership = fixture.membership.clone().into_active_model();
    membership.status = Set("revoked".into());
    membership.revoked_at = Set(Some(chrono::Utc::now().naive_utc()));
    membership.update(&fixture.admin).await.unwrap();
    let mut account = fixture.account.clone().into_active_model();
    account.name = Set(Some("Changed fictional display name".into()));
    account.update(&fixture.admin).await.unwrap();
    let retained = request
        .get(&format!("{collection}/{id}"))
        .add_header("authorization", format!("Bearer {token}"))
        .await;
    assert_eq!(retained.status_code(), 200, "{}", retained.text());
    assert_eq!(retained.json::<Value>(), created);
    let audit = versions::Entity::find()
        .filter(versions::Column::RequestId.eq(retained.header("x-request-id").to_str().unwrap()))
        .filter(versions::Column::Event.eq("personal_history_read"))
        .one(&fixture.admin)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(audit.item_id, fixture.account.id);
    assert_eq!(audit.audit_context["policy_query"], "read_self_referrals");
    assert!(
        !audit
            .audit_context
            .to_string()
            .contains("Fictional hearing assessment")
    );
    drop(request);
    other.close().await;
    close_request(fixture, boot).await;
}
