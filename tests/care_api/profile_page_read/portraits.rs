use super::*;
use scraper::{Html, Selector};

#[tokio::test]
async fn private_avatars_follow_distinct_people_cards() {
    let router = axum::Router::new().fallback(|uri: axum::http::Uri| async move {
        let width = uri
            .path()
            .rsplit('-')
            .next()
            .unwrap()
            .parse::<u32>()
            .unwrap();
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(width, 1)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        ([("content-type", "image/png")], bytes.into_inner())
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let storage = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let app =
        Application::new_configured(Some("synthetic-dose-occurrence-signing-key"), |settings| {
            settings["avatar_storage"]["endpoint"] = json!(endpoint)
        })
        .await;
    let f = &app.fixture;
    let cookie = platform::fixture_session(&app, f.account.id).await;
    let (boot, server) = boot_page_server(&app).await;
    let people = format!("/households/{}/people", f.household.slug);
    let budget = PageQueryBudget::new();
    let empty = budget.read(&server, &people, &cookie).await;
    assert!(!empty.contains("/avatar\""));
    let mut subjects = Vec::new();
    for width in 1..=3 {
        let subject = f.foreign_household().await;
        let id = subject.account.person_id;
        let key = format!("portrait-{}-{width}", uuid::Uuid::new_v4());
        avatar::insert_avatar(&f.admin, subject.account.id, &key).await;
        let path = format!("{people}/{id}/avatar");
        let denied = server
            .get(&path)
            .add_header("cookie", cookie.as_str())
            .await;
        assert_eq!(denied.status_code(), StatusCode::NOT_FOUND);
        assert_eq!(denied.header(header::CACHE_CONTROL), "no-store");
        assert!(!denied.as_bytes().starts_with(b"\x89PNG"));
        people_read::membership(f.household.id, id)
            .insert(&f.admin)
            .await
            .unwrap();
        subjects.push((id, path, width));
        subject.close().await;
    }
    let html = budget.read(&server, &people, &cookie).await;
    assert!(!html.contains("portrait-"));
    let document = Html::parse_document(&html);
    let selector = Selector::parse("[data-person-card] img[data-avatar-image]").unwrap();
    assert_eq!(document.select(&selector).count(), subjects.len());
    for (id, path, width) in &subjects {
        let card =
            Selector::parse(&format!("[data-person-card='{id}'] img[data-avatar-image]")).unwrap();
        let src = document
            .select(&card)
            .next()
            .unwrap()
            .value()
            .attr("src")
            .unwrap();
        assert_eq!(src, path);
        let response = budget
            .measure(async { server.get(src).add_header("cookie", cookie.as_str()).await })
            .await;
        assert_eq!(response.status_code(), StatusCode::OK);
        assert_eq!(response.header(header::CACHE_CONTROL), "no-store");
        assert_eq!(response.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
        assert_eq!(response.header(header::CONTENT_TYPE), "image/png");
        assert_eq!(
            image::load_from_memory(response.as_bytes())
                .unwrap()
                .width(),
            *width
        );
    }
    let detail = budget
        .read(&server, &format!("{people}/{}", subjects[0].0), &cookie)
        .await;
    assert!(detail.contains(&subjects[0].1));
    let calls = budget.calls(6);
    println!("People without/with uploads, three portrait GETs, first detail: {calls:?}");
    storage.abort();
    close_page_server(boot, server, app).await;
    assert_eq!(calls[0], calls[1]);
    assert!(calls[2..5].iter().all(|calls| *calls <= 21), "{calls:?}");
    assert!(calls.iter().all(|calls| *calls <= 25), "{calls:?}");
}
