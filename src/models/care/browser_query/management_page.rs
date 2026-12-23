use super::*;
use crate::models::{
    care::{
        assignments, dose_slots, guardian_declarations::page as guardians, locations,
        people::browser,
    },
    entities::account,
    identity::browser::BrowserPage,
    profile::shell_identity::{self, ShellIdentity},
};
use sea_orm::{
    Select,
    sea_query::{Asterisk, Expr, ExprTrait},
};

fn still_visible<E: EntityTrait>(
    scope: Select<E>,
    expected: usize,
) -> Result<Expr, OperationError> {
    let expected = i64::try_from(expected).map_err(|_| OperationError::Unavailable)?;
    Ok(Expr::exists(
        scope
            .select_only()
            .expr(Expr::val(1))
            .having(Expr::col(Asterisk).count().eq(expected))
            .into_query(),
    ))
}

fn current_location(tenant: &TenantTransaction, record: &location::Model) -> Expr {
    Expr::exists(
        location::Entity::find_by_id(record.id)
            .in_tenant(tenant.scope().household_id)
            .filter(location::Column::PortableId.eq(record.portable_id.clone()))
            .into_query(),
    )
}

pub(crate) async fn location_form_page(
    page: &BrowserPage,
    id: Option<&str>,
) -> Result<(Option<location::Model>, ShellIdentity), OperationError> {
    locations::authorize(&page.tenant).await?;
    let Some(id) = id else {
        return Ok((None, page.finish_layout().await?));
    };
    let record = locations::read(&page.tenant, id).await?;
    let identity = page
        .finish_actor(current_location(&page.tenant, &record))
        .await?;
    Ok((Some(record), identity))
}

pub(crate) async fn location_page(
    page: &BrowserPage,
    id: &str,
) -> Result<(location::Model, Vec<MedicationCard>, ShellIdentity), OperationError> {
    let tenant = &page.tenant;
    let record = locations::read(tenant, id).await?;
    let cards = index_at_location(tenant, record.id).await?;
    let scope = access::medication_scope(tenant)
        .filter(medication::Column::LocationId.eq(record.id))
        .filter(medication::Column::Id.eq_any(cards.iter().map(|card| card.id)));
    let identity = page
        .finish_actor(current_location(tenant, &record).and(still_visible(scope, cards.len())?))
        .await?;
    Ok((record, cards, identity))
}

pub(crate) async fn medication_form_page(
    page: &BrowserPage,
    id: &str,
) -> Result<(FormContext, ShellIdentity), OperationError> {
    let tenant = &page.tenant;
    if !can_adjust(tenant) {
        return Err(OperationError::Forbidden);
    }
    let context = form_data(tenant, Some(id)).await?;
    let stock = context.snapshot.as_ref().ok_or(OperationError::NotFound)?;
    let current =
        access::medication_scope(tenant).filter(medication::Column::Id.eq(stock.medication.id));
    let identity = page
        .finish_actor(Expr::exists(current.into_query()))
        .await?;
    Ok((context, identity))
}

pub(crate) struct WizardData {
    pub context: FormContext,
    pub account: account::Model,
    pub people: Vec<person::Model>,
    pub profiles: HashMap<i64, (dose_slots::Times, i64)>,
    pub assignment_names: std::collections::BTreeMap<i64, Vec<String>>,
}

async fn participants(tenant: &TenantTransaction) -> Result<Vec<person::Model>, OperationError> {
    Ok(access::person_queries::household_people(tenant.scope())
        .order_by_asc(person::Column::Name)
        .all(tenant.transaction())
        .await?)
}

impl WizardData {
    async fn load_assignments(
        &mut self,
        tenant: &TenantTransaction,
    ) -> Result<Expr, OperationError> {
        if self.account.preferences["wizard_person_context"].as_bool() != Some(true) {
            return Ok(Expr::val(true));
        }
        let (names, disclosure) =
            assignments::wizard_assignment_names(tenant, &self.people).await?;
        self.assignment_names = names;
        Ok(disclosure)
    }
}

pub(crate) async fn wizard_context(
    tenant: &TenantTransaction,
) -> Result<WizardData, OperationError> {
    if !medications::crud::can_create(tenant).await? {
        return Err(OperationError::Forbidden);
    }
    let mut data = WizardData {
        context: form_context(tenant, None).await?,
        account: account::Entity::find_by_id(tenant.scope().actor.account_id)
            .one(tenant.transaction())
            .await?
            .ok_or(OperationError::Unavailable)?,
        people: participants(tenant).await?,
        profiles: dose_slots::wizard_profiles(tenant).await?,
        assignment_names: Default::default(),
    };
    data.load_assignments(tenant).await?;
    Ok(data)
}

pub(crate) async fn wizard_page(
    page: &BrowserPage,
) -> Result<(WizardData, ShellIdentity), OperationError> {
    let tenant = &page.tenant;
    let people = participants(tenant).await?;
    let ids = people.iter().map(|row| row.id).collect::<Vec<_>>();
    let locked = guardians::lock(tenant, &ids).await?;
    let mut initial = browser::chooser_authority(
        page,
        &people,
        &locked,
        Expr::val(true),
        Expr::val(Vec::<i64>::new()),
    )
    .await?;
    if !access::can_manage_household(tenant) && initial.manageable.is_empty() {
        return Err(OperationError::Forbidden);
    }
    let actor = tenant.membership().person_id;
    initial.manageable.insert(actor);
    let mut data = WizardData {
        context: form_data(tenant, None).await?,
        account: initial.account,
        people,
        profiles: dose_slots::authorized_profiles(tenant, initial.manageable.into_iter().collect())
            .await?,
        assignment_names: Default::default(),
    };
    let disclosure = data.load_assignments(tenant).await?;
    let mut portraits = shell_identity::page_portraits(tenant, &[]).await?;
    let approved = browser::chooser_authority(
        page,
        &data.people,
        &locked,
        disclosure,
        portraits.current_gravatars,
    )
    .await?;
    if (!access::can_manage_household(tenant) && approved.manageable.is_empty())
        || data
            .profiles
            .keys()
            .any(|&id| id != actor && !approved.manageable.contains(&id))
        || approved.account.preferences["wizard_person_context"]
            != data.account.preferences["wizard_person_context"]
    {
        return Err(OperationError::Forbidden);
    }
    let identity = ShellIdentity::from_options(
        approved.account,
        &mut portraits.options,
        approved.current_gravatars,
    );
    Ok((data, identity))
}
