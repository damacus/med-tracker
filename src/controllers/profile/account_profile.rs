use super::*;
use crate::controllers::shell::{ShellView as TeraView, ShellViewEngine as ViewEngine};
use crate::models::{
    access::{self, Actor},
    identity::{browser, resource::AuthenticationError},
    ids::{AccountId, PersonId},
    profile::{avatar_choice, self_account},
};
use axum::extract::{Form, Query};
use sea_orm::DatabaseTransaction;
use serde::Deserialize;

#[derive(Default, Deserialize)]
struct ProfileQuery {
    household: Option<String>,
}

mod avatar;
pub(crate) mod connected_services;
pub(crate) mod history;
pub(crate) mod person_schedules;

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/profile")
        .add("/", get(show).post(save))
        .add("/history", get(history::index))
        .add(
            "/connected-services",
            get(connected_services::index).post(connected_services::save),
        )
        .add(
            "/connected-services/withings/callback",
            get(connected_services::callback),
        )
        .add("/care-history/{person_id}", get(history::care_history))
        .add(
            "/care-history/{person_id}/referrals",
            get(history::referrals::show).post(history::referrals::save),
        )
        .add(
            "/care-history/{person_id}/referrals/{id}",
            get(history::referrals::show).post(history::referrals::save),
        )
        .add(
            "/care-history/{person_id}/timeline",
            get(history::timeline::index),
        )
        .add(
            "/care-history/{person_id}/timeline/source/{kind}/{id}",
            get(history::timeline::source),
        )
        .add(
            "/care-history/{person_id}/timeline/weights",
            post(history::timeline::weights),
        )
        .add(
            "/care-history/{person_id}/timeline/authority",
            get(history::timeline::authority),
        )
        .add(
            "/care-history/{person_id}/measurements",
            get(history::measurements::index),
        )
        .add(
            "/care-history/{person_id}/measurements/{reading}/photo/{version}",
            get(history::measurements::photo),
        )
        .add(
            "/care-history/{person_id}/measurements/export",
            get(history::measurements::export),
        )
        .add("/schedules", get(person_schedules::index))
        .add("/schedules/{id}", post(person_schedules::save))
        .add(
            "/avatar",
            get(avatar::show)
                .post(avatar::upload)
                .layer(axum::extract::DefaultBodyLimit::max(6 * 1024 * 1024)),
        )
        .add("/avatar/remove", post(avatar::remove))
        .add("/avatar/choice", post(avatar::save_choice))
}

pub(super) async fn begin(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    write: bool,
) -> std::result::Result<(browser::BrowserPrincipal, DatabaseTransaction), AuthenticationError> {
    begin_with_person(ctx, session, write)
        .await
        .map(|(principal, transaction, _)| (principal, transaction))
}

async fn begin_with_person(
    ctx: &AppContext,
    session: &Session<SessionPgPool>,
    write: bool,
) -> std::result::Result<
    (browser::BrowserPrincipal, DatabaseTransaction, PersonId),
    AuthenticationError,
> {
    let principal = browser::authenticate(&ctx.db, session, ctx.config.settings.as_ref()).await?;
    let (transaction, person) = principal
        .account_transaction_with_person(&ctx.db, write)
        .await?;
    Ok((principal, transaction, person))
}

pub(super) struct AccountPage<'a> {
    pub(super) ctx: &'a AppContext,
    pub(super) session: &'a Session<SessionPgPool>,
    pub(super) headers: &'a HeaderMap,
    pub(super) token: &'a CsrfToken,
    pub(super) view: &'a TeraView,
    pub(super) request_id: String,
    pub(super) household: Option<&'a str>,
}

async fn show(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
    headers: HeaderMap,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    Query(query): Query<ProfileQuery>,
    request: Option<Extension<LocoRequestId>>,
) -> Response {
    if view
        .profile_presentation()
        .is_some_and(|value| !value.complete)
    {
        return super::dialogs::open(super::dialogs::Open {
            ctx,
            session,
            headers,
            token,
            view,
            request,
        })
        .await;
    }
    AccountPage {
        ctx: &ctx,
        session: &session,
        headers: &headers,
        token: &token,
        view: &view,
        request_id: request_id(request),
        household: query.household.as_deref(),
    }
    .render(None)
    .await
}

