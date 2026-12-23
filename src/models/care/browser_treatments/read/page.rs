use super::super::{SlotSettings, form_options};
use super::*;
use crate::models::{
    access::PersonAccess,
    authorization,
    care::{
        dose_occurrences, dose_slots,
        guardian_declarations::{GuardianEligibility, page as guardians},
    },
    entities::{notification_preference, person},
    identity::browser::BrowserPage,
    ids::PersonId,
    profile::shell_identity::{self, ShellIdentity},
};
use sea_orm::{FromQueryResult, sea_query::JoinType};
use serde_json::json;

mod index;
mod source;

pub(crate) struct TreatmentPage {
    pub(crate) page: BrowserPage,
    pub(crate) subject: person::Model,
    disclosure: Expr,
    management: bool,
    selected: Option<dose_occurrences::Source>,
    form_stock: Option<Vec<medication::Model>>,
    slots: (dose_slots::Times, i64),
}

#[derive(FromQueryResult)]
struct Guarded {
    current_gravatars: Option<Vec<i64>>,
    #[sea_orm(nested)]
    eligibility: Option<GuardianEligibility>,
}

#[derive(FromQueryResult)]
struct Subject {
    #[sea_orm(nested)]
    person: person::Model,
    revision: Option<i64>,
    breakfast: Option<chrono::NaiveTime>,
    lunch: Option<chrono::NaiveTime>,
    tea_time: Option<chrono::NaiveTime>,
    bedtime: Option<chrono::NaiveTime>,
    morning_time: Option<chrono::NaiveTime>,
    afternoon_time: Option<chrono::NaiveTime>,
    evening_time: Option<chrono::NaiveTime>,
    night_time: Option<chrono::NaiveTime>,
}

impl Subject {
    fn slots(&self) -> (dose_slots::Times, i64) {
        if let Some(revision) = self.revision {
            (
                dose_slots::Times([self.breakfast, self.lunch, self.tea_time, self.bedtime]),
                revision,
            )
        } else {
            (
                dose_slots::Times([
                    self.morning_time,
                    self.afternoon_time,
                    self.evening_time,
                    self.night_time,
                ]),
                0,
            )
        }
    }
}

impl TreatmentPage {
    pub(crate) async fn start(page: BrowserPage, id: &str) -> Result<Self, OperationError> {
        let tenant = &page.tenant;
        let people = access::person_queries::household_people(tenant.scope());
        let query = if let Ok(id) = id.parse::<i64>() {
            people.filter(person::Column::Id.eq(id))
        } else {
            people.filter(person::Column::PortableId.eq(id))
        };
        use dose_slots::profile;
        let mut selected = query
            .clone()
            .columns([
                profile::Column::Revision,
                profile::Column::Breakfast,
                profile::Column::Lunch,
                profile::Column::TeaTime,
                profile::Column::Bedtime,
            ])
            .columns([
                notification_preference::Column::MorningTime,
                notification_preference::Column::AfternoonTime,
                notification_preference::Column::EveningTime,
                notification_preference::Column::NightTime,
            ]);
        QueryTrait::query(&mut selected)
            .join(
                JoinType::LeftJoin,
                profile::Entity,
                Expr::col(profile::Column::PersonId.as_column_ref())
                    .equals(person::Column::Id.as_column_ref()),
            )
            .join(
                JoinType::LeftJoin,
                notification_preference::Entity,
                Expr::col(notification_preference::Column::PersonId.as_column_ref())
                    .equals(person::Column::Id.as_column_ref()),
            );
        let row = selected
            .into_model::<Subject>()
            .one(tenant.transaction())
            .await?
            .ok_or(OperationError::NotFound)?;
        let slots = row.slots();
        let subject = row.person;
        if !authorization::participating_person_access(
            tenant.membership(),
            &subject,
            PersonAccess::View,
        ) {
            return Err(OperationError::Forbidden);
        }
        let disclosure = Expr::exists(
            query
                .filter(person::Column::Id.eq(subject.id))
                .filter(person::Column::UpdatedAt.eq(subject.updated_at))
                .select_only()
                .column(person::Column::Id)
                .into_query(),
        );
        Ok(Self {
            page,
            subject,
            disclosure,
            management: false,
            selected: None,
            form_stock: None,
            slots,
        })
    }

    async fn management(&mut self) -> Result<bool, OperationError> {
        self.management = access::can_access_loaded_person(
            &self.page.tenant,
            &self.subject,
            PersonAccess::Manage,
        )
        .await?;
        Ok(self.management)
    }

    pub(crate) async fn slots(&mut self) -> Result<SlotSettings, OperationError> {
        if !self.management().await? {
            return Err(OperationError::Forbidden);
        }
        let (times, revision) = self.slots;
        Ok(SlotSettings {
            person_id: PersonId::from_database(self.subject.id),
            person_name: self.subject.name.clone(),
            times,
            revision,
        })
    }

    pub(crate) async fn options(
        &mut self,
        preferred: Option<i64>,
    ) -> Result<Value, OperationError> {
        let slots = self.slots().await?;
        let tenant = &self.page.tenant;
        let (options, stock) = form_options(tenant, slots).await?;
        if !stock.is_empty() {
            let mut visible_choices = access::medication_scope(tenant)
                .filter(medication::Column::Id.is_in(stock.iter().map(|row| row.id)));
            if let Some(choice) = stock.iter().find(|row| Some(row.id) == preferred) {
                visible_choices = visible_choices.filter(
                    Condition::any()
                        .add(medication::Column::Id.ne(choice.id))
                        .add(stock_identity(choice)),
                );
            }
            self.disclosure = self
                .disclosure
                .clone()
                .and(visible(visible_choices, stock.len())?);
        }
        self.form_stock = Some(stock);
        Ok(options)
    }

    pub(crate) async fn finish(self) -> Result<(BrowserPage, ShellIdentity), OperationError> {
        let tenant = &self.page.tenant;
        let identity = if self.management && tenant.membership().person_id != self.subject.id {
            let locked = guardians::lock(tenant, &[self.subject.id]).await?;
            self.page.recheck().await?;
            let mut portraits = shell_identity::page_portraits(tenant, &[]).await?;
            portraits
                .people
                .pop()
                .filter(|row| row.id == tenant.membership().person_id)
                .ok_or(OperationError::Forbidden)?;
            let (account, facts) = self
                .page
                .finish_with::<Guarded>(self.disclosure, |query| {
                    query.expr_as(portraits.current_gravatars, "current_gravatars");
                    locked.project_eligibility(query, self.subject.id);
                })
                .await?;
            if !facts
                .eligibility
                .ok_or(OperationError::Forbidden)?
                .allows_management(&account, tenant.settings())?
            {
                return Err(OperationError::Forbidden);
            }
            ShellIdentity::from_options(account, &mut portraits.options, facts.current_gravatars)
        } else {
            self.page.finish_actor(self.disclosure).await?
        };
        Ok((self.page, identity))
    }
}
