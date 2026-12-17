use super::*;

fn text<'a>(operation: &'a Operation, field: &str) -> Result<&'a str, OperationError> {
    operation
        .attributes
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| OperationError::Validation {
            details: json!({"code":"unprocessable_content","message":"Attributes are invalid"}),
        })
}
fn id(operation: &Operation) -> Result<&str, OperationError> {
    operation.id.as_deref().ok_or(OperationError::NotFound)
}
pub async fn apply(
    tenant: &TenantTransaction,
    operation: &Operation,
    zone: chrono_tz::Tz,
    secret: Option<&std::sync::Arc<[u8]>>,
    provenance: &CredentialProvenance,
    takes: &mut Vec<medication_take::Model>,
) -> Result<SyncResult, OperationError> {
    let attribution = Some(provenance);
    match operation.resource_type.as_str() {
        "measurement" => measurements::apply(tenant, operation, provenance).await,
        "medication_take" => {
            let invalid = |message: &str| OperationError::Validation {
                details: json!({"code":"unprocessable_content","message":message}),
            };
            if operation.attributes.keys().any(|field| {
                !matches!(
                    field.as_str(),
                    "client_uuid"
                        | "source_type"
                        | "source_id"
                        | "taken_at"
                        | "dose_amount"
                        | "dose_unit"
                        | "taken_from_medication_id"
                )
            }) {
                return Err(invalid("unknown medication_take field"));
            }
            if operation
                .attributes
                .get("client_uuid")
                .is_some_and(|value| {
                    !value
                        .as_str()
                        .is_some_and(|value| uuid::Uuid::parse_str(value).is_ok())
                })
            {
                return Err(invalid("invalid client_uuid"));
            }
            if operation
                .attributes
                .get("dose_amount")
                .is_some_and(|value| !value.is_string())
            {
                return Err(invalid("dose_amount must be a string"));
            }
            if operation
                .attributes
                .get("dose_unit")
                .is_some_and(|value| !value.as_str().is_some_and(|value| !value.is_empty()))
            {
                return Err(invalid("invalid dose_unit"));
            }
            if operation
                .attributes
                .get("taken_from_medication_id")
                .is_some_and(|value| !value.as_i64().is_some_and(|value| value > 0))
            {
                return Err(invalid("invalid taken_from_medication_id"));
            }
            let take = doses::TakeInput {
                client_uuid: operation
                    .attributes
                    .get("client_uuid")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                source_type: text(operation, "source_type")?.into(),
                source_id: text(operation, "source_id")?.into(),
                taken_at: text(operation, "taken_at")?.into(),
                dose_amount: operation
                    .attributes
                    .get("dose_amount")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                dose_unit: operation
                    .attributes
                    .get("dose_unit")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                taken_from_medication_id: operation
                    .attributes
                    .get("taken_from_medication_id")
                    .and_then(Value::as_i64),
                expected_effective_amount: None,
                expected_effective_unit: None,
            }
            .attempt()?;
            let outcome =
                doses::execute_attempt_in_timezone(tenant, take, zone, attribution).await?;
            let (row, replayed) = match outcome {
                doses::Outcome::Created(row) => (row, false),
                doses::Outcome::Replayed(row) => (row, true),
            };
            let value = result(
                "MedicationTake",
                row.id,
                Some(&row.portable_id),
                None,
                Some(replayed),
            );
            takes.push(row);
            Ok(value)
        }
        "location" => {
            if operation.action == "create" {
                let row = locations::create(
                    tenant,
                    locations::LocationInput::from_fields(operation.attributes.clone()),
                    attribution,
                )
                .await?;
                let (_, etag) = locations::representation(&row);
                return Ok(result(
                    "Location",
                    row.id,
                    Some(&row.portable_id),
                    Some(etag),
                    None,
                ));
            }
            if !access::can_manage_household(tenant) {
                return Err(OperationError::Forbidden);
            }
            let row = locations::read(tenant, id(operation)?).await?;
            let (_, etag) = locations::representation(&row);
            required_etag(operation, &etag)?;
            if operation.action == "delete" {
                if !operation.attributes.is_empty() {
                    return Err(OperationError::Validation {
                        details: json!({"code":"unprocessable_content","message":"Location attributes are invalid"}),
                    });
                }
                locations::retire(tenant, id(operation)?, &etag, attribution).await?;
                Ok(result(
                    "Location",
                    row.id,
                    Some(&row.portable_id),
                    None,
                    None,
                ))
            } else {
                let row = locations::update(
                    tenant,
                    id(operation)?,
                    locations::LocationInput::from_fields(operation.attributes.clone()),
                    &etag,
                    attribution,
                )
                .await?;
                let (_, etag) = locations::representation(&row);
                Ok(result(
                    "Location",
                    row.id,
                    Some(&row.portable_id),
                    Some(etag),
                    None,
                ))
            }
        }
        "person" => {
            let mut previous_etag = None;
            let row = if operation.action == "create" {
                let today = chrono::Utc::now()
                    .with_timezone(&doses::app_zone(tenant.settings()))
                    .date_naive();
                let input = serde_json::from_value::<people::DependentInput>(Value::Object(
                    operation.attributes.clone(),
                ))
                .map_err(|_| OperationError::Validation {
                    details: json!({"errors":{"person":["contains unsupported or invalid fields"]}}),
                })?;
                let command = people::CreateDependent::from_input(input, today)?;
                people::create(tenant, command, today, attribution).await?
            } else {
                people::authorize_update(tenant, id(operation)?).await?;
                let (_, etag) = people::read(tenant, id(operation)?, zone).await?;
                required_etag(operation, &etag)?;
                previous_etag = Some(etag);
                people::update(
                    tenant,
                    id(operation)?,
                    people::PersonUpdateInput::from_fields(&operation.attributes),
                    chrono::Utc::now()
                        .with_timezone(&doses::app_zone(tenant.settings()))
                        .date_naive(),
                    attribution,
                )
                .await?
            };
            let (_, etag) = people::representation(tenant, &row, zone).await?;
            let replayed = previous_etag.as_ref() == Some(&etag);
            Ok(result(
                "Person",
                row.id,
                Some(&row.portable_id),
                Some(etag),
                Some(replayed),
            ))
        }
        "medication_dosage_option" => {
            let input = dosages::DosageInput::from_fields(
                &operation.attributes,
                operation.action == "create",
            );
            let row = if operation.action == "create" {
                dosages::create(tenant, input, attribution).await?
            } else {
                if !dosages::can_manage(tenant).await? {
                    return Err(OperationError::Forbidden);
                }
                let (_, etag) = dosages::read(tenant, id(operation)?).await?;
                required_etag(operation, &etag)?;
                dosages::update(tenant, id(operation)?, input, Some(&etag), attribution).await?
            };
            let (_, etag) = dosages::represent(tenant, &row).await?;
            Ok(result(
                "MedicationDosageOption",
                row.id,
                Some(&row.portable_id),
                Some(etag),
                None,
            ))
        }
        "schedule" | "person_medication" => {
            Box::pin(super::sources::apply(tenant, operation, provenance)).await
        }
        "medication" => Box::pin(super::medicines::apply(tenant, operation, provenance)).await,
        "medication_pause_period" => {
            Box::pin(super::pauses::apply(tenant, operation, provenance)).await
        }
        "medication_dose_occurrence" => {
            Box::pin(super::occurrences::apply(
                tenant, operation, secret, provenance,
            ))
            .await
        }
        "health_event" => Box::pin(health_events::apply(tenant, operation, provenance)).await,
        "condition" => Box::pin(apply_condition(tenant, operation, provenance)).await,
        "health_event_entry" => {
            Box::pin(apply_health_event_entry(tenant, operation, provenance)).await
        }
        "health_event_dose_link" => {
            Box::pin(apply_health_event_dose_link(tenant, operation, provenance)).await
        }
        "health_event_condition" => {
            Box::pin(apply_health_event_condition(tenant, operation, provenance)).await
        }
        "health_event_relation" => {
            Box::pin(apply_health_event_relation(tenant, operation, provenance)).await
        }
        "medication_review_prompt" => {
            Box::pin(review_prompts::apply(tenant, operation, provenance)).await
        }
        _ => Err(OperationError::Forbidden),
    }
}

