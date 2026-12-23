use super::*;

const REASON: &str = "Synthetic appointment reason";
const VIEWED: &str = "gp_appointment_brief.viewed";

async fn seed(app: &Application, count: usize) -> Uuid {
    let fixture = &app.fixture;
    let db = &fixture.admin;
    let id = Uuid::new_v4();
    let mut query = Query::insert();
    query.into_table("gp_appointment_drafts").columns([
        "owner_account_id",
        "person_id",
        "id",
        "revision",
        "content",
        "saved_at",
    ]);
    for index in 0..count {
        let today = chrono::Utc::now().date_naive();
        let reason = if index == 0 {
            REASON
        } else {
            "Other draft only"
        };
        query.values([
            Expr::val(fixture.account.id),Expr::val(fixture.adult.id),
            Expr::val(if index==0 { id } else {Uuid::new_v4()}), Expr::val(1_i64),
            Expr::val(json!({"why_here":reason,"include_medicines":true,"include_takes":true,"start_date":today,"end_date":today})),
            Expr::val(chrono::Utc::now())
        ]).unwrap();
    }
    db.execute_raw(db.get_database_backend().build(&query))
        .await
        .unwrap();
    id
}

async fn publish(
    app: &Application,
    server: &TestServer,
    budget: &PageQueryBudget,
    cookie: &str,
    base: &str,
    target: &str,
) -> Uuid {
    let public = app.context.config.server.full_url();
    let url = url::Url::parse(&public).unwrap();
    let host = &url[url::Position::BeforeHost..url::Position::AfterPort];
    let response = budget
        .measure(async {
            server
                .get(target)
                .add_header("host", host)
                .add_header("cookie", cookie)
                .await
        })
        .await;
    assert_eq!(response.status_code(), StatusCode::OK);
    assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
    assert_eq!(response.header(header::REFERRER_POLICY), "no-referrer");
    let mut cookies = cookie.split("; ").collect::<Vec<_>>();
    for header in response.headers().get_all(header::SET_COOKIE) {
        if let Some(pair) = header.to_str().unwrap().split(';').next()
            && let Some((name, value)) = pair.split_once('=')
        {
            cookies.retain(|old| !old.split_once('=').is_some_and(|(key, _)| key == name));
            if !value.is_empty() {
                cookies.push(pair);
            }
        }
    }
    let cookies = cookies.join("; ");
    let preview = response.text();
    assert!(preview.contains(REASON));
    assert!(!preview.contains("Other draft only"));
    let document = scraper::Html::parse_document(&preview);
    let field = |name: &str| {
        let selector =
            scraper::Selector::parse(&format!("form[data-gp-review] input[name={name}]")).unwrap();
        document
            .select(&selector)
            .next()
            .unwrap()
            .attr("value")
            .unwrap()
            .to_owned()
    };
    let receipt = field("review_id");
    let form = [
        ("authenticity_token", field("authenticity_token")),
        ("review_id", receipt.clone()),
        ("patient_review", "1".into()),
    ];
    let response = server
        .post(&format!("{base}/publish"))
        .add_header("sec-fetch-site", "same-origin")
        .add_header("host", host)
        .add_header("origin", public.trim_end_matches('/'))
        .form(&form)
        .add_header("cookie", cookies)
        .await;
    assert_eq!(
        response.status_code(),
        StatusCode::SEE_OTHER,
        "{}",
        response.text()
    );
    assert_eq!(
        response.header(header::LOCATION).to_str().unwrap(),
        format!("{base}/published/{}/{receipt}", app.fixture.adult.id)
    );
    Uuid::parse_str(&receipt).unwrap()
}

#[tokio::test]
async fn appointment_review_publishes_the_selected_private_snapshot_once() {
    let routes = ["picker", "new", "edit", "preview", "published"];
    let mut samples = Vec::new();
    for count in [1, 10] {
        let app = Application::new().await;
        let person = app.fixture.adult.id;
        let id = seed(&app, count).await;
        let cookie = platform::fixture_session(&app, app.fixture.account.id).await;
        let (boot, server) = boot_page_server(&app).await;
        let base = format!("{}/gp-appointment", reports(&app));
        let draft = format!("{base}?person_id={person}&draft_id={id}");
        let budget = PageQueryBudget::new();
        let picker = html(&budget, &server, &base, &cookie).await;
        assert!(picker.contains("Prepare for a GP appointment"));
        assert!(picker.contains(&person.to_string()));
        assert!(!picker.contains(REASON));
        let new = html(
            &budget,
            &server,
            &format!("{base}?person_id={person}&new=true"),
            &cookie,
        )
        .await;
        assert_eq!(platform::hidden_field(&new, "revision"), "0");
        assert!(!new.contains(REASON));
        let edit = html(&budget, &server, &draft, &cookie).await;
        assert!(edit.contains(REASON));
        assert!(!edit.contains("Other draft only"));
        assert_eq!(platform::hidden_field(&edit, "revision"), "1");
        let target = format!("{draft}&review_revision=1");
        let brief = publish(&app, &server, &budget, &cookie, &base, &target).await;
        let published = format!("{base}/published/{person}/{brief}");
        let saved = html(&budget, &server, &published, &cookie).await;
        assert!(saved.contains("Patient review confirmed"));
        assert!(saved.contains(REASON));
        assert!(!saved.contains("Other draft only"));
        let calls = budget.calls(routes.len());
        println!("{count} appointment drafts {routes:?}: {calls:?}");
        samples.push(calls);
        let head = server
            .method(axum::http::Method::HEAD, &published)
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(head.status_code(), StatusCode::OK);
        assert!(head.as_bytes().is_empty());
        for path in [&draft, &target, &published] {
            let denied = server
                .get(path)
                .add_header("cookie", cookie.as_str())
                .add_header("x-medtracker-draft-viewer", "-1")
                .await;
            assert_eq!(denied.status_code(), StatusCode::FORBIDDEN);
            assert!(!denied.text().contains(REASON));
        }
        let stale = server
            .get(&format!("{draft}&review_revision=2"))
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(stale.status_code(), StatusCode::CONFLICT);
        assert!(!stale.text().contains(REASON));
        audit(&app, VIEWED, &json!({"person_id":person,"brief_id":brief})).await;
        audit(
            &app,
            "gp_appointment_brief.published",
            &json!({"person_id":person,"brief_id":brief,"draft_revision":1}),
        )
        .await;
        close_page_server(boot, server, app).await;
    }
    check_budget(&routes, &samples, [20, 22, 23, 25, 20]);
}
