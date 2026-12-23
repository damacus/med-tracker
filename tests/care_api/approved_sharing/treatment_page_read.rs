use super::*;
use axum::http::StatusCode;

async fn assert_bound(server: &TestServer, cookie: &str, list: &str, edit: &str, stock: i64) {
    let index = page_html(server, list, cookie).await;
    assert!(index.contains(&format!("href=\"{edit}\"")));
    let form = page_html(server, edit, cookie).await;
    let selected = Selector::parse("select[name=medication_id] option[selected]").unwrap();
    let document = Html::parse_document(&form);
    let options = document
        .select(&selected)
        .map(|node| node.attr("value").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(options, [stock.to_string()]);
}

#[tokio::test]
async fn receiving_self_cannot_edit_unbound_stock_until_explicit_rebinding() {
    let app = sharing_app().await;
    let (care, path, viewer) = receiving_detail(&app).await;
    let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let list = format!("{path}/treatments");
    let source = format!("{list}/schedules/{}", care.source_b);
    let edit = format!("{source}/edit");
    let mut stock = care.stock_b.clone().into_active_model();
    stock.current_supply = Set(Some(Decimal::ZERO));
    stock.update(&app.fixture.admin).await.unwrap();
    assert_bound(&server, &cookie, &list, &edit, care.stock_b.id).await;
    let denied = server
        .get(&edit)
        .add_header("cookie", viewer.as_str())
        .await;
    assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
    let replacement = change_prescribed_product(&app, &care).await;
    let mut local = replacement.into_active_model().reset_all();
    local.id = sea_orm::NotSet;
    local.household_id = Set(care.invitation.target_household.id);
    local.location_id = Set(care.stock_b.location_id);
    local.created_by_membership_id = Set(Some(care.invitation.inviter_membership.id));
    local.portable_id = Set(uuid::Uuid::new_v4().to_string());
    let local = local.insert(&app.fixture.admin).await.unwrap();
    let mut outcomes = Vec::new();
    for refreshed in [false, true] {
        if refreshed {
            page_html(&server, &format!("{source}/doses"), &cookie).await;
        }
        let before = stored(&app, &care).await;
        let index = page_html(&server, &list, &cookie).await;
        let direct = server
            .get(&edit)
            .add_header("cookie", cookie.as_str())
            .await;
        outcomes.push((
            index.contains(&edit),
            direct.status_code(),
            direct.text().contains("name=\"medication_id\""),
            stored(&app, &care).await == before,
        ));
    }
    assert_eq!(outcomes, [(false, StatusCode::NOT_FOUND, false, true); 2]);
    let response = app
        .client
        .post(format!(
            "{}/api/v1/households/{}/shared_schedules/{}/stock_binding",
            app.origin, care.invitation.target_household.id, care.plan
        ))
        .bearer_auth(&care.token_b)
        .json(&json!({"medication_id":local.id,"clinical_revision":2}))
        .send()
        .await
        .unwrap();
    Application::assert_status(response, 200).await;
    assert_bound(&server, &cookie, &list, &edit, local.id).await;
    close_page_server(boot, server, app).await;
}