async fn apply_condition(
    tenant: &TenantTransaction,
    operation: &Operation,
    provenance: &CredentialProvenance,
) -> Result<SyncResult, OperationError> {
    use crate::models::care::conditions;
    match operation.action.as_str() {
        "create" => {
            let attrs = conditions::parse_attributes(&operation.attributes, true)?;
            let (row, _, etag) = conditions::create(tenant, attrs, provenance).await?;
            Ok(result(
                "Condition",
                row.id,
                Some(&row.portable_id),
                Some(etag),
                Some(false),
            ))
        }
        "update" => {
            let cond_id = id(operation)?;
            let attrs = conditions::parse_attributes(&operation.attributes, false)?;
            let (row, _, etag, replayed) = conditions::update(
                tenant,
                cond_id,
                operation.if_match.as_deref(),
                attrs,
                provenance,
            )
            .await?;
            Ok(result(
                "Condition",
                row.id,
                Some(&row.portable_id),
                Some(etag),
                Some(replayed),
            ))
        }
        "delete" => {
            if !operation.attributes.is_empty() {
                return Err(OperationError::Validation {
                    details: json!({"code":"unprocessable_content","message":"Condition attributes are invalid"}),
                });
            }
            let cond_id = id(operation)?;
            let (row, _) =
                conditions::delete(tenant, cond_id, operation.if_match.as_deref(), provenance)
                    .await?;
            Ok(result(
                "Condition",
                row.id,
                Some(&row.portable_id),
                None,
                None,
            ))
        }
        _ => Err(OperationError::Forbidden),
    }
}

