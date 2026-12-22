use super::{
    Inventory, MovedLocations, inventory_name, inventory_rows, moved_location_ids, moved_names,
};
use crate::models::{
    access::{self, PersonAccess, TenantTransaction},
    entities::medication,
    errors::OperationError,
    identity::browser::BrowserPage,
    profile::shell_identity::ShellIdentity,
};
use sea_orm::{
    ColumnTrait, QueryFilter, QuerySelect, QueryTrait, Select,
    sea_query::{Asterisk, Expr, ExprTrait},
};

pub(crate) struct InventoryRead {
    pub inventory: Inventory,
    pub moved: Option<InventoryMove>,
    pub can_assign: bool,
    pub can_manage: bool,
    pub can_create: bool,
}

pub(crate) struct InventoryMove {
    pub name: String,
    pub location_id: i64,
    pub locations: MovedLocations,
}

struct Notice {
    banner: InventoryMove,
    outside_filter_id: Option<i64>,
}

pub(crate) async fn inventory_page(
    page: &BrowserPage,
    location_id: Option<i64>,
    category: Option<&str>,
    moved: Option<(i64, i64, Option<i64>)>,
) -> Result<(InventoryRead, ShellIdentity), OperationError> {
    let tenant = &page.tenant;
    let inventory = inventory_rows(tenant, location_id, category).await?;
    let notice = match moved {
        Some((id, from, to)) => moved_notice(tenant, &inventory, id, from, to).await?,
        None => None,
    };
    let can_assign = access::has_person_access(tenant, PersonAccess::Manage).await?;
    let filtered = location_id.is_some() || category.is_some_and(|value| !value.is_empty());
    let current = disclosure(tenant, &inventory, notice.as_ref(), filtered)?;
    let shell_identity = page.finish_actor(current).await?;
    let can_manage = access::can_manage_household(tenant);
    let read = InventoryRead {
        inventory,
        moved: notice.map(|notice| notice.banner),
        can_assign,
        can_manage,
        can_create: can_manage || can_assign,
    };
    Ok((read, shell_identity))
}

async fn moved_notice(
    tenant: &TenantTransaction,
    inventory: &Inventory,
    id: i64,
    from: i64,
    to: Option<i64>,
) -> Result<Option<Notice>, OperationError> {
    let (name, location_id, outside_filter_id) =
        if let Some(card) = inventory.medications.iter().find(|card| card.id == id) {
            (card.name.clone(), card.location_id, None)
        } else {
            let item = access::medication_scope(tenant)
                .filter(medication::Column::Id.eq(id))
                .select_only()
                .columns([
                    medication::Column::LocationId,
                    medication::Column::FriendlyName,
                    medication::Column::Name,
                ])
                .into_tuple::<(i64, Option<String>, Option<String>)>()
                .one(tenant.transaction())
                .await?;
            let Some((location_id, friendly, name)) = item else {
                return Ok(None);
            };
            (inventory_name(friendly, name), location_id, Some(id))
        };
    let Some(ids) = moved_location_ids(tenant, id, from, to).await? else {
        return Ok(None);
    };
    Ok(
        moved_names(&inventory.locations, ids).map(|locations| Notice {
            banner: InventoryMove {
                name,
                location_id,
                locations,
            },
            outside_filter_id,
        }),
    )
}

fn visible_count(
    rows: Select<medication::Entity>,
    count: Expr,
    expected: usize,
) -> Result<Expr, OperationError> {
    let expected = i64::try_from(expected).map_err(|_| OperationError::Unavailable)?;
    Ok(Expr::exists(
        rows.select_only()
            .expr(Expr::val(1))
            .having(count.eq(expected))
            .into_query(),
    ))
}

fn disclosure(
    tenant: &TenantTransaction,
    inventory: &Inventory,
    notice: Option<&Notice>,
    filtered: bool,
) -> Result<Expr, OperationError> {
    let mut current = Expr::val(true);
    let extra = notice.and_then(|notice| notice.outside_filter_id);
    let count = inventory.medications.len() + usize::from(extra.is_some());
    if count != 0 {
        let ids = inventory
            .medications
            .iter()
            .map(|card| card.id)
            .chain(extra);
        let medications =
            access::medication_scope(tenant).filter(medication::Column::Id.eq_any(ids));
        current = visible_count(medications, Expr::col(Asterisk).count(), count)?;
    }
    if filtered && !inventory.categories.is_empty() {
        let categories = access::medication_scope(tenant)
            .filter(medication::Column::Category.eq_any(inventory.categories.iter().cloned()));
        current = current.and(visible_count(
            categories,
            Expr::col(medication::Column::Category.as_column_ref()).count_distinct(),
            inventory.categories.len(),
        )?);
    }
    Ok(current)
}
