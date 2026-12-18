use super::*;
use uuid::Uuid;

#[tokio::test]
async fn portable_v4_restores_measurements_with_identity_and_attribution() {
    let app = Application::new().await;
    let token = app.token().await;
    let id = Uuid::new_v4();
    let person = &app.fixture.adult.portable_id;
    let components = json!([
        {"code":"systolic","value":"121","unit":"mm[Hg]"},
        {"code":"diastolic","value":"79","unit":"mm[Hg]"},
        {"code":"pulse","value":"68","unit":"/min"}
    ]);
    let reading = json!({
        "portable_id":id, "person_portable_id":person, "kind":"blood_pressure",
        "observed_at":"2026-10-25T01:30:00+01:00", "time_zone":"Europe/London",
        "local_date":"2026-10-25", "source":"manual", "version":2,
        "etag":format!("\"{id}:2\""),
        "components":components, "normalised_components":components,
        "context":{"arm":"right","posture":"seated"}, "note":"Fictional portable note",
        "created_by":"Original recorder", "created_at":"2026-10-25T10:00:00Z",
        "updated_by":"Correcting recorder", "updated_at":"2026-10-26T10:30:00Z"
    });
    let bundle = portable_crypto::encrypt(
        &json!({
            "format":"medtracker.portable.v4","scope":"household",
            "records":{"measurements":[reading]}
        }),
        PASSPHRASE,
    )
    .unwrap();
    let restore = |path: &str| {
        app.client
            .post(import_url(&app, path))
            .bearer_auth(&token)
            .header(PASSPHRASE_HEADER, PASSPHRASE)
            .json(&json!({"bundle":bundle}))
            .send()
    };
    let dry_run =
        Application::assert_status(restore("portable_imports/dry_run").await.unwrap(), 200).await;
    assert_eq!(dry_run["data"]["counts"]["measurements"], 1);
    assert_eq!(dry_run["data"]["errors"], json!([]));
    assert_eq!(dry_run["data"]["conflicts"], json!([]));

    let url = format!(
        "{}/api/v1/households/{}/measurements/{id}?measurement_catalogue=true",
        app.origin, app.fixture.household.id
    );
    let get = || app.client.get(&url).bearer_auth(&token).send();
    assert_eq!(get().await.unwrap().status().as_u16(), 404);
    for _ in 0..2 {
        Application::assert_status(restore("portable_imports").await.unwrap(), 201).await;
        let mut saved = Application::assert_status(get().await.unwrap(), 200).await["data"].clone();
        let subject = saved.as_object_mut().unwrap().remove("person_id").unwrap();
        saved["person_portable_id"] = subject;
        assert_eq!(saved, reading);
    }

    let ordinary_create = app
        .client
        .post(import_url(&app, "measurements"))
        .bearer_auth(&token)
        .json(&json!({"measurement": {
            "portable_id": id,
            "person_id": person,
            "kind": reading["kind"],
            "observed_at": reading["observed_at"],
            "time_zone": reading["time_zone"],
            "components": reading["components"],
            "context": reading["context"],
            "note": reading["note"]
        }}))
        .send()
        .await
        .unwrap();
    Application::assert_status(ordinary_create, 409).await;

    let export = format!(
        "{}/api/v1/households/{}/portable_export?version=4",
        app.origin, app.fixture.household.id
    );
    let response = app
        .client
        .post(export)
        .bearer_auth(&token)
        .header(PASSPHRASE_HEADER, PASSPHRASE)
        .send()
        .await
        .unwrap();
    let complete = super::super::portable_export::complete_export(&app, &token, response).await;
    let response = Application::assert_status(complete, 200).await;
    let payload = portable_crypto::decrypt(&response["data"], PASSPHRASE).unwrap();
    assert_eq!(payload["format"], "medtracker.portable.v4");
    assert_eq!(payload["records"]["measurements"], json!([reading]));

    let response = app
        .client
        .delete(&url)
        .bearer_auth(&token)
        .header("if-match", reading["etag"].as_str().unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 204);
    let refused = Application::assert_status(restore("portable_imports").await.unwrap(), 422).await;
    assert_eq!(refused["data"]["applied"], false);
    assert_eq!(get().await.unwrap().status().as_u16(), 404);
    app.close().await;
}