async fn find_entry_parent_id(
    tenant: &TenantTransaction,
    entry_id: &str,
) -> Result<(i64, String), OperationError> {
    use crate::models::entities::health_event_entry;
    use loco_rs::model::TenantQueryExt;
    if !doses::valid_identifier(entry_id) {
        return Err(OperationError::NotFound);
    }
    let query = health_event_entry::Entity::find().in_tenant(tenant.scope().household_id);
    let query = if let Ok(num) = entry_id.parse::<i64>() {
        query.filter(health_event_entry::Column::Id.eq(num))
    } else {
        query.filter(health_event_entry::Column::PortableId.eq(entry_id))
    };
    let row = query
        .one(tenant.transaction())
        .await?
        .ok_or(OperationError::NotFound)?;
    Ok((row.id, row.health_event_id.to_string()))
}

async fn apply_health_event_entry(
    tenant: &TenantTransaction,
    operation: &Operation,
    provenance: &CredentialProvenance,
) -> Result<SyncResult, OperationError> {
    use crate::models::care::health_events::entries;
    match operation.action.as_str() {
        "create" => {
            let attrs = entries::parse_attributes(&operation.attributes, true, true)?;
            let event_id = attrs.health_event_id.clone().unwrap();
            let (entry, _, etag) =
                entries::create(tenant, &event_id, None, attrs, provenance).await?;
            Ok(result(
                "HealthEventEntry",
                entry.id,
                Some(&entry.portable_id),
                Some(etag),
                Some(false),
            ))
        }
        "update" => {
            let entry_id = id(operation)?;
            let attrs = entries::parse_attributes(&operation.attributes, false, false)?;
            let (_, event_id) = find_entry_parent_id(tenant, entry_id).await?;
            let (entry, _, etag, replayed) = entries::update(
                tenant,
                &event_id,
                entry_id,
                None,
                operation.if_match.as_deref(),
                attrs,
                provenance,
            )
            .await?;
            Ok(result(
                "HealthEventEntry",
                entry.id,
                Some(&entry.portable_id),
                Some(etag),
                Some(replayed),
            ))
        }
        "delete" => {
            if !operation.attributes.is_empty() {
                return Err(OperationError::Validation {
                    details: json!({"code":"unprocessable_content","message":"Entry attributes are invalid"}),
                });
            }
            let entry_id = id(operation)?;
            let (pk, event_id) = find_entry_parent_id(tenant, entry_id).await?;
            entries::delete(
                tenant,
                &event_id,
                entry_id,
                None,
                operation.if_match.as_deref(),
                provenance,
            )
            .await?;
            Ok(result("HealthEventEntry", pk, None, None, None))
        }
        _ => Err(OperationError::Forbidden),
    }
}

async fn apply_health_event_dose_link(
    tenant: &TenantTransaction,
    operation: &Operation,
    provenance: &CredentialProvenance,
) -> Result<SyncResult, OperationError> {
    use crate::models::care::health_events::links;
    use crate::models::entities::health_event_dose_link;
    use loco_rs::model::TenantQueryExt;
    match operation.action.as_str() {
        "create" => {
            if operation.attributes.keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "health_event_id" | "medication_take_id" | "entry_id" | "reason"
                )
            }) {
                return Err(OperationError::Validation {
                    details: json!({"code":"unprocessable_content","message":"Dose link attributes are invalid"}),
                });
            }
            let event_id = text(operation, "health_event_id")?;
            let take_id = text(operation, "medication_take_id")?;
            let entry_id = operation.attributes.get("entry_id").and_then(Value::as_str);
            let reason = operation
                .attributes
                .get("reason")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let (link, _, etag) = links::create_dose_link(
                tenant,
                event_id,
                None,
                operation.if_match.as_deref(),
                links::DoseLinkInput {
                    medication_take_id: take_id,
                    entry_id,
                    reason,
                },
                provenance,
            )
            .await?;
            Ok(result(
                "HealthEventDoseLink",
                link.id,
                Some(&link.id.to_string()),
                Some(etag),
                Some(false),
            ))
        }
        "delete" => {
            let link_id = id(operation)?
                .parse::<i64>()
                .map_err(|_| OperationError::NotFound)?;
            let link = health_event_dose_link::Entity::find()
                .in_tenant(tenant.scope().household_id)
                .filter(health_event_dose_link::Column::Id.eq(link_id))
                .one(tenant.transaction())
                .await?
                .ok_or(OperationError::NotFound)?;
            links::delete_dose_link(
                tenant,
                &link.health_event_id.to_string(),
                &link.id.to_string(),
                None,
                operation.if_match.as_deref(),
                provenance,
            )
            .await?;
            Ok(result(
                "HealthEventDoseLink",
                link.id,
                Some(&link.id.to_string()),
                None,
                None,
            ))
        }
        _ => Err(OperationError::Forbidden),
    }
}

