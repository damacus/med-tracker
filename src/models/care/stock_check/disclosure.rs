use super::*;
use crate::models::{identity::browser::BrowserPage, profile::shell_identity::ShellIdentity};
use sea_orm::{
    QuerySelect, QueryTrait, Select,
    sea_query::{Asterisk, Expr, ExprTrait, Query},
};

pub(crate) struct Subjects {
    medicines: HashSet<i64>,
    options: Vec<(i64, i64)>,
    location: Option<i64>,
}

impl Subjects {
    pub(crate) fn medication(id: i64) -> Self {
        Self {
            medicines: HashSet::from([id]),
            options: Vec::new(),
            location: None,
        }
    }

    pub(crate) fn for_options(parent: i64, options: impl IntoIterator<Item = i64>) -> Self {
        Self {
            options: options.into_iter().map(|id| (id, parent)).collect(),
            ..Self::medication(parent)
        }
    }

    pub(crate) fn stock(page: &Page, location: Option<i64>) -> Self {
        Self {
            medicines: page.rows.iter().map(|r| r.medication_id).collect(),
            options: page
                .rows
                .iter()
                .filter_map(|r| Some((r.option_id?, r.medication_id)))
                .collect(),
            location,
        }
    }

    pub(crate) async fn finish(self, page: &BrowserPage) -> Result<ShellIdentity, OperationError> {
        let tenant = &page.tenant;
        let mut current = Expr::val(true);
        if !self.medicines.is_empty() {
            let expected = self.medicines.len();
            let mut rows = access::medication_scope(tenant)
                .filter(medication::Column::Id.eq_any(self.medicines));
            if let Some(location) = self.location {
                rows = rows.filter(medication::Column::LocationId.eq(location));
            }
            current = visible(rows, expected)?;
        }
        if !self.options.is_empty() {
            let expected = Query::select()
                .column(Asterisk)
                .from_values(self.options.iter().copied(), "displayed_options")
                .to_owned();
            let rows = dosage::Entity::find()
                .in_tenant(tenant.scope().household_id)
                .filter(
                    Expr::tuple([
                        Expr::col(dosage::Column::Id.as_column_ref()),
                        Expr::col(dosage::Column::MedicationId.as_column_ref()),
                    ])
                    .in_subquery(expected),
                );
            current = current.and(visible(rows, self.options.len())?);
        }
        page.finish_actor(current).await
    }
}

fn visible<E: EntityTrait>(rows: Select<E>, expected: usize) -> Result<Expr, OperationError> {
    let count = i64::try_from(expected).map_err(|_| OperationError::Unavailable)?;
    Ok(Expr::exists(
        rows.select_only()
            .expr(Expr::val(1))
            .having(Expr::col(Asterisk).count().eq(count))
            .into_query(),
    ))
}
