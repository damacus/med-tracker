use super::*;
use med_tracker::models::_entities::{
    accounts, active_storage_attachments, active_storage_blobs, carer_relationships,
    household_memberships, people, versions,
};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QuerySelect, Set,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

// SeaORM's SchemaManager and SeaQuery cannot create the synthetic audit-failure trigger.
const REJECT_AUDIT: &str = "CREATE FUNCTION reject_managed_avatar_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.item_type='Person' AND NEW.event='update' AND NEW.object_changes::jsonb ? 'avatar_key' THEN RAISE EXCEPTION 'Synthetic managed avatar audit failure'; END IF; RETURN NEW; END $$; CREATE TRIGGER reject_managed_avatar_audit BEFORE INSERT ON versions FOR EACH ROW EXECUTE FUNCTION reject_managed_avatar_audit()";
const RESTORE_AUDIT: &str = "DROP TRIGGER reject_managed_avatar_audit ON versions; DROP FUNCTION reject_managed_avatar_audit()";

struct Choice {
    csrf: String,
    binding: String,
}

impl Choice {
    fn from_page(html: &str) -> Self {
        let input = |name| {
            html.split_once(&format!("name=\"{name}\" value=\""))
                .and_then(|(_, value)| value.split('"').next())
                .unwrap_or_else(|| panic!("{name} missing from the authorised avatar picker"))
                .to_owned()
        };
        Self {
            csrf: input("authenticity_token"),
            binding: input("avatar_form_token"),
        }
    }

    fn fields(&self, key: &'static str) -> [(&str, &str); 4] {
        [
            ("authenticity_token", &self.csrf),
            ("avatar_form_token", &self.binding),
            ("source", "built_in"),
            ("key", key),
        ]
    }
}

async fn dependent(request: &TestServer, slug: &str, name: &str) -> TestResult<(i64, String)> {
    let collection = format!("/households/{slug}/people");
    let page = request.get(&format!("{collection}/new")).await;
    let html = page.text();
    let csrf = administration_overview::authenticity_token(&html).ok_or("new person csrf")?;
    let created = request
        .post(&collection)
        .add_header("sec-fetch-site", "same-origin")
        .form(&[
            ("authenticity_token", csrf),
            ("name", name),
            ("date_of_birth", "1985-02-03"),
            ("person_type", "dependent_adult"),
            ("initial_guardian_declaration", "true"),
        ])
        .await;
    assert_eq!(created.status_code(), 303, "{}", created.text());
    let destination = created.header("location").to_str()?.to_owned();
    let id = destination
        .split('?')
        .next()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap()
        .parse()?;
    Ok((id, destination))
}

