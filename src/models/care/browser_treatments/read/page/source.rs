use super::*;
use crate::models::care::{dose_occurrences::Source, person_schedules};
use crate::views::dose_occurrences::BrowserDoseOccurrence;
use crate::views::treatments::Treatment;

impl TreatmentPage {
    pub(crate) async fn schedule(
        &mut self,
        id: &str,
    ) -> Result<(Treatment, String), OperationError> {
        let tenant = &self.page.tenant;
        let scope =
            access::schedule_scope(tenant).filter(schedule::Column::PersonId.eq(self.subject.id));
        let selected = if let Ok(id) = id.parse::<i64>() {
            scope.filter(schedule::Column::Id.eq(id))
        } else {
            scope.filter(schedule::Column::PortableId.eq(id))
        };
        let key = selected
            .clone()
            .select_only()
            .column(schedule::Column::Id)
            .into_tuple::<i64>()
            .one(tenant.transaction())
            .await?
            .ok_or(OperationError::NotFound)?;
        let row = person_schedules::projection::refresh_one(tenant, key).await?;
        self.page.recheck().await?;
        if row.person_id != self.subject.id || row.retired_at.is_some() {
            return Err(OperationError::NotFound);
        }
        self.disclosure = self.disclosure.clone().and(visible(
            selected
                .filter(schedule::Column::Id.eq(row.id))
                .filter(schedule::Column::UpdatedAt.eq(row.updated_at))
                .filter(schedule::Column::MedicationId.eq(row.medication_id)),
            1,
        )?);
        self.select(Source::Schedule(row)).await
    }

    pub(crate) async fn assignment(
        &mut self,
        id: &str,
    ) -> Result<(Treatment, String), OperationError> {
        let tenant = &self.page.tenant;
        let scope = person_medication::Entity::find()
            .in_tenant(tenant.scope().household_id)
            .filter(person_medication::Column::PersonId.eq(self.subject.id))
            .filter(person_medication::Column::RetiredAt.is_null());
        let selected = if let Ok(id) = id.parse::<i64>() {
            scope.filter(person_medication::Column::Id.eq(id))
        } else {
            scope.filter(person_medication::Column::PortableId.eq(id))
        };
        let row = selected
            .clone()
            .one(tenant.transaction())
            .await?
            .ok_or(OperationError::NotFound)?;
        self.disclosure = self.disclosure.clone().and(visible(
            selected
                .filter(person_medication::Column::Id.eq(row.id))
                .filter(person_medication::Column::UpdatedAt.eq(row.updated_at))
                .filter(person_medication::Column::MedicationId.eq(row.medication_id)),
            1,
        )?);
        self.select(Source::Assignment(row)).await
    }

    async fn select(&mut self, source: Source) -> Result<(Treatment, String), OperationError> {
        let tenant = &self.page.tenant;
        let projection::PageRecord {
            treatment: record,
            original: stock,
            alternatives,
        } = projection::page_record(tenant, &self.subject, &source).await?;
        if !alternatives.is_empty() {
            self.disclosure = self
                .disclosure
                .clone()
                .and(self.alternatives(&alternatives)?);
        }
        let mut original = access::medication_scope(tenant).filter(stock_identity(&stock));
        if let Some(options) = self.form_stock.as_ref() {
            if !record.source().original_product_matches {
                return Err(OperationError::NotFound);
            }
            let selected = options
                .iter()
                .find(|row| row.id == stock.id)
                .ok_or(OperationError::Forbidden)?;
            original = original.filter(stock_identity(selected));
        }
        self.disclosure = self.disclosure.clone().and(visible(original, 1)?);
        self.management |= record.source().can_manage;
        self.selected = Some(source);
        let etag = crate::views::canonical_etag(&record)?;
        Ok((record, etag))
    }

    fn alternatives(&self, alternatives: &[medication::Model]) -> Result<Expr, OperationError> {
        let tenant = &self.page.tenant;
        let expected = alternatives.iter().fold(Condition::any(), |any, stock| {
            any.add(stock_identity(stock))
        });
        let mut query = access::medication_scope(tenant).filter(expected).filter(
            medication::Column::CurrentSupply
                .is_null()
                .or(medication::Column::CurrentSupply.gt(sea_orm::prelude::Decimal::ZERO)),
        );
        if !access::can_manage_household(tenant) {
            let schedules = schedule::Entity::find()
                .in_tenant(tenant.scope().household_id)
                .filter(schedule::Column::PersonId.eq(self.subject.id))
                .select_only()
                .column(schedule::Column::MedicationId)
                .into_query();
            let assignments = person_medication::Entity::find()
                .in_tenant(tenant.scope().household_id)
                .filter(person_medication::Column::PersonId.eq(self.subject.id))
                .select_only()
                .column(person_medication::Column::MedicationId)
                .into_query();
            query = query.filter(
                medication::Column::Id
                    .in_subquery(schedules)
                    .or(medication::Column::Id.in_subquery(assignments)),
            );
        }
        visible(query, alternatives.len())
    }

    pub(crate) async fn doses(
        &self,
        query: dose_occurrences::RangeQuery,
        secret: &std::sync::Arc<[u8]>,
    ) -> Result<Vec<BrowserDoseOccurrence>, OperationError> {
        let tenant = &self.page.tenant;
        let source = self.selected.as_ref().ok_or(OperationError::NotFound)?;
        let merged;
        let current = if let Source::Schedule(row) = source {
            merged = Source::Schedule(
                person_schedules::projection::refresh_read(tenant, row.clone()).await?,
            );
            &merged
        } else {
            source
        };
        dose_occurrences::with_dashboard_timezone(
            self.page.principal.time_zone(),
            dose_occurrences::browser_list_for_source(tenant, current, query, secret),
        )
        .await
        .map(|body| body.data)
    }
}
