use super::{Application, platform};
use chrono::{NaiveDate, Utc};
use med_tracker::models::{
    _entities::{
        accounts, household_memberships, households, locations, medications, people,
        person_access_grants, person_medications, schedules,
    },
    access::{self, Actor, HouseholdScope},
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, DatabaseTransaction, EntityTrait, QueryFilter,
    QuerySelect, TransactionTrait, prelude::Decimal,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    process::{Command, Stdio},
};
use uuid::Uuid;

#[derive(Deserialize)]
struct Population {
    users: Vec<User>,
    households: Vec<Home>,
}

#[derive(Deserialize)]
struct Home {
    index: usize,
    location: String,
}

#[derive(Deserialize)]
struct User {
    index: usize,
    household: usize,
    role: Role,
    locale: String,
    person: String,
    grants: Vec<Grant>,
    medicines: [Medicine; 10],
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Role {
    Owner,
    Admin,
    Member,
}

impl Role {
    fn database(&self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Admin => "administrator",
            Self::Member => "member",
        }
    }
}

#[derive(Deserialize)]
struct Grant {
    index: usize,
    level: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Medicine {
    name: String,
    friendly_name: Option<String>,
    barcode: Option<String>,
    dmd_code: Option<String>,
    schedule: bool,
}

#[derive(Serialize)]
struct Session {
    index: usize,
    locale: String,
    slug: String,
    cookie: String,
}

#[derive(Serialize)]
struct Replay {
    origin: String,
    users: Vec<Session>,
    destinations: BTreeMap<String, String>,
}

fn node(script: &str) -> Command {
    let mut child = Command::new("node");
    child.env_clear();
    for key in ["HOME", "PATH", "TMPDIR", "SEARCH_QUALITY_DIR"] {
        if let Some(value) = std::env::var_os(key) {
            child.env(key, value);
        }
    }
    child.arg(format!("scripts/search-quality/{script}.mjs"));
    child
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "manual synthetic search evaluation"]
async fn household_search_quality() {
    let manifest = node("manifest").arg("--population").output().unwrap();
    assert!(manifest.status.success(), "population generator failed");
    let population: Population = serde_json::from_slice(&manifest.stdout)
        .unwrap_or_else(|_| panic!("invalid population manifest"));
    assert_eq!(population.users.len(), 1000);
    assert_eq!(population.households.len(), 775);
    let app = Application::new().await;
    let mut replay = Replay {
        origin: app.origin.clone(),
        users: Vec::new(),
        destinations: BTreeMap::new(),
    };
    let mut sizes = BTreeMap::new();
    for (index, home) in population.households.iter().enumerate() {
        assert_eq!(home.index, index);
        let users: Vec<_> = population
            .users
            .iter()
            .filter(|u| u.household == index)
            .collect();
        *sizes.entry(users.len()).or_insert(0) += 1;
        replay.seed_household(&app, home, users).await;
    }
    assert_eq!(sizes, BTreeMap::from([(1, 600), (2, 150), (4, 25)]));
    replay.users.sort_by_key(|u| u.index);
    assert!(replay.users.iter().map(|u| u.index).eq(0..1000));
    assert_eq!(
        replay.destinations.values().collect::<BTreeSet<_>>().len(),
        replay.destinations.len()
    );
    let mut runner = node("run").stdin(Stdio::piped()).spawn().unwrap();
    let sent = std::io::Write::write_all(
        &mut runner.stdin.take().unwrap(),
        &serde_json::to_vec(&replay).unwrap(),
    );
    let status = runner.wait().unwrap();
    app.close().await;
    assert!(
        sent.is_ok() && status.success(),
        "search quality replay failed"
    );
}

struct Participant<'a> {
    user: &'a User,
    account: accounts::Model,
    membership_id: i64,
}

