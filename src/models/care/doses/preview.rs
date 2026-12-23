use super::*;
use crate::models::{
    authorization, care::browser_treatments, entities::person, identity::browser::BrowserPage,
};
use loco_rs::model::TenantQueryExt;
use sea_orm::{
    QueryTrait,
    sea_query::{Expr, ExprTrait},
};

pub(crate) struct PreviewStock<'a> {
    page: &'a BrowserPage,
    stock: medication::Model,
}

impl<'a> PreviewStock<'a> {
    pub(crate) async fn load(page: &'a BrowserPage, id: &str) -> Result<Self, OperationError> {
        let query = access::medication_scope(&page.tenant);
        let query = match id.parse::<i64>() {
            Ok(id) => query.filter(medication::Column::Id.eq(id)),
            Err(_) => query.filter(medication::Column::PortableId.eq(id)),
        };
        let stock = query
            .one(page.tenant.transaction())
            .await?
            .ok_or(OperationError::NotFound)?;
        Ok(Self { page, stock })
    }

    pub(crate) async fn finish(&self, current: Expr) -> Result<(), OperationError> {
        let stock = access::medication_scope(&self.page.tenant)
            .filter(medication::Column::Id.eq(self.stock.id))
            .filter(medication::Column::PortableId.eq(&self.stock.portable_id))
            .select_only()
            .column(medication::Column::Id)
            .into_query();
        self.page
            .finish_query(Expr::exists(stock).and(current))
            .await
    }

    pub(crate) async fn offsets(&self) -> Result<(), OperationError> {
        self.finish(Expr::val(true)).await
    }

    pub(crate) async fn preview(
        &self,
        kind: &str,
        id: &str,
        taken_at: DateTime<chrono_tz::Tz>,
    ) -> Result<BrowserDosePreview, OperationError> {
        let tenant = &self.page.tenant;
        let household = tenant.scope().household_id;
        let source = DoseSource::parse(kind, id).map_err(|_| OperationError::NotFound)?;
        let (source, current) = match source {
            DoseSource::Assignment(AssignmentId(key)) => {
                let query = person_medication::Entity::find()
                    .in_tenant(household)
                    .filter(person_medication::Column::MedicationId.eq(self.stock.id))
                    .filter(
                        person_medication::Column::PersonId
                            .in_subquery(access::participating_people(tenant.membership())),
                    );
                let query = match key {
                    SourceId::Database(id) => query.filter(person_medication::Column::Id.eq(id)),
                    SourceId::Portable(id) => {
                        query.filter(person_medication::Column::PortableId.eq(id))
                    }
                };
                let row = query
                    .clone()
                    .one(tenant.transaction())
                    .await?
                    .ok_or(OperationError::NotFound)?;
                let current = query
                    .filter(person_medication::Column::Id.eq(row.id))
                    .filter(person_medication::Column::PersonId.eq(row.person_id))
                    .filter(person_medication::Column::UpdatedAt.eq(row.updated_at))
                    .filter(person_medication::Column::Active.eq(row.active))
                    .filter(match row.retired_at {
                        Some(at) => person_medication::Column::RetiredAt.eq(at),
                        None => person_medication::Column::RetiredAt.is_null(),
                    })
                    .select_only()
                    .column(person_medication::Column::Id)
                    .into_query();
                (source_from_assignment(row), Expr::exists(current))
            }
            DoseSource::Schedule(ScheduleId(key)) => {
                let query = schedule::Entity::find()
                    .in_tenant(household)
                    .filter(schedule::Column::ExecutionEndedAt.is_null())
                    .filter(schedule::Column::MedicationId.eq(self.stock.id))
                    .filter(
                        schedule::Column::PersonId
                            .in_subquery(access::participating_people(tenant.membership())),
                    );
                let query = match key {
                    SourceId::Database(id) => query.filter(schedule::Column::Id.eq(id)),
                    SourceId::Portable(id) => query.filter(schedule::Column::PortableId.eq(id)),
                };
                let row = query
                    .clone()
                    .one(tenant.transaction())
                    .await?
                    .ok_or(OperationError::NotFound)?;
                let current = query
                    .filter(schedule::Column::Id.eq(row.id))
                    .filter(schedule::Column::PersonId.eq(row.person_id))
                    .filter(schedule::Column::UpdatedAt.eq(row.updated_at))
                    .filter(schedule::Column::Active.eq(row.active))
                    .filter(match row.retired_at {
                        Some(at) => schedule::Column::RetiredAt.eq(at),
                        None => schedule::Column::RetiredAt.is_null(),
                    })
                    .select_only()
                    .column(schedule::Column::Id)
                    .into_query();
                let current = Expr::exists(current);
                if let Some(plan) = row.person_schedule_id.as_deref() {
                    let (projected, approved) = browser_treatments::page_preview_schedule(
                        tenant,
                        &self.stock,
                        row.id,
                        row.person_id,
                        plan,
                    )
                    .await?;
                    (source_from_schedule(projected), current.and(approved))
                } else {
                    (source_from_schedule(row), current)
                }
            }
        };
        let subject = access::person_queries::household_people(tenant.scope())
            .filter(person::Column::Id.eq(source.person_id))
            .one(tenant.transaction())
            .await?
            .ok_or(OperationError::NotFound)?;
        if !authorization::participating_person_access(
            tenant.membership(),
            &subject,
            PersonAccess::View,
        ) {
            return Err(OperationError::NotFound);
        }
        if !authorization::participating_person_access(
            tenant.membership(),
            &subject,
            PersonAccess::Record,
        ) {
            return Err(OperationError::Forbidden);
        }
        self.finish(current).await?;
        let source_date = taken_at
            .with_timezone(&source.zone.unwrap_or(taken_at.timezone()))
            .date_naive();
        let mut preview = preview_source(source, source_date);
        preview.available &= taken_at.with_timezone(&Utc) <= Utc::now() + Duration::hours(1);
        Ok(preview)
    }
}