async fn add_member(
    fixture: &RequestFixture,
    household_id: i64,
    person_id: i64,
    role: &str,
) -> TestResult<i64> {
    let now = chrono::Utc::now().naive_utc();
    Ok(household_memberships::ActiveModel {
        household_id: Set(household_id),
        person_id: Set(person_id),
        role: Set(role.into()),
        status: Set("active".into()),
        joined_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await?
    .id)
}

#[tokio::test]
async fn managed_avatar_forms_bind_original_target_and_require_a_current_guardian() -> TestResult {
    let (fixture, boot) = household_selection::boot_browser_fixture().await;
    let mut guardian = server(&boot);
    guardian.save_cookies();
    install_browser_session(&mut guardian, &boot, fixture.account.id).await;
    let slug = &fixture.household.slug;
    let (target, person_path) = dependent(&guardian, slug, "Synthetic avatar target").await?;
    let (other, other_path) = dependent(&guardian, slug, "Synthetic second target").await?;
    people::ActiveModel {
        id: Set(target),
        avatar_key: Set(2),
        ..Default::default()
    }
    .update(&fixture.admin)
    .await?;
    let other_before = people::Entity::find_by_id(other)
        .one(&fixture.admin)
        .await?
        .unwrap();
    let own_before = people::Entity::find_by_id(fixture.account.person_id)
        .one(&fixture.admin)
        .await?
        .unwrap();
    let target_before = people::Entity::find_by_id(target)
        .one(&fixture.admin)
        .await?
        .unwrap();
    let now = chrono::Utc::now().naive_utc();
    let photo = active_storage_blobs::ActiveModel {
        byte_size: Set(1),
        content_type: Set(Some("image/png".into())),
        created_at: Set(now),
        filename: Set("synthetic.png".into()),
        key: Set(format!("synthetic-managed-avatar-{target}")),
        service_name: Set("s3_with_persistent_mirror".into()),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await?;
    let attachment = active_storage_attachments::ActiveModel {
        blob_id: Set(photo.id),
        created_at: Set(now),
        household_id: Set(fixture.household.id),
        name: Set("avatar".into()),
        record_id: Set(target),
        record_type: Set("Person".into()),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await?;
    household_memberships::ActiveModel {
        id: Set(fixture.membership.id),
        role: Set("member".into()),
        ..Default::default()
    }
    .update(&fixture.admin)
    .await?;
    let first = Choice::from_page(&guardian.get(&person_path).await.text());
    let second = Choice::from_page(&guardian.get(&other_path).await.text());
    assert_ne!(first.binding, second.binding);

    let original = format!("/households/{slug}/people/{target}/avatar/choice");
    let refused = guardian
        .post(&original)
        .add_header("sec-fetch-site", "same-origin")
        .form(
            &Choice {
                csrf: "forged-csrf".into(),
                binding: first.binding.clone(),
            }
            .fields("rocket"),
        )
        .await;
    assert_eq!(refused.status_code(), 403);
    let invalid = guardian
        .post(&original)
        .add_header("sec-fetch-site", "same-origin")
        .form(&first.fields("https://example.test/avatar"))
        .await;
    assert_eq!(invalid.status_code(), 422);
    let wrong_person = format!("/households/{slug}/people/{other}/avatar/choice");
    let foreign_id = fixture.foreign.household.id;
    let wrong_household = format!(
        "/households/{}/people/{target}/avatar/choice",
        fixture.foreign.household.slug
    );
    add_member(&fixture, foreign_id, fixture.account.person_id, "member").await?;
    let chooser = guardian.get("/households/choose").await.text();
    let switch_token =
        administration_overview::authenticity_token(&chooser).ok_or("household csrf")?;
    let switched = guardian
        .post("/households/select")
        .add_header("sec-fetch-site", "same-origin")
        .form(&[
            ("authenticity_token", switch_token),
            ("household_id", &foreign_id.to_string()),
        ])
        .await;
    assert_eq!(switched.status_code(), 303);
    for path in [&wrong_person, &wrong_household] {
        let refused = guardian
            .post(path)
            .add_header("sec-fetch-site", "same-origin")
            .form(&first.fields("rocket"))
            .await;
        assert!(
            matches!(refused.status_code().as_u16(), 403 | 404),
            "{}",
            refused.text()
        );
    }

    let viewer_member = add_member(
        &fixture,
        fixture.household.id,
        fixture.foreign.account.person_id,
        "member",
    )
    .await?;
    carer_relationships::ActiveModel {
        household_id: Set(fixture.household.id),
        patient_id: Set(target),
        carer_id: Set(fixture.foreign.account.person_id),
        active: Set(true),
        relationship_type: Set(Some("family_member".into())),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(&fixture.admin)
    .await?;
    let mut viewer = server(&boot);
    viewer.save_cookies();
    install_browser_session(&mut viewer, &boot, fixture.foreign.account.id).await;
    for role in ["member", "administrator", "owner"] {
        household_memberships::ActiveModel {
            id: Set(viewer_member),
            role: Set(role.into()),
            ..Default::default()
        }
        .update(&fixture.admin)
        .await?;
        let visible = viewer.get(&person_path).await;
        assert_eq!(visible.status_code(), 200);
        assert!(!visible.text().contains("name=\"avatar_form_token\""));
        let html = visible.text();
        assert_eq!(
            html.contains("/admin/carer_relationships"),
            role != "member"
        );
        let token = administration_overview::authenticity_token(&html).ok_or("viewer csrf")?;
        let refused = viewer
            .post(&original)
            .add_header("sec-fetch-site", "same-origin")
            .form(&[
                ("authenticity_token", token),
                ("avatar_form_token", first.binding.as_str()),
                ("source", "built_in"),
                ("key", "rocket"),
            ])
            .await;
        assert_eq!(refused.status_code(), 403, "{}", refused.text());
    }

    let mut new_login = server(&boot);
    new_login.save_cookies();
    install_browser_session(&mut new_login, &boot, fixture.account.id).await;
    let recent = Choice::from_page(&new_login.get(&person_path).await.text());
    let refused = new_login
        .post(&original)
        .add_header("sec-fetch-site", "same-origin")
        .form(
            &Choice {
                csrf: recent.csrf,
                binding: first.binding.clone(),
            }
            .fields("rocket"),
        )
        .await;
    assert_eq!(refused.status_code(), 403);

    let submit = |key| {
        guardian
            .post(&original)
            .add_header("sec-fetch-site", "same-origin")
            .form(&first.fields(key))
    };
    fixture.admin.execute_unprepared(REJECT_AUDIT).await?;
    let failed = submit("rocket").await;
    fixture.admin.execute_unprepared(RESTORE_AUDIT).await?;
    assert_eq!(failed.status_code(), 503, "{}", failed.text());
    assert!(
        failed
            .text()
            .contains("Could not confirm the avatar for Synthetic avatar target.")
    );
    assert_eq!(
        people::Entity::find_by_id(target)
            .one(&fixture.admin)
            .await?,
        Some(target_before.clone())
    );

    let saved = submit("rocket").await;
    assert_eq!(saved.status_code(), 303, "{}", saved.text());
    assert_eq!(saved.header("cache-control"), "no-store");
    let destination = saved.header("location").to_str()?.to_owned();
    assert!(destination.starts_with(&person_path), "{destination}");
    let confirmed = guardian.get(destination.split('#').next().unwrap()).await;
    assert_eq!(confirmed.status_code(), 200, "{}", confirmed.text());
    assert!(
        confirmed
            .text()
            .contains("Avatar saved for Synthetic avatar target.")
    );
    assert_eq!(submit("rocket").await.status_code(), 303);
    fixture.admin.execute_unprepared(REJECT_AUDIT).await?;
    let later_failure = submit("sun").await;
    fixture.admin.execute_unprepared(RESTORE_AUDIT).await?;
    assert_eq!(later_failure.status_code(), 503);
    let failure = later_failure.text();
    assert!(failure.contains("Could not confirm the avatar for Synthetic avatar target."));
    assert!(!failure.contains("Avatar saved for Synthetic avatar target."));
    let another = guardian
        .post(&wrong_person)
        .add_header("sec-fetch-site", "same-origin")
        .form(&second.fields("bicycle"))
        .await;
    assert_eq!(another.status_code(), 303, "{}", another.text());
    let after = people::Entity::find_by_id(target)
        .one(&fixture.admin)
        .await?
        .unwrap();
    assert_eq!(
        (after.avatar_key, after.avatar_source, after.updated_at),
        (7, 1, target_before.updated_at)
    );
    assert_eq!(
        active_storage_attachments::Entity::find_by_id(attachment.id)
            .one(&fixture.admin)
            .await?,
        Some(attachment)
    );
    assert_eq!(
        active_storage_blobs::Entity::find_by_id(photo.id)
            .one(&fixture.admin)
            .await?,
        Some(photo)
    );
    let other_after = people::Entity::find_by_id(other)
        .one(&fixture.admin)
        .await?
        .unwrap();
    assert_eq!(
        (other_after.avatar_key, other_after.updated_at),
        (9, other_before.updated_at)
    );
    assert_eq!(
        people::Entity::find_by_id(own_before.id)
            .one(&fixture.admin)
            .await?,
        Some(own_before)
    );
    let audits = versions::Entity::find()
        .filter(versions::Column::ItemType.eq("Person"))
        .filter(versions::Column::ItemId.eq(target))
        .filter(versions::Column::Event.eq("update"))
        .all(&fixture.admin)
        .await?;
    assert_eq!(audits.len(), 1);
    let audit = &audits[0];
    assert_eq!(audit.whodunnit, Some(fixture.account.id.to_string()));
    assert_eq!(audit.household_id, Some(fixture.household.id));
    assert_eq!(audit.actor_membership_id, Some(fixture.membership.id));
    let changes: Value = serde_json::from_str(
        audit
            .object_changes
            .as_deref()
            .ok_or("avatar changes missing")?,
    )?;
    assert_eq!(
        changes,
        json!({"avatar_key": ["flower", "rocket"], "avatar_source": ["automatic", "built_in"]})
    );
    drop((new_login, viewer, guardian));
    close_request(fixture, boot).await;
    Ok(())
}

#[tokio::test]
async fn managed_avatar_denies_linkage_and_guardian_revocation_that_win_the_person_wait()
-> TestResult {
    let (fixture, boot) = household_selection::boot_browser_fixture().await;
    let mut guardian = server(&boot);
    guardian.save_cookies();
    install_browser_session(&mut guardian, &boot, fixture.account.id).await;
    let slug = &fixture.household.slug;
    for link in [false, true] {
        let name = if link {
            "Synthetic later linked adult"
        } else {
            "Synthetic revoked dependent"
        };
        let (target, path) = dependent(&guardian, slug, name).await?;
        let form = Choice::from_page(&guardian.get(&path).await.text());
        if link {
            let saved = guardian
                .post(&format!("{path}/avatar/choice"))
                .add_header("sec-fetch-site", "same-origin")
                .form(&form.fields("flower"))
                .await;
            assert_eq!(saved.status_code(), 303, "{}", saved.text());
        }
        let blocker = fixture.admin.begin().await?;
        let before = people::Entity::find_by_id(target)
            .lock_exclusive()
            .one(&blocker)
            .await?
            .ok_or("managed avatar target missing")?;
        let key = if before.avatar_key == 7 {
            "sun"
        } else {
            "rocket"
        };
        let save = async {
            guardian
                .post(&format!("{path}/avatar/choice"))
                .add_header("sec-fetch-site", "same-origin")
                .form(&form.fields(key))
                .await
        };
        let change = async {
            let waiting = super::account_profile::query_waits_for_held_lock(
                &fixture,
                "%FROM \"people\"%FOR UPDATE%",
                &blocker,
            )
            .await?;
            if link {
                accounts::ActiveModel {
                    id: Set(fixture.foreign.account.id),
                    person_id: Set(target),
                    ..Default::default()
                }
                .update(&blocker)
                .await?;
            } else {
                let relationship = carer_relationships::Entity::find()
                    .filter(carer_relationships::Column::PatientId.eq(target))
                    .filter(carer_relationships::Column::CarerId.eq(fixture.account.person_id))
                    .one(&blocker)
                    .await?
                    .ok_or("guardian relationship missing")?;
                carer_relationships::ActiveModel {
                    id: Set(relationship.id),
                    active: Set(false),
                    ..Default::default()
                }
                .update(&blocker)
                .await?;
            }
            blocker.commit().await?;
            Ok::<_, Box<dyn std::error::Error>>(waiting)
        };
        let (response, waiting) = tokio::join!(save, change);
        assert!(
            waiting?,
            "avatar save must wait for its original person's lock"
        );
        assert_eq!(response.status_code(), 403, "{}", response.text());
        assert_eq!(
            people::Entity::find_by_id(target)
                .one(&fixture.admin)
                .await?,
            Some(before)
        );
        let visible = guardian.get(&path).await;
        assert_eq!(visible.status_code(), 200, "{}", visible.text());
        assert!(!visible.text().contains("name=\"avatar_form_token\""));
        if link {
            let mut linked_owner = server(&boot);
            linked_owner.save_cookies();
            install_browser_session(&mut linked_owner, &boot, fixture.foreign.account.id).await;
            let profile = linked_owner.get("/profile").await;
            assert_eq!(profile.status_code(), 200, "{}", profile.text());
            let document = scraper::Html::parse_document(&profile.text());
            let hero = scraper::Selector::parse("main [data-profile-avatar] svg use").unwrap();
            assert_eq!(
                document
                    .select(&hero)
                    .next()
                    .and_then(|icon| icon.attr("href")),
                Some("/static/person-avatars.svg#flower")
            );
        }
        assert_eq!(
            versions::Entity::find()
                .filter(versions::Column::ItemType.eq("Person"))
                .filter(versions::Column::ItemId.eq(target))
                .filter(versions::Column::Event.eq("update"))
                .count(&fixture.admin)
                .await?,
            u64::from(link)
        );
    }
    drop(guardian);
    close_request(fixture, boot).await;
    Ok(())
}

#[tokio::test]
async fn managed_avatar_cannot_overtake_an_earlier_guardian_withdrawal() -> TestResult {
    let (fixture, boot) = household_selection::boot_browser_fixture().await;
    let mut guardian = server(&boot);
    guardian.save_cookies();
    install_browser_session(&mut guardian, &boot, fixture.account.id).await;
    let (target, detail) = dependent(
        &guardian,
        &fixture.household.slug,
        "Synthetic withdrawn authority",
    )
    .await?;
    let form = Choice::from_page(&guardian.get(&detail).await.text());
    let before = people::Entity::find_by_id(target)
        .one(&fixture.admin)
        .await?
        .unwrap();
    let key = if before.avatar_key == 7 {
        "sun"
    } else {
        "rocket"
    };
    let mut revoker = server(&boot);
    revoker.save_cookies();
    install_browser_session(&mut revoker, &boot, fixture.account.id).await;
    let html = revoker.get("/profile/guardian-declarations").await.text();
    let token = administration_overview::authenticity_token(&html).ok_or("withdrawal csrf")?;
    let document = scraper::Html::parse_document(&html);
    let actions = scraper::Selector::parse("form[action$='/withdraw']").unwrap();
    let route = document
        .select(&actions)
        .find_map(|element| element.value().attr("action"))
        .ok_or("withdrawal route missing")?;
    let blocker = fixture.admin.begin().await?;
    accounts::Entity::find_by_id(fixture.account.id)
        .lock_exclusive()
        .one(&blocker)
        .await?
        .ok_or("guardian account missing")?;
    let withdraw = async {
        revoker
            .post(route)
            .add_header("sec-fetch-site", "same-origin")
            .form(&[
                ("authenticity_token", token),
                ("revision", "1"),
                ("withdrawn", "true"),
            ])
            .await
    };
    let save = async {
        let withdrawal_waited = super::account_profile::query_waits_for_lock(
            &fixture,
            "%FROM \"accounts\"%FOR NO KEY UPDATE%",
        )
        .await?;
        let save = async {
            guardian
                .post(&format!("{detail}/avatar/choice"))
                .add_header("sec-fetch-site", "same-origin")
                .form(&form.fields(key))
                .await
        };
        tokio::pin!(save);
        let (save_waited, complete) = tokio::select! {
            reply = &mut save => (false, Some(reply)),
            waiting = super::account_profile::query_waits_for_lock(&fixture, "%FROM \"accounts\"%FOR SHARE%") => (waiting?, None),
        };
        blocker.commit().await?;
        let reply = match complete {
            Some(reply) => reply,
            None => save.await,
        };
        Ok::<_, Box<dyn std::error::Error>>((withdrawal_waited, save_waited, reply))
    };
    let (withdrawn, saved) = tokio::join!(withdraw, save);
    let (withdrawal_waited, save_waited, denied) = saved?;
    assert!(
        withdrawal_waited && save_waited,
        "withdrawal must queue ahead of the save"
    );
    assert_eq!(withdrawn.status_code(), 303, "{}", withdrawn.text());
    assert_eq!(denied.status_code(), 403, "{}", denied.text());
    assert_eq!(
        people::Entity::find_by_id(target)
            .one(&fixture.admin)
            .await?,
        Some(before)
    );
    drop((guardian, revoker));
    close_request(fixture, boot).await;
    Ok(())
}

#[tokio::test]
async fn managed_avatar_waits_for_the_declaration_before_locking_the_person() -> TestResult {
    use sea_orm::sea_query::{Expr, ExprTrait, LockBehavior, LockType, Query};

    let (fixture, boot) = household_selection::boot_browser_fixture().await;
    let mut guardian = server(&boot);
    guardian.save_cookies();
    install_browser_session(&mut guardian, &boot, fixture.account.id).await;
    let (target, detail) = dependent(
        &guardian,
        &fixture.household.slug,
        "Synthetic avatar lock order",
    )
    .await?;
    let saved_key = people::Entity::find_by_id(target)
        .one(&fixture.admin)
        .await?
        .ok_or("avatar target missing")?
        .avatar_key;
    let (choice, expected_key) = if saved_key == 7 {
        ("sun", 3)
    } else {
        ("rocket", 7)
    };
    let form = Choice::from_page(&guardian.get(&detail).await.text());
    let blocker = fixture.admin.begin().await?;
    let declaration = Query::select()
        .column("id")
        .from("guardian_declarations")
        .and_where(Expr::col("subject_person_id").eq(target))
        .lock(LockType::Update)
        .to_owned();
    blocker
        .query_one_raw(blocker.get_database_backend().build(&declaration))
        .await?
        .ok_or("guardian declaration missing")?;

    let save = async {
        guardian
            .post(&format!("{detail}/avatar/choice"))
            .add_header("sec-fetch-site", "same-origin")
            .form(&form.fields(choice))
            .await
    };
    let check_order = async {
        let waiting = super::account_profile::query_waits_for_held_lock(
            &fixture,
            "%guardian_declarations%FOR SHARE OF d%",
            &blocker,
        )
        .await?;
        let subject_is_unlocked = matches!(
            people::Entity::find_by_id(target)
                .lock_with_behavior(LockType::Share, LockBehavior::Nowait)
                .one(&blocker)
                .await,
            Ok(Some(_))
        );
        blocker.rollback().await?;
        Ok::<_, Box<dyn std::error::Error>>((waiting, subject_is_unlocked))
    };
    let (response, order) = tokio::join!(save, check_order);
    let (waiting, subject_is_unlocked) = order?;
    assert!(waiting, "the avatar save must wait for the declaration");
    assert!(
        subject_is_unlocked,
        "recovery must be able to lock the person while avatar save waits for the declaration"
    );
    assert_eq!(response.status_code(), 303, "{}", response.text());
    assert_eq!(
        people::Entity::find_by_id(target)
            .one(&fixture.admin)
            .await?
            .ok_or("avatar target missing")?
            .avatar_key,
        expected_key
    );
    drop(guardian);
    close_request(fixture, boot).await;
    Ok(())
}
