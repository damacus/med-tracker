use super::*;
use crate::controllers::shell::{ShellView as TeraView, ShellViewEngine as ViewEngine};
use crate::models::{
    access,
    care::{assignments, dosages, medication_lookup, treatments},
    entities::{account, dosage, person},
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder};
use serde_json::{Value, json};

const ERROR_FIELDS: &[(&str, u8)] = &[
    ("name", 0),
    ("friendly_name", 0),
    ("description", 0),
    ("location_id", 0),
    ("person_id", 1),
    ("dose_amount", 1),
    ("dose_unit", 1),
    ("schedule_type", 1),
    ("start_date", 1),
    ("end_date", 1),
    ("tapering_plan", 1),
    ("current_supply", 2),
    ("reorder_threshold", 2),
    ("warnings", 3),
];
const STALE_DOSE_SLOTS: &str = "stale_dose_slots";

pub(super) async fn open(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    token: &CsrfToken,
    view: &TeraView,
    request: WizardRequest<'_>,
) -> Response {
    let WizardRequest {
        slug,
        request_id,
        mut draft,
        error,
        language,
    } = request;
    let structured_errors = matches!(error, Some(OperationError::Validation { details }) if details["errors"].is_object());
    let field_errors = if structured_errors {
        management::errors(error)
            .into_iter()
            .filter(|entry| {
                ERROR_FIELDS
                    .iter()
                    .any(|(field, _)| entry["field"] == *field)
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    if matches!(error, Some(OperationError::Conflict { code, .. }) if code == STALE_DOSE_SLOTS) {
        draft.insert("wizard_step".into(), "1".into());
    } else if let Some((_, step)) = field_errors.first().and_then(|entry| {
        ERROR_FIELDS
            .iter()
            .find(|(field, _)| entry["field"] == *field)
    }) {
        draft.insert("wizard_step".into(), step.to_string());
    }
    let (principal, tenant) = match begin(ctx, session, slug, &request_id).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    match medications::crud::can_create(&tenant).await {
        Ok(true) => {}
        Ok(false) => return operation_error(OperationError::Forbidden),
        Err(error) => return operation_error(error),
    }
    let context = match browser_query::form_context(&tenant, None).await {
        Ok(value) => value,
        Err(error) => return operation_error(error),
    };
    let account = match account::Entity::find_by_id(principal.account_id())
        .one(tenant.transaction())
        .await
    {
        Ok(Some(value)) => value,
        _ => return unavailable(),
    };
    let person_context_enabled =
        account.preferences["wizard_person_context"].as_bool() == Some(true);
    let wizard_variant = match account.preferences["wizard_variant"].as_str() {
        Some("modal") => "modal",
        Some("slideover") => "slideover",
        _ => "fullpage",
    };
    let duplicate_choices = if error.is_some() && !forms::field(&draft, "name").is_empty() {
        let candidate = medication_lookup::StockMatchCandidate {
            barcode: forms::field(&draft, "barcode").to_owned(),
            code: forms::field(&draft, "dmd_code").to_owned(),
            name: forms::field(&draft, "name").to_owned(),
            display: String::new(),
            package_unit: None,
        };
        match medication_lookup::stock_matches(&tenant, &candidate).await {
            Ok(rows) => rows.into_iter().map(|row| json!({"name":row.friendly_name.as_deref().filter(|name|!name.is_empty()).or(row.name.as_deref()).unwrap_or("Medication"),"location":context.locations.iter().find(|location|location.id==row.location_id).map(|location|location.name.as_str()).unwrap_or("Location"),"path":format!("/households/{slug}/medications/{}?refill=true",row.id)})).collect::<Vec<_>>(),
            Err(error) => return operation_error(error),
        }
    } else {
        Vec::new()
    };
    let people = match access::person_queries::household_people(tenant.scope())
        .filter(person::Column::Id.in_subquery(access::participating_people(tenant.membership())))
        .order_by_asc(person::Column::Name)
        .all(tenant.transaction())
        .await
    {
        Ok(value) => value,
        Err(_) => return unavailable(),
    };
    let today = chrono::Utc::now()
        .with_timezone(&principal.time_zone())
        .date_naive();
    let default_system = if draft
        .get("dmd_code")
        .is_some_and(|code| !code.trim().is_empty())
    {
        "https://dmd.nhs.uk"
    } else {
        ""
    };
    for (key, value) in [
        ("name", ""),
        ("friendly_name", ""),
        ("description", ""),
        ("warnings", ""),
        ("barcode", ""),
        ("dmd_code", ""),
        ("dmd_system", default_system),
        ("dmd_concept_class", ""),
        ("category", ""),
        ("dose_amount", ""),
        ("dose_unit", "tablet"),
        ("current_supply", ""),
        ("reorder_threshold", "0"),
        ("schedule_type", "multiple_daily"),
        ("times", "08:00, 20:00"),
        ("frequency", "Twice daily"),
        ("max_daily_doses", "2"),
        ("min_hours_between_doses", "6"),
        ("dates", ""),
        ("person_id", ""),
        ("step_count", "0"),
    ] {
        draft.entry(key.into()).or_insert(value.into());
    }
    draft
        .entry("start_date".into())
        .or_insert(today.to_string());
    draft.entry("end_date".into()).or_default();
    draft.entry("location_id".into()).or_insert_with(|| {
        context
            .locations
            .first()
            .map(|value| value.id.to_string())
            .unwrap_or_default()
    });
    let Ok(authenticity) = token.authenticity_token() else {
        return unavailable();
    };
    let mut data = rendering::appearance_context();
    data["finite_schedule_default_end"] = json!((today + chrono::Duration::days(365)).to_string());
    let locale = crate::models::care::report_pdf::locale(language);
    let labels = match crate::models::care::report_pdf::translations(locale) {
        Ok(value) => value,
        Err(_) => return unavailable(),
    };
    data["title"] = labels["medications"]["form"]["new_title"].clone();
    data["lang"] = json!(locale);
    data["labels"] = labels;
    data["slug"] = json!(slug);
    data["selected_location"] = json!(forms::field(&draft, "location_id").parse::<i64>().ok());
    data["selected_person"] = json!(forms::field(&draft, "person_id").parse::<i64>().ok());
    data["draft"] = json!(draft);
    data["duplicate_choices"] = json!(duplicate_choices);
    data["locations"] = json!(context.locations);
    let profiles = match crate::models::care::dose_slots::wizard_profiles(&tenant).await {
        Ok(profiles) => profiles,
        Err(error) => return operation_error(error),
    };
    data["slot_profiles"] = json!(people.iter().filter_map(|person| {
        let (times,revision) = profiles.get(&person.id)?;
        let choices = times.choices().into_iter().map(|choice|{
            let checked = forms::field(&draft,"person_id")==person.id.to_string() && draft.contains_key(&format!("slot_{}",choice.name));
            let entered_time = checked.then(|| forms::optional(&draft, &format!("slot_time_{}", choice.name))).flatten();
            let display_time = choice.time.as_deref().or(entered_time.as_deref());
            json!({"name":choice.name,"time":choice.time,"display_time":display_time,"checked":checked})
        }).collect::<Vec<_>>();
        Some(json!({"id":person.id,"revision":revision,"choices":choices}))
    }).collect::<Vec<_>>());
    let assignment_names = if person_context_enabled {
        match assignments::wizard_assignment_names(&tenant, &people).await {
            Ok(names) => names,
            Err(error) => return operation_error(error),
        }
    } else {
        Default::default()
    };
    data["person_context_enabled"] = json!(person_context_enabled);
    data["people"] = json!(
        people
            .into_iter()
            .map(|person| json!({"id":person.id,"name":person.name,"assignment_names":assignment_names.get(&person.id)}))
            .collect::<Vec<_>>()
    );
    data["authenticity_token"] = json!(authenticity);
    for (field, _) in ERROR_FIELDS {
        data[format!("invalid_{field}")] =
            json!(field_errors.iter().any(|entry| entry["field"] == *field));
    }
    if field_errors.is_empty() {
        data["error"] = match error {
            Some(OperationError::Validation { details })
                if structured_errors || details.get("error").and_then(Value::as_str).is_none() =>
            {
                data["labels"]["forms"]["medications"]["wizard"]["browser"]["save_failed"].clone()
            }
            _ => json!(error.map(forms::message)),
        };
    }
    data["errors"] = json!(field_errors);
    data["wizard_variant"] = json!(wizard_variant);
    data["units"] = json!([
        "tablet", "capsule", "gummy", "mg", "ml", "g", "mcg", "IU", "spray", "drop", "sachet",
        "pad"
    ]);
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    match format::render().view(view, "medications/wizard.html", data) {
        Ok(response) => (
            error.map(forms::status).unwrap_or(StatusCode::OK),
            token.clone(),
            [(header::CACHE_CONTROL, "no-store")],
            response,
        )
            .into_response(),
        Err(_) => unavailable(),
    }
}

pub(super) struct WizardRequest<'a> {
    pub slug: &'a str,
    pub request_id: String,
    pub draft: HashMap<String, String>,
    pub error: Option<&'a OperationError>,
    pub language: &'a str,
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn create(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    session: Session<SessionPgPool>,
    request: Option<Extension<LocoRequestId>>,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    headers: HeaderMap,
    AxumForm(draft): AxumForm<HashMap<String, String>>,
) -> Response {
    if token
        .verify(forms::field(&draft, "authenticity_token"))
        .is_err()
    {
        return operation_error(OperationError::Forbidden);
    }
    let request_id = request_id(request);
    let (principal, tenant) = match begin(&ctx, &session, &slug, &request_id).await {
        Ok(value) => value,
        Err(error) => return authentication_error(error),
    };
    let result = save(&tenant, &principal, &draft).await;
    match result {
        Ok((id, name)) => {
            let options = match dosage::Entity::find()
                .filter(dosage::Column::HouseholdId.eq(tenant.scope().household_id))
                .filter(dosage::Column::MedicationId.eq(id))
                .order_by_asc(dosage::Column::Id)
                .all(tenant.transaction())
                .await
            {
                Ok(options) => options,
                Err(_) => return unavailable(),
            };
            if tenant.commit().await.is_err() {
                return unavailable();
            }
            let mut data = rendering::appearance_context();
            let locale = crate::models::care::report_pdf::locale(
                headers
                    .get(header::ACCEPT_LANGUAGE)
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or("en"),
            );
            let labels = match crate::models::care::report_pdf::translations(locale) {
                Ok(value) => value,
                Err(_) => return unavailable(),
            };
            data["title"] =
                labels["forms"]["medications"]["wizard"]["browser"]["created_title"].clone();
            data["lang"] = json!(locale);
            data["labels"] = labels;
            data["slug"] = json!(slug);
            data["id"] = json!(id);
            data["name"] = json!(name);
            data["dose_summaries"] = json!(
                options
                    .into_iter()
                    .map(|option| format!(
                        "{} {} · {}",
                        option.amount.normalize(),
                        option.unit,
                        option.frequency
                    ))
                    .collect::<Vec<_>>()
            );
            match format::render().view(&view, "medications/created.html", data) {
                Ok(response) => ([(header::CACHE_CONTROL, "no-store")], response).into_response(),
                Err(_) => unavailable(),
            }
        }
        Err(error) => {
            if tenant.rollback().await.is_err() {
                return unavailable();
            }
            open(
                &ctx,
                &session,
                &token,
                &view,
                WizardRequest {
                    slug: &slug,
                    request_id,
                    draft,
                    error: Some(&error),
                    language: headers
                        .get(header::ACCEPT_LANGUAGE)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or("en"),
                },
            )
            .await
        }
    }
}

async fn save(
    tenant: &TenantTransaction,
    principal: &BrowserPrincipal,
    draft: &HashMap<String, String>,
) -> std::result::Result<(i64, String), OperationError> {
    let value = |key| forms::field(draft, key);
    let candidate = medication_lookup::StockMatchCandidate {
        barcode: value("barcode").to_owned(),
        code: value("dmd_code").to_owned(),
        name: value("name").to_owned(),
        display: String::new(),
        package_unit: None,
    };
    medications::lock_household(tenant.transaction(), tenant.scope().household_id).await?;
    if !medication_lookup::stock_matches(tenant, &candidate)
        .await?
        .is_empty()
    {
        return Err(OperationError::Validation {
            details: json!({"error":"A matching medication is already in this household. Return to Medication Finder and choose the medicine and location to refill."}),
        });
    }
    use medications::crud::{Field, MedicationInput, ScheduleType};
    let text = |key: &str| draft.get(key).cloned().map_or(Field::Missing, Field::Value);
    let decimal = |key: &str| {
        let raw = forms::field(draft, key);
        if raw.is_empty() {
            Field::Null
        } else {
            medications::crud::parse_decimal_text(raw).map_or(Field::InvalidText, Field::Value)
        }
    };
    let mut attrs = MedicationInput::default();
    attrs.name = text("name");
    attrs.friendly_name = text("friendly_name");
    attrs.description = text("description");
    attrs.warnings = text("warnings");
    attrs.dose_unit = text("dose_unit");
    attrs.barcode = text("barcode");
    attrs.dmd_code = text("dmd_code");
    attrs.dmd_concept_class = text("dmd_concept_class");
    attrs.category = text("category");
    attrs.location_id = Field::Value(value("location_id").parse::<i64>().unwrap_or_default());
    attrs.dose_amount = decimal("dose_amount");
    attrs.current_supply = decimal("current_supply");
    attrs.default_schedule_type =
        ScheduleType::from_name(value("schedule_type")).map_or(Field::Invalid, Field::Value);
    attrs.reorder_threshold = match draft.get("reorder_threshold") {
        Some(raw) => {
            medications::crud::parse_decimal_text(raw).map_or(Field::InvalidText, Field::Value)
        }
        None => Field::Missing,
    };
    attrs.dmd_system = match draft.get("dmd_system") {
        Some(system)
            if system == "https://dmd.nhs.uk"
                && draft
                    .get("dmd_code")
                    .is_none_or(|code| code.trim().is_empty()) =>
        {
            Field::Missing
        }
        _ => text("dmd_system"),
    };
    let config = schedule_defaults(draft)?;
    let record = medications::crud::create_with_schedule_config(
        tenant,
        attrs,
        Some(config),
        Some(principal.provenance()),
    )
    .await?;
    let mut plan = draft.clone();
    plan.insert(
        "origin_time_zone".into(),
        principal.time_zone().name().into(),
    );
    plan.insert("medication_id".into(), record.id.to_string());
    if !value("dose_amount").is_empty() {
        let current_supply = if value("current_supply").is_empty() {
            None
        } else {
            Some(value("current_supply").to_owned())
        };
        let default = dosages::DosageInput::from_form(
            dosages::FormDosageInput {
                medication_id: Some(record.id.to_string()),
                amount: value("dose_amount").to_owned(),
                unit: value("dose_unit").to_owned(),
                frequency: value("frequency").to_owned(),
                description: None,
                default_for_adults: None,
                default_for_children: None,
                max_daily_doses: value("max_daily_doses")
                    .parse::<i32>()
                    .unwrap_or(2)
                    .to_string(),
                min_hours_between_doses: match value("min_hours_between_doses") {
                    "" if crate::models::care::dose_slots::NAMES
                        .iter()
                        .any(|name| draft.contains_key(&format!("slot_{name}"))) =>
                    {
                        "0"
                    }
                    value => value,
                }
                .to_owned(),
                dose_cycle: value("dose_cycle").to_owned(),
                current_supply: Some(current_supply),
                reorder_threshold: Some(Some(value("reorder_threshold").to_owned())),
            },
            true,
        );
        let created = dosages::create_with_parent(
            tenant,
            default,
            record.clone(),
            Some(principal.provenance()),
        )
        .await?;
        plan.insert("source_dosage_option_id".into(), created.id.to_string());
    }
    if !value("extra_options").is_empty() {
        let options: Vec<Value> = serde_json::from_str(value("extra_options")).map_err(|_| {
            OperationError::Validation {
                details: json!({"error":"Dose options are invalid."}),
            }
        })?;
        if options.len() > 10 || options.iter().any(|option| !option.is_object()) {
            return Err(OperationError::Validation {
                details: json!({"error":"Dose options are invalid."}),
            });
        }
        for option in options {
            let input = dosages::DosageInput::from_wizard_extra(&option, record.id);
            dosages::create_with_parent(
                tenant,
                input,
                record.clone(),
                Some(principal.provenance()),
            )
            .await?;
        }
    }
    if !value("person_id").is_empty() {
        let supplement = matches!(
            value("category").to_ascii_lowercase().as_str(),
            "vitamin" | "mineral" | "supplement"
        );
        let direct = supplement || value("schedule_type") == "prn";
        if direct {
            plan.insert(
                "administration_kind".into(),
                if supplement { "routine" } else { "as_needed" }.into(),
            );
        }
        if !direct
            && draft.keys().any(|key| {
                crate::models::care::dose_slots::NAMES
                    .iter()
                    .any(|name| key == &format!("slot_{name}"))
            })
        {
            initialise_selected_slots(tenant, draft).await?;
            plan.remove("max_daily_doses");
        }
        let input = crate::controllers::treatments::forms::body(
            if direct {
                crate::controllers::treatments::Kind::Assignment
            } else {
                crate::controllers::treatments::Kind::Schedule
            },
            value("person_id"),
            &plan,
            None,
        )?;
        match input {
            crate::controllers::treatments::forms::FormInput::Assignment(input) => {
                assignments::create_input(tenant, input, Some(principal.provenance())).await?;
            }
            crate::controllers::treatments::forms::FormInput::Schedule(input) => {
                treatments::create_input(tenant, input, Some(principal.provenance())).await?;
            }
        }
    }
    Ok((record.id, record.name.unwrap_or_default()))
}

fn schedule_defaults(draft: &HashMap<String, String>) -> Result<Value, OperationError> {
    let value = |key| forms::field(draft, key);
    let schedule_type = value("schedule_type");
    if ![
        "daily",
        "multiple_daily",
        "weekly",
        "specific_dates",
        "prn",
        "tapering",
    ]
    .contains(&schedule_type)
    {
        return Err(OperationError::Validation {
            details: json!({"errors":{"schedule_type":["is invalid"]}}),
        });
    }
    let frequency = value("frequency");
    if frequency.len() > 255 {
        return Err(OperationError::Validation {
            details: json!({"errors":{"frequency":["is too long"]}}),
        });
    }
    let mut config = crate::controllers::treatments::forms::configuration(draft, None)?;
    if let Some(fields) = config.as_object_mut() {
        fields.remove("dose_slots");
        fields.remove("reminders_enabled");
    }
    for (field, format) in [("times", "%H:%M"), ("dates", "%Y-%m-%d")] {
        if config[field].as_array().is_some_and(|values| {
            values.iter().any(|value| {
                value.as_str().is_none_or(|value| {
                    if field == "times" {
                        chrono::NaiveTime::parse_from_str(value, format).is_err()
                    } else {
                        chrono::NaiveDate::parse_from_str(value, format).is_err()
                    }
                })
            })
        }) {
            return Err(OperationError::Validation {
                details: json!({"errors":{field:["is invalid"]}}),
            });
        }
    }
    config["schedule_type"] = json!(schedule_type);
    config["frequency"] = json!(frequency);
    Ok(config)
}

async fn initialise_selected_slots(
    tenant: &TenantTransaction,
    draft: &HashMap<String, String>,
) -> Result<(), OperationError> {
    use crate::models::care::dose_slots;
    let person = forms::field(draft, "person_id")
        .parse()
        .map_err(|_| OperationError::NotFound)?;
    access::require_person_access(tenant, person, access::PersonAccess::Manage).await?;
    let (mut times, revision) = dose_slots::locked(tenant.transaction(), person).await?;
    if forms::field(draft, "slot_revision").parse::<i64>().ok() != Some(revision) {
        return Err(OperationError::Conflict {
            code: STALE_DOSE_SLOTS.into(),
            details: json!({"error":"Dose slot times changed. Review them before saving."}),
        });
    }
    let mut changed = false;
    for (i, name) in dose_slots::NAMES.iter().enumerate() {
        if draft.contains_key(&format!("slot_{name}")) && times.0[i].is_none() {
            let time = chrono::NaiveTime::parse_from_str(
                forms::field(draft, &format!("slot_time_{name}")),
                "%H:%M",
            )
            .map_err(|_| {
                crate::models::profile::validation(
                    "dose_slots",
                    "Set a time for each selected dose slot",
                )
            })?;
            times.0[i] = Some(time);
            changed = true;
        }
    }
    if changed {
        dose_slots::update(tenant, person, revision, times).await?;
    }
    Ok(())
}