async fn apply_health_event_condition(
    tenant: &TenantTransaction,
    operation: &Operation,
    provenance: &CredentialProvenance,
) -> Result<SyncResult, OperationError> {
    use crate::models::care::health_events::links;
    use crate::models::entities::health_event_condition;
    use loco_rs::model::TenantQueryExt;
    match operation.action.as_str() {
        "create" => {
            if operation
                .attributes
                .keys()
                .any(|k| !matches!(k.as_str(), "health_event_id" | "condition_id" | "notes"))
            {
                return Err(OperationError::Validation {
                    details: json!({"code":"unprocessable_content","message":"Condition link attributes are invalid"}),
                });
            }
            let event_id = text(operation, "health_event_id")?;
            let condition_id = text(operation, "condition_id")?;
            let notes = operation
                .attributes
                .get("notes")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let (link, _, etag) = links::link_condition(
                tenant,
                event_id,
                None,
                operation.if_match.as_deref(),
                condition_id,
                notes,
                provenance,
            )
            .await?;
            Ok(result(
                "HealthEventCondition",
                link.id,
                Some(&link.id.to_string()),
                Some(etag),
                Some(false),
            ))
        }
        "delete" => {
            let link_id = id(operation)?
                .parse::<i64>()
                .map_err(|_| OperationError::NotFound)?;
            let link = health_event_condition::Entity::find()
                .in_tenant(tenant.scope().household_id)
                .filter(health_event_condition::Column::Id.eq(link_id))
                .one(tenant.transaction())
                .await?
                .ok_or(OperationError::NotFound)?;
            links::unlink_condition(
                tenant,
                &link.health_event_id.to_string(),
                &link.condition_id.to_string(),
                None,
                operation.if_match.as_deref(),
                provenance,
            )
            .await?;
            Ok(result(
                "HealthEventCondition",
                link.id,
                Some(&link.id.to_string()),
                None,
                None,
            ))
        }
        _ => Err(OperationError::Forbidden),
    }
}

async fn apply_health_event_relation(
    tenant: &TenantTransaction,
    operation: &Operation,
    provenance: &CredentialProvenance,
) -> Result<SyncResult, OperationError> {
    use crate::models::care::health_events::links;
    use crate::models::entities::health_event_relation;
    use crate::views::health_events::HealthEventRelationKind;
    use loco_rs::model::TenantQueryExt;
    match operation.action.as_str() {
        "create" => {
            if operation.attributes.keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "health_event_id" | "related_health_event_id" | "relation_kind"
                )
            }) {
                return Err(OperationError::Validation {
                    details: json!({"code":"unprocessable_content","message":"Relation attributes are invalid"}),
                });
            }
            let event_id = text(operation, "health_event_id")?;
            let related_id = text(operation, "related_health_event_id")?;
            let kind = match operation.attributes.get("relation_kind") {
                None => HealthEventRelationKind::Related,
                Some(Value::String(s)) => {
                    HealthEventRelationKind::parse(s).ok_or_else(|| OperationError::Validation {
                        details: json!({"code":"unprocessable_content","message":"Invalid relation_kind"}),
                    })?
                }
                Some(_) => {
                    return Err(OperationError::Validation {
                        details: json!({"code":"unprocessable_content","message":"Invalid relation_kind"}),
                    });
                }
            };
            let (link, _, etag) = links::link_relation(
                tenant,
                event_id,
                None,
                operation.if_match.as_deref(),
                related_id,
                kind,
                provenance,
            )
            .await?;
            Ok(result(
                "HealthEventRelation",
                link.id,
                Some(&link.id.to_string()),
                Some(etag),
                Some(false),
            ))
        }
        "delete" => {
            let link_id = id(operation)?
                .parse::<i64>()
                .map_err(|_| OperationError::NotFound)?;
            let link = health_event_relation::Entity::find()
                .in_tenant(tenant.scope().household_id)
                .filter(health_event_relation::Column::Id.eq(link_id))
                .one(tenant.transaction())
                .await?
                .ok_or(OperationError::NotFound)?;
            links::unlink_relation(
                tenant,
                &link.health_event_id.to_string(),
                &link.related_health_event_id.to_string(),
                None,
                operation.if_match.as_deref(),
                provenance,
            )
            .await?;
            Ok(result(
                "HealthEventRelation",
                link.id,
                Some(&link.id.to_string()),
                None,
                None,
            ))
        }
        _ => Err(OperationError::Forbidden),
    }
}