fn changes(
    draft: &HashMap<String, String>,
) -> std::result::Result<self_account::Changes, OperationError> {
    let parsed = super::parse_preferences(draft)?;
    self_account::Changes::parse(
        None,
        parsed.time_zone.as_deref(),
        parsed.gravatar_enabled,
        parsed.mobile_shortcuts.as_deref(),
    )
}

async fn save(
    State(ctx): State<AppContext>,
    session: Session<SessionPgPool>,
    headers: HeaderMap,
    token: CsrfToken,
    ViewEngine(view): ViewEngine<TeraView>,
    (Query(query), request): (Query<ProfileQuery>, Option<Extension<LocoRequestId>>),
    Form(mut draft): Form<HashMap<String, String>>,
) -> Response {
    let gravatar = draft
        .get("setting")
        .is_some_and(|setting| setting == "gravatar");
    if token
        .verify(draft.get("authenticity_token").map_or("", String::as_str))
        .is_err()
    {
        if gravatar {
            avatar::rejected("csrf");
        }
        return operation_error(OperationError::Forbidden);
    }
    let page = AccountPage {
        ctx: &ctx,
        session: &session,
        headers: &headers,
        token: &token,
        view: &view,
        request_id: request_id(request),
        household: query.household.as_deref(),
    };
    let (principal, transaction, person_id) = match begin_with_person(&ctx, &session, true).await {
        Ok(value) => value,
        Err(error) => {
            if gravatar {
                avatar::rejected("account_admission");
            }
            return authentication_error(error);
        }
    };
    let result = if draft
        .get("setting")
        .is_some_and(|setting| setting == "identity")
    {
        update_identity(&transaction, &principal, &page.request_id, &draft).await
    } else if gravatar {
        let form_token = draft
            .remove("avatar_form_token")
            .and_then(|token| uuid::Uuid::parse_str(&token).ok());
        async {
            avatar::form(&ctx, &principal, person_id)?.verify(form_token)?;
            let parsed = super::parse_preferences(&draft)?;
            avatar::choose_self(
                &transaction,
                &principal,
                person_id,
                &page.request_id,
                avatar_choice::Choice::Gravatar(parsed.gravatar_enabled.unwrap_or(false)),
            )
            .await
            .inspect_err(|_| avatar::rejected("gravatar_write"))
        }
        .await
    } else {
        match changes(&draft) {
            Ok(changes) => {
                self_account::update(
                    &transaction,
                    AccountId::from_database(principal.account_id()),
                    &page.request_id,
                    changes,
                )
                .await
            }
            Err(error) => Err(error),
        }
    };
    match result {
        Ok(()) => match transaction.commit().await {
            Ok(()) => redirect(
                page.household,
                match draft.get("setting").map(String::as_str) {
                    Some("time_zone" | "shortcuts") => "look-and-feel",
                    _ => "profile",
                },
            ),
            Err(error) => operation_error(error.into()),
        },
        Err(error) => {
            if let Err(error) = transaction.rollback().await {
                return operation_error(error.into());
            }
            if matches!(error, OperationError::Validation { .. }) {
                page.render(Some(draft)).await
            } else {
                operation_error(error)
            }
        }
    }
}

async fn update_identity(
    transaction: &DatabaseTransaction,
    principal: &browser::BrowserPrincipal,
    request_id: &str,
    draft: &HashMap<String, String>,
) -> std::result::Result<(), OperationError> {
    if draft.keys().any(|key| {
        ![
            "authenticity_token",
            "setting",
            "full_name",
            "date_of_birth",
            "use_display_name",
            "display_name",
        ]
        .contains(&key.as_str())
    }) {
        return Err(profile::validation(
            "profile",
            "contains an unsupported field",
        ));
    }
    let name = draft.get("full_name").map_or("", String::as_str);
    let alias = draft.get("display_name").map(String::as_str);
    let account_name = match draft.get("use_display_name").map(String::as_str) {
        Some("true") => alias.unwrap_or_default(),
        None => name,
        Some(_) => return Err(profile::validation("display_name", "is invalid")),
    };
    let identity = self_account::Changes::parse(Some(account_name), None, None, None)?
        .with_display_name(draft.contains_key("use_display_name"), alias)?;
    let clinical = crate::models::care::people::SelfClinicalChanges::parse(
        name,
        draft.get("date_of_birth").map_or("", String::as_str),
    )?;
    let account = AccountId::from_database(principal.account_id());
    crate::models::care::people::update_self(
        transaction,
        account,
        clinical,
        principal.time_zone(),
        request_id,
        principal.provenance(),
    )
    .await?;
    self_account::update(transaction, account, request_id, identity).await
}