async fn account(db: &DatabaseTransaction, user: &User) -> accounts::Model {
    let now = Utc::now();
    let person = people::ActiveModel {
        name: Set(user.person.clone()),
        date_of_birth: Set(NaiveDate::from_ymd_opt(1985, 2, 3)),
        person_type: Set(0),
        has_capacity: Set(true),
        created_at: Set(now.naive_utc()),
        updated_at: Set(now.naive_utc()),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap();
    accounts::ActiveModel {
        person_id: Set(person.id),
        email: Set(format!("quality-{}@example.test", Uuid::new_v4())),
        status: Set(2),
        active: Set(true),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(db)
    .await
    .unwrap()
}

impl Replay {
    fn commands(&mut self, home: usize, base: &str) {
        for (key, path) in [
            ("medication_finder", "medications/finder"),
            ("inventory", "medications"),
            ("people", "people"),
            ("locations", "locations"),
            ("reports", "reports"),
            ("add_medication", "medications/workflow"),
            ("add_person", "people/new"),
            ("schedule_workflow", "medications/workflow?intent=schedule"),
        ] {
            self.destinations
                .insert(format!("command:{home}:{key}"), format!("{base}/{path}"));
        }
    }

    async fn seed_household(&mut self, app: &Application, home: &Home, mut users: Vec<&User>) {
        users.sort_by_key(|u| !matches!(u.role, Role::Owner));
        assert_eq!(
            users
                .iter()
                .filter(|u| matches!(u.role, Role::Owner))
                .count(),
            1
        );
        let db = app.fixture.admin.begin().await.unwrap();
        let now = Utc::now().naive_utc();
        let mut participants = Vec::new();
        for user in users {
            participants.push(Participant {
                user,
                account: account(&db, user).await,
                membership_id: 0,
            });
        }
        let household = households::ActiveModel {
            created_by_account_id: Set(Some(participants[0].account.id)),
            name: Set("Synthetic household".into()),
            slug: Set(format!("quality-{}", Uuid::new_v4().simple())),
            timezone: Set("UTC".into()),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        let location = locations::ActiveModel {
            household_id: Set(household.id),
            name: Set(home.location.clone()),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(&db)
        .await
        .unwrap();
        let base = format!("/households/{}", household.slug);
        self.commands(home.index, &base);
        self.destinations.insert(
            format!("location:{}", home.index),
            format!("{base}/locations/{}", location.id),
        );
        for p in &mut participants {
            p.membership_id = household_memberships::ActiveModel {
                household_id: Set(household.id),
                person_id: Set(p.account.person_id),
                role: Set(p.user.role.database().into()),
                status: Set("active".into()),
                joined_at: Set(now),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap()
            .id;
        }
        let mut links = BTreeSet::new();
        for p in &participants {
            for grant in &p.user.grants {
                let subject = participants
                    .iter()
                    .find(|q| q.user.index == grant.index)
                    .unwrap();
                let relation = if p.user.index == grant.index {
                    "self"
                } else {
                    "family_member"
                };
                person_access_grants::ActiveModel {
                    household_id: Set(household.id),
                    household_membership_id: Set(p.membership_id),
                    person_id: Set(subject.account.person_id),
                    access_level: Set(grant.level.clone()),
                    relationship_type: Set(relation.into()),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .insert(&db)
                .await
                .unwrap();
            }
            links.extend(self.treatments(&db, &location, &base, p).await);
        }
        assert_eq!(links.len(), participants.len() * 10);
        let stored = person_medications::Entity::find()
            .select_only()
            .columns([
                person_medications::Column::PersonId,
                person_medications::Column::MedicationId,
            ])
            .filter(person_medications::Column::HouseholdId.eq(household.id))
            .filter(person_medications::Column::Active.eq(true))
            .filter(person_medications::Column::RetiredAt.is_null())
            .into_tuple::<(i64, i64)>()
            .all(&db)
            .await
            .unwrap();
        assert!(
            stored.len() == links.len() && stored.into_iter().collect::<BTreeSet<_>>() == links
        );
        db.commit().await.unwrap();
        let expected = links.into_iter().map(|(_, id)| id).collect::<BTreeSet<_>>();
        assert_eq!(expected.len(), participants.len() * 10);
        for p in participants {
            let scope = HouseholdScope {
                actor: Actor {
                    account_id: p.account.id,
                },
                household_id: household.id,
                request_id: Uuid::new_v4().to_string(),
            };
            let tenant = access::begin_browser_read(
                &app.context.db,
                &scope,
                app.context.config.settings.as_ref(),
            )
            .await
            .unwrap();
            assert!(tenant.membership().role == p.user.role.database());
            let visible = access::medication_scope(&tenant)
                .select_only()
                .column(medications::Column::Id)
                .into_tuple::<i64>()
                .all(tenant.transaction())
                .await
                .unwrap();
            assert!(visible.into_iter().collect::<BTreeSet<_>>() == expected);
            tenant.rollback().await.unwrap();
            self.users.push(Session {
                index: p.user.index,
                locale: p.user.locale.clone(),
                slug: household.slug.clone(),
                cookie: platform::fixture_session(app, p.account.id).await,
            });
        }
    }

    async fn treatments(
        &mut self,
        db: &DatabaseTransaction,
        location: &locations::Model,
        base: &str,
        participant: &Participant<'_>,
    ) -> Vec<(i64, i64)> {
        let mut links = Vec::new();
        let now = Utc::now().naive_utc();
        let person_id = participant.account.person_id;
        let person = format!("{base}/people/{person_id}");
        let index = participant.user.index;
        self.destinations
            .insert(format!("person:{index}"), person.clone());
        for (slot, item) in participant.user.medicines.iter().enumerate() {
            let med = medications::ActiveModel {
                household_id: Set(location.household_id),
                location_id: Set(location.id),
                created_by_membership_id: Set(Some(participant.membership_id)),
                name: Set(Some(item.name.clone())),
                friendly_name: Set(item.friendly_name.clone()),
                barcode: Set(item.barcode.clone()),
                dmd_code: Set(item.dmd_code.clone()),
                current_supply: Set(Some(Decimal::new(30, 0))),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(db)
            .await
            .unwrap();
            let link = person_medications::ActiveModel {
                household_id: Set(location.household_id),
                person_id: Set(person_id),
                medication_id: Set(med.id),
                active: Set(true),
                position: Set(i32::try_from(slot).unwrap()),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(db)
            .await
            .unwrap();
            links.push((person_id, med.id));
            self.destinations.insert(
                format!("medicine:{index}:{slot}"),
                format!("{base}/medications/{}", med.id),
            );
            self.destinations.insert(
                format!("assignment:{index}:{slot}"),
                format!("{person}#person_medication_{}", link.id),
            );
            if item.schedule {
                let schedule = schedules::ActiveModel {
                    household_id: Set(location.household_id),
                    person_id: Set(person_id),
                    medication_id: Set(med.id),
                    active: Set(true),
                    start_date: Set(NaiveDate::from_ymd_opt(2020, 1, 1)),
                    dose_amount: Set(Some(Decimal::ONE)),
                    dose_unit: Set(Some("dose".into())),
                    schedule_type: Set(0),
                    schedule_config: Set(json!({"times":["09:00"]})),
                    portable_id: Set(Uuid::new_v4().to_string()),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .insert(db)
                .await
                .unwrap();
                self.destinations.insert(
                    format!("schedule:{index}:{slot}"),
                    format!("{person}#schedule_{}", schedule.id),
                );
            }
        }
        links
    }
}
