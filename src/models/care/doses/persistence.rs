use super::*;

pub(super) async fn insert_take(
    db: &DatabaseTransaction,
    household_id: i64,
    proposed: &ProposedTake,
    client_uuid: Option<&str>,
) -> Result<Option<medication_take::Model>, ApiError> {
    let now = Utc::now().naive_utc();
    let recorded_name = if proposed.historical_entry {
        None
    } else {
        [
            proposed.selected.friendly_name.as_deref(),
            proposed.selected.name.as_deref(),
        ]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|name| !name.is_empty() && !name.chars().any(char::is_control))
        .map(str::to_owned)
    };
    let alternate = if !proposed.historical_entry
        && proposed.source.medication_id != proposed.selected.id
    {
        crate::models::care::stock_identity::ExactProductIdentity::from_stock(&proposed.selected)
            .map(|product| {
                product.recorded_alternate(
                    &proposed.source_stock_portable_id,
                    &proposed.selected.portable_id,
                )
            })
    } else {
        None
    };
    let model = medication_take::ActiveModel {
        recorded_alternate_stock: Set(alternate),
        recorded_medication_name: Set(recorded_name),
        household_id: Set(household_id),
        client_uuid: Set(client_uuid.map(str::to_owned)),
        schedule_id: Set((proposed.source.kind == "schedule").then_some(proposed.source.id)),
        person_medication_id: Set(
            (proposed.source.kind == "person_medication").then_some(proposed.source.id)
        ),
        taken_from_medication_id: Set(Some(proposed.selected.id)),
        taken_from_location_id: Set(Some(proposed.selected.location_id)),
        dose_amount: Set(Some(proposed.amount)),
        dose_unit: Set(Some(proposed.unit.clone())),
        historical_entry: Set(proposed.historical_entry),
        taken_at: Set(Some(proposed.taken_at)),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    };
    if client_uuid.is_none() {
        return model
            .insert(db)
            .await
            .map(Some)
            .map_err(OperationError::from);
    }
    let statement = medication_take::Entity::insert(model)
        .on_conflict(
            sea_orm::sea_query::OnConflict::new()
                .expr(sea_orm::sea_query::Expr::cust(
                    migration::CANONICAL_CLIENT_UUID_SQL,
                ))
                .do_nothing()
                .to_owned(),
        )
        .exec_with_returning(db)
        .await;
    match statement {
        Ok(row) => Ok(Some(row)),
        Err(sea_orm::DbErr::RecordNotInserted | sea_orm::DbErr::RecordNotFound(_)) => Ok(None),
        Err(error) => Err(error.into()),
    }
}