fn redirect(household: Option<&str>, tab: &str) -> Response {
    (
        StatusCode::SEE_OTHER,
        [
            (header::LOCATION, super::profile_url(household, tab)),
            (header::CACHE_CONTROL, "no-store".to_owned()),
        ],
    )
        .into_response()
}

impl AccountPage<'_> {
    async fn read_account(
        &self,
    ) -> std::result::Result<(browser::BrowserPrincipal, DatabaseTransaction), AuthenticationError>
    {
        if self.view.deferred_profile {
            browser::begin_account_read(
                &self.ctx.db,
                self.session,
                self.ctx.config.settings.as_ref(),
            )
            .await
        } else {
            begin(self.ctx, self.session, false).await
        }
    }

    pub(super) async fn render(&self, draft: Option<HashMap<String, String>>) -> Response {
        self.render_with_avatar_retry(draft, None).await
    }

    async fn render_with_avatar_retry(
        &self,
        draft: Option<HashMap<String, String>>,
        retry: Option<(uuid::Uuid, profile::builtin_avatar::BuiltInAvatar)>,
    ) -> Response {
        let (principal, transaction) = match self.read_account().await {
            Ok(value) => value,
            Err(error) => return authentication_error(error),
        };
        let account_id = AccountId::from_database(principal.account_id());
        let original_person = match access::person_queries::account_person(Actor {
            account_id: account_id.get(),
        })
        .one(&transaction)
        .await
        {
            Ok(Some(value)) => value.id,
            Ok(None) => return operation_error(OperationError::Unauthenticated),
            Err(error) => return operation_error(error.into()),
        };
        if let Err(error) = transaction.commit().await {
            return operation_error(error.into());
        }
        let Some(service) = self
            .ctx
            .shared_store
            .get::<crate::models::identity::better_auth::IdentityService>()
        else {
            return unavailable();
        };
        let security = match crate::models::identity::better_auth::security::overview(
            &service,
            &crate::controllers::identity_onboarding::identity_request(self.headers),
            self.request_id.clone(),
        )
        .await
        {
            Ok(value) if value.account_id == account_id => value,
            Ok(_) => return operation_error(OperationError::Forbidden),
            Err(_) => return unavailable(),
        };
        let profile_access = if self.view.deferred_profile {
            match profile::account_access::load(
                &self.ctx.db,
                security.account_id,
                access::MembershipLookup::BrowserRead,
            )
            .await
            {
                Ok(value) => Some(value),
                Err(error) => return operation_error(error),
            }
        } else {
            None
        };
        let (principal, transaction) = match self.read_account().await {
            Ok(value) => value,
            Err(error) => return authentication_error(error),
        };
        if principal.account_id() != account_id.get() {
            return operation_error(OperationError::Forbidden);
        }
        let person = match access::person_queries::account_person(Actor {
            account_id: account_id.get(),
        })
        .one(&transaction)
        .await
        {
            Ok(Some(value)) if value.id == original_person => value,
            Ok(_) => return operation_error(OperationError::Forbidden),
            Err(error) => return operation_error(error.into()),
        };
        let snapshot =
            match self_account::read(&transaction, account_id, self.ctx.config.settings.as_ref())
                .await
            {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            };
        let selection = if self.view.deferred_profile {
            match principal
                .profile_households(&transaction, self.household.is_none())
                .await
            {
                Ok(value) => Some(value),
                Err(error) => return authentication_error(error),
            }
        } else {
            None
        };
        let avatar_key = profile::builtin_avatar::key(person.avatar_key);
        let avatar_source = avatar_choice::Source::from_code(person.avatar_source);
        if let Err(error) = transaction.commit().await {
            return operation_error(error.into());
        }
        let locale = report_pdf::locale(
            self.headers
                .get(header::ACCEPT_LANGUAGE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("en"),
        );
        let labels = match report_pdf::translations(locale) {
            Ok(value) => value,
            Err(_) => return unavailable(),
        };
        let labels = crate::views::profile_security::with_provider_name(
            labels,
            crate::models::identity::better_auth::oidc::provider_name(
                self.ctx.config.settings.as_ref(),
            ),
        );
        let Ok(authenticity_token) = self.token.authenticity_token() else {
            return unavailable();
        };
        let mut data = crate::controllers::medications::rendering::appearance_context();
        if let Some(palettes) = data["palettes"].as_array_mut() {
            for palette in palettes {
                let key = palette["id"].as_str().unwrap_or_default().replace('-', "_");
                palette["label"] = labels["profiles"]["theme_picker"]["themes"][&key].clone();
            }
        }
        let household_selection = if let Some(selection) = selection {
            Ok(selection)
        } else if self.household.is_none() {
            principal.households_with_active(&self.ctx.db, None).await
        } else {
            principal
                .households(&self.ctx.db)
                .await
                .map(|households| (households, None))
        };
        let (households, active) = match household_selection {
            Ok(value) => value,
            Err(error) => return authentication_error(error),
        };
        let selected = self
            .household
            .or_else(|| active.as_ref().map(|household| household.slug.as_str()));
        let scope = match selected {
            Some(slug) => match households.iter().find(|household| household.slug == slug) {
                Some(value) => Some(value),
                None if self.household.is_some() => {
                    return operation_error(OperationError::NotFound);
                }
                None => None,
            },
            None if households.len() == 1 => households.first(),
            None => None,
        };
        let slug = scope.map_or("", |household| household.slug.as_str());
        let mut attached = None;
        let mut current_households = None;
        let mut gravatar_enabled = snapshot.gravatar_enabled;
        let mut gravatar_url =
            if gravatar_enabled && avatar_source.can_show_gravatar(snapshot.avatar_attached) {
                profile::gravatar::image_url(
                    person
                        .email
                        .as_deref()
                        .filter(|email| !email.trim().is_empty())
                        .unwrap_or(&snapshot.email),
                )
            } else {
                None
            };
        let can_manage = if self.view.deferred_profile && scope.is_some() {
            let page = match crate::controllers::shell::start_page(
                self.ctx,
                self.session,
                slug,
                self.request_id.clone(),
            )
            .await
            {
                Ok(value) => value,
                Err(error) => return *error,
            };
            if page.principal.account_id() != account_id.get()
                || page.tenant.membership().person_id != original_person
                || Some(page.tenant.scope().household_id) != scope.map(|household| household.id)
            {
                return operation_error(OperationError::Forbidden);
            }
            data["notifications"] = match super::notifications::context(
                &page.tenant,
                principal.account_id(),
                &labels,
                draft.as_ref(),
            )
            .await
            {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            };
            let (tenant, layout) = match crate::controllers::shell::ShellData::finish(page).await {
                Ok(value) => value,
                Err(error) => return *error,
            };
            let can_manage = layout.can_manage;
            current_households = Some(layout.households.clone());
            gravatar_enabled &= profile::gravatar::enabled(&layout.identity.account.preferences);
            if !gravatar_enabled || gravatar_url != layout.identity.gravatar_url {
                gravatar_url = None;
            }
            let shell = match layout.into_context(self.headers, slug, "/profile", self.token) {
                Ok(value) => value,
                Err(error) => return *error,
            };
            if let Err(error) = tenant.commit().await {
                return operation_error(error);
            }
            attached = Some(self.view.profile_with_shell(shell));
            can_manage
        } else if scope.is_some() {
            let tenant = match principal
                .begin_household_slug(
                    &self.ctx.db,
                    slug,
                    self.request_id.clone(),
                    self.ctx.config.settings.as_ref(),
                )
                .await
            {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
            let notifications = match super::notifications::context(
                &tenant,
                principal.account_id(),
                &labels,
                draft.as_ref(),
            )
            .await
            {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            };
            let can_manage = match crate::models::care::administration::can_manage(&tenant).await {
                Ok(value) => value,
                Err(error) => return operation_error(error),
            };
            if let Err(error) = tenant.commit().await {
                return operation_error(error);
            }
            data["notifications"] = notifications;
            can_manage
        } else {
            true
        };
        let view = attached.as_ref().unwrap_or(self.view);
        let roster = current_households.as_ref().unwrap_or(&households);
        let scope = scope.and_then(|selected| roster.iter().find(|row| row.id == selected.id));
        data["profile_households"] = json!(
            roster
                .iter()
                .map(|household| { json!({"slug": household.slug, "name": household.name}) })
                .collect::<Vec<_>>()
        );
        data["profile_has_household"] = json!(scope.is_some());
        data["profile_household_name"] = json!(scope.map(|household| household.name.as_str()));
        let name = snapshot.name.as_deref().unwrap_or(&person.name);
        let selected_zone = draft
            .as_ref()
            .and_then(|fields| fields.get("time_zone"))
            .cloned()
            .unwrap_or_else(|| snapshot.time_zone.name().into());
        let mut zones = profile::supported_zones();
        if !zones.iter().any(|(_, zone)| zone == &selected_zone) {
            zones.push((selected_zone.clone(), selected_zone.clone()));
        }
        let setting = draft
            .as_ref()
            .and_then(|fields| fields.get("setting"))
            .map(String::as_str);
        data["title"] = labels["profiles"]["show"]["title"].clone();
        data["lang"] = json!(locale);
        data["slug"] = json!(slug);
        let context_query = scope.map(|_| {
            url::form_urlencoded::Serializer::new(String::new())
                .append_pair("household", slug)
                .finish()
        });
        data["profile_query"] = json!(
            context_query
                .as_ref()
                .map_or_else(String::new, |query| format!("?{query}"))
        );
        data["profile_context_query"] = json!(context_query);
        data["push_account_id"] = json!(account_id.get().to_string());
        data["name"] = json!(name);
        data["email"] = json!(snapshot.email);
        data["initials"] = json!(
            name.split_whitespace()
                .filter_map(|word| word.chars().next())
                .take(2)
                .flat_map(char::to_uppercase)
                .collect::<String>()
        );
        data["clinical_name"] = json!(
            draft
                .as_ref()
                .filter(|_| setting == Some("identity"))
                .and_then(|fields| fields.get(if setting == Some("identity") {
                    "full_name"
                } else {
                    "name"
                }))
                .map_or(person.name.as_str(), String::as_str)
        );
        data["clinical_date"] = json!(
            draft
                .as_ref()
                .filter(|_| setting == Some("identity"))
                .and_then(|fields| fields.get("date_of_birth"))
                .cloned()
                .unwrap_or_else(|| person
                    .date_of_birth
                    .map(|date| date.to_string())
                    .unwrap_or_default())
        );
        data["date_of_birth"] = json!(person.date_of_birth.map(|date| date.to_string()));
        data["age_present"] = json!(false);
        data["person_type"] = json!(person.person_type);
        data["has_capacity"] = json!(person.has_capacity);
        data["avatar_key"] = json!(avatar_key);
        let avatar_form_token =
            match avatar::form(self.ctx, &principal, PersonId::from_database(person.id)) {
                Ok(form) => form.token(),
                Err(error) => return operation_error(error),
            };
        let retry_key = retry
            .filter(|(token, _)| *token == avatar_form_token)
            .and_then(|(_, avatar)| profile::builtin_avatar::key(avatar.code()));
        data["avatar_picker_key"] = json!(retry_key.or(avatar_key));
        data["avatar_picker_retry"] = json!(retry_key.is_some());
        data["avatar_form_token"] = json!(avatar_form_token);
        data["avatar_attached"] = json!(snapshot.avatar_attached);
        data["avatar_photo"] = json!(snapshot.avatar_attached && avatar_source.shows_photo());
        data["avatar_groups"] = json!(profile::builtin_avatar::KEYS.chunks(3).collect::<Vec<_>>());
        let avatar_saved = self
            .session
            .get_remove::<uuid::Uuid>("profile_avatar_saved")
            == Some(avatar_form_token)
            && !matches!(setting, Some("avatar" | "avatar_upload"));
        data["avatar_saved"] = json!(avatar_saved);
        data["upload_error"] = json!(setting == Some("avatar_upload"));
        data["avatar_picker_open"] = json!(avatar_saved || setting == Some("avatar"));
        data["can_edit_profile"] = json!(true);
        data["connected_services_enabled"] = json!(
            crate::models::connected_services::service::enabled(self.ctx)
        );
        data["gravatar_url"] = json!(gravatar_url);
        data["gravatar_enabled"] = json!(gravatar_enabled);
        data["selected_gravatar"] = json!(if setting == Some("gravatar") {
            draft
                .as_ref()
                .and_then(|fields| fields.get("gravatar_enabled"))
                .is_some_and(|value| value == "true")
        } else {
            gravatar_enabled
                && matches!(
                    avatar_source,
                    avatar_choice::Source::Gravatar | avatar_choice::Source::Automatic
                )
        });
        data["time_zone"] = json!(snapshot.time_zone.name());
        data["selected_zone"] = json!(selected_zone);
        data["zones"] = json!(
            zones
                .into_iter()
                .map(|(name, value)| json!({"name":name,"value":value}))
                .collect::<Vec<_>>()
        );
        data["timezone_error"] = json!(setting == Some("time_zone"));
        data["shortcuts_error"] = json!(setting == Some("shortcuts"));
        data["gravatar_error"] = json!(setting == Some("gravatar"));
        data["clinical_error"] = json!(setting == Some("identity"));
        data["notifications_error"] = json!(setting == Some("notifications"));
        data["use_display_name"] = json!(if setting == Some("identity") {
            draft
                .as_ref()
                .is_some_and(|fields| fields.contains_key("use_display_name"))
        } else {
            name != person.name || snapshot.display_name_enabled
        });
        data["account_name_draft"] = json!(
            draft
                .as_ref()
                .filter(|_| setting == Some("identity"))
                .and_then(|fields| fields.get("display_name").map(String::as_str))
                .or_else(|| if name == person.name {
                    snapshot.saved_display_name.as_deref()
                } else {
                    Some(name)
                })
                .unwrap_or_default()
        );
        data["avatar_error"] = draft
            .as_ref()
            .and_then(|fields| fields.get("avatar_error"))
            .map_or(Value::Null, |key| labels["profiles"]["avatar"][key].clone());
        data["shortcut_choices"] = json!(super::shortcut_choices(
            slug,
            &labels,
            can_manage || view.system_administrator()
        ));
        let stored = serde_json::to_value(snapshot.mobile_shortcuts).unwrap_or_default();
        data["shortcut_slots"] = json!((1..=3).map(|slot| {
            let selected = if setting == Some("shortcuts") { draft.as_ref().and_then(|fields| fields.get(&format!("shortcut_{slot}"))).cloned().unwrap_or_default() } else { stored[slot - 1].as_str().unwrap_or_default().into() };
            json!({"number":slot,"label":labels["profiles"]["mobile_shortcuts"]["slot"].as_str().unwrap_or("").replace("%{number}", &slot.to_string()),"selected":selected})
        }).collect::<Vec<_>>());
        data["sidebar_links"] = json!([]);
        data["authenticity_token"] = json!(authenticity_token);
        data["account_access"] = if let Some(value) = profile_access {
            json!(value)
        } else {
            match profile::account_access::load(
                &self.ctx.db,
                security.account_id,
                access::MembershipLookup::Standard,
            )
            .await
            {
                Ok(value) => json!(value),
                Err(error) => return operation_error(error),
            }
        };
        if draft.is_none()
            && self.view.profile_presentation().is_none()
            && let Some(key) = crate::controllers::identity_onboarding::take_link_notice(
                self.session,
                &principal.provenance().reference,
            )
        {
            data["link_notice"] = labels["profiles"]["security"][key].clone();
        }
        data["security"] = json!(crate::views::profile_security::context(
            &security,
            principal.time_zone(),
            &labels,
            chrono::Utc::now()
        ));
        data["mobile_connection"] = json!(
            crate::models::settings::public_origin(self.ctx)
                .ok()
                .and_then(|origin| crate::views::profile::MobileConnection::new(&origin))
        );
        data["labels"] = labels;
        data["system_info"] = json!({"development":self.ctx.environment == loco_rs::environment::Environment::Development,"version":env!("CARGO_PKG_VERSION"),"worktree":env!("MEDTRACKER_BUILD_WORKTREE"),"commit":env!("MEDTRACKER_BUILD_COMMIT")});
        match format::render().view(view, "profile/show.html", data) {
            Ok(response) => (
                if draft.is_some() {
                    StatusCode::UNPROCESSABLE_ENTITY
                } else {
                    StatusCode::OK
                },
                self.token.clone(),
                [(header::CACHE_CONTROL, "no-store")],
                response,
            )
                .into_response(),
            Err(_error) => {
                tracing::warn!(error.type = "render", "Account profile rendering failed");
                unavailable()
            }
        }
    }
}
