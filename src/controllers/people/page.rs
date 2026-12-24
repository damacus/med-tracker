use super::*;
use crate::controllers::shell::ShellView as TeraView;

pub(super) async fn avatar_context(
    tenant: &TenantTransaction,
    person_id: i64,
    data: &mut Value,
) -> Result<(), OperationError> {
    let attached = crate::models::profile::avatar::person_attachment(tenant, person_id)
        .await?
        .is_some();
    data["avatar_attached"] = json!(attached);
    data["gravatar_url"] =
        json!(crate::models::profile::gravatar::for_person(tenant, person_id, attached).await?);
    Ok(())
}

pub(super) struct Page<'a> {
    ctx: &'a AppContext,
    session: &'a Session<SessionPgPool>,
    token: &'a CsrfToken,
    view: &'a TeraView,
    slug: &'a str,
    request_id: String,
    pub(super) form_language: &'static str,
    explicit_language: bool,
    avatar_error: bool,
}

impl<'a> Page<'a> {
    pub(super) fn new(
        ctx: &'a AppContext,
        session: &'a Session<SessionPgPool>,
        token: &'a CsrfToken,
        view: &'a TeraView,
        slug: &'a str,
        request: Option<Extension<LocoRequestId>>,
    ) -> Self {
        Self {
            ctx,
            session,
            token,
            view,
            slug,
            request_id: request_id(request),
            form_language: "en",
            explicit_language: false,
            avatar_error: false,
        }
    }

    pub(super) fn form_language(
        mut self,
        headers: &HeaderMap,
        raw: Option<&str>,
        submitted: &[(String, String)],
    ) -> Result<Self, OperationError> {
        let languages = url::form_urlencoded::parse(raw.unwrap_or_default().as_bytes())
            .filter(|(key, _)| key == "lang")
            .map(|(_, value)| value.into_owned())
            .chain(
                submitted
                    .iter()
                    .filter(|(key, _)| key == "lang")
                    .map(|(_, value)| value.clone()),
            )
            .collect::<Vec<_>>();
        let invalid = || OperationError::Validation {
            details: json!({"errors":{"lang":["is invalid"]}}),
        };
        self.explicit_language = !languages.is_empty();
        self.form_language = match languages.as_slice() {
            [] => crate::models::care::report_pdf::locale(
                headers
                    .get(header::ACCEPT_LANGUAGE)
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or("en"),
            ),
            [language] => match language.as_str() {
                "en" => "en",
                "es" => "es",
                "cy" => "cy",
                "ga" => "ga",
                "pt" => "pt",
                _ => {
                    return Err(invalid());
                }
            },
            _ => {
                return Err(invalid());
            }
        };
        Ok(self)
    }

    pub(super) fn language_suffix(&self) -> String {
        super::super::administration::language_suffix(self.form_language, self.explicit_language)
    }

    pub(super) async fn avatar_failure(mut self, id: i64) -> Response {
        self.avatar_error = true;
        let mut response = self.show(&id.to_string()).await;
        if response.status().is_success() {
            *response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
        }
        response
    }

    fn index_data<const HEALTH: bool>(
        &self,
        records: Vec<Value>,
        meta: crate::views::PaginationMeta,
        can_create: bool,
        labels: &Value,
    ) -> Value {
        let mut data = rendering::index(self.slug, records, meta, can_create);
        data["labels"] = labels.clone();
        data["lang"] = json!(self.form_language);
        data["title"] = if HEALTH {
            labels["layouts"]["sidebar"]["health"].clone()
        } else {
            labels["home"]["cards"]["people"]["title"].clone()
        };
        data["care_warning_labels"] = labels["care_warning"].clone();
        data
    }

    pub(super) async fn read_index<const HEALTH: bool>(
        self,
        pagination: people::Pagination,
    ) -> Result<
        (
            TenantTransaction,
            crate::controllers::shell::ShellData,
            Value,
        ),
        Box<Response>,
    > {
        let page = crate::controllers::shell::start_page(
            self.ctx,
            self.session,
            self.slug,
            self.request_id.clone(),
        )
        .await?;
        let labels = crate::models::care::report_pdf::shared_translations(self.form_language)
            .map_err(|_| unavailable())?;
        let read = people::browser::read_page::<HEALTH>(&page, pagination, labels)
            .await
            .map_err(operation_error)?;
        let mut data = self.index_data::<HEALTH>(read.records, read.meta, read.can_create, labels);
        data["language_suffix"] = json!(self.language_suffix());
        data["language_explicit"] = json!(self.explicit_language);
        let (tenant, layout) =
            crate::controllers::shell::ShellData::from_page(page, read.shell_identity);
        Ok((tenant, layout, data))
    }

    pub(super) async fn index<const HEALTH: bool>(
        self,
        pagination: people::Pagination,
        template: &str,
    ) -> Response {
        let (principal, tenant) =
            match begin(self.ctx, self.session, self.slug, &self.request_id).await {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
        let result = async {
            let collection = people::list(&tenant, pagination, principal.time_zone()).await?;
            let ids = collection
                .data
                .iter()
                .map(|person| person.id)
                .collect::<Vec<_>>();
            let warnings = crate::models::care::care_warning::project(&tenant, Some(&ids)).await?;
            let labels = crate::models::care::report_pdf::shared_translations(self.form_language)
                .map_err(|_| OperationError::Unavailable)?;
            let records =
                people::browser::index_records(&tenant, &collection.data, labels, &warnings)
                    .await?;
            let can_create = people::can_create(&tenant).await?;
            Ok::<_, OperationError>(self.index_data::<HEALTH>(
                records,
                collection.meta,
                can_create,
                labels,
            ))
        }
        .await;
        self.finish(tenant, template, result, None).await
    }

    fn detail_labels(&self, data: &mut Value, birth_date: Option<&str>, labels: &Value) {
        data["date_of_birth_display"] = json!(people::browser::birth_date(birth_date, labels));
        data["labels"] = labels.clone();
        data["lang"] = json!(self.form_language);
        data["care_warning_labels"] = labels["care_warning"].clone();
        data["health_events_label"] = labels["people"]["show"]["health_events"].clone();
        data["conditions_label"] = labels["people"]["show"]["conditions"].clone();
        data["manage_carers_label"] =
            labels["people"]["carer_relationships"]["browser"]["relationships"].clone();
    }

    fn care_notice(
        &self,
        tenant: &TenantTransaction,
        person_id: i64,
        data: &mut Value,
        labels: &Value,
    ) {
        let notice_key = format!(
            "person_care_notice:{}:{person_id}",
            tenant.scope().household_id
        );
        let notice = self
            .session
            .get::<String>(&notice_key)
            .filter(|kind| matches!(kind.as_str(), "created" | "invited"));
        data["care_notice"] = notice.as_ref().map_or(Value::Null, |kind| {
            labels["people"]["carer_relationships"][kind].clone()
        });
        data["care_notice_key"] = notice.map(|_| json!(notice_key)).unwrap_or(Value::Null);
    }

    pub(super) async fn read_show(
        self,
        id: &str,
    ) -> Result<
        (
            TenantTransaction,
            crate::controllers::shell::ShellData,
            Value,
        ),
        Box<Response>,
    > {
        let page = crate::controllers::shell::start_page(
            self.ctx,
            self.session,
            self.slug,
            self.request_id.clone(),
        )
        .await?;
        let labels = crate::models::care::report_pdf::shared_translations(self.form_language)
            .map_err(|_| unavailable())?;

        let read = people::browser::read_detail(&page, id, labels)
            .await
            .map_err(operation_error)?;
        let person_id = read.person.id;
        let mut data = rendering::detail(
            self.slug,
            &read.person,
            &read.medications,
            read.can_manage,
            read.can_manage_household,
        );
        self.detail_labels(&mut data, read.person.date_of_birth.as_deref(), labels);
        data["can_read_carers"] = json!(read.can_read_carers);
        data["avatar_key"] = json!(read.avatar_key);
        data["avatar_attached"] = json!(read.avatar_attached);
        data["gravatar_url"] = json!(read.gravatar_url);
        data["own_avatar"] = json!(person_id == page.tenant.membership().person_id);
        if read.can_manage
            && let Some(authority) = read.managed_avatar
        {
            data["managed_avatar"] = super::managed_avatar::form(
                &page.tenant,
                &page.principal,
                self.session,
                person_id,
                authority,
                self.avatar_error,
            );
        }
        self.care_notice(&page.tenant, person_id, &mut data, labels);
        data["care_warning"] = read.care_warning;
        data["language_suffix"] = json!(self.language_suffix());
        data["language_explicit"] = json!(self.explicit_language);
        let (tenant, layout) =
            crate::controllers::shell::ShellData::from_page(page, read.shell_identity);
        Ok((tenant, layout, data))
    }

    pub(super) async fn show(self, id: &str) -> Response {
        let (principal, tenant) =
            match begin(self.ctx, self.session, self.slug, &self.request_id).await {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
        let result = async {
            let locale = self.form_language;
            let (person, avatar_key) =
                people::browser::detail(&tenant, id, principal.time_zone()).await?;
            let person_id = person.id;
            let can_manage = people::can_manage(&tenant, person_id).await?;
            let can_manage_household = administration::can_manage(&tenant).await?;
            let labels = crate::models::care::report_pdf::shared_translations(locale)
                .map_err(|_| OperationError::Unavailable)?;
            let medications =
                browser_treatments::person_cards(&tenant, person_id, principal.time_zone(), labels)
                    .await?;
            let mut data = rendering::detail(
                self.slug,
                &person,
                &medications,
                can_manage,
                can_manage_household,
            );
            self.detail_labels(&mut data, person.date_of_birth.as_deref(), labels);
            data["can_read_carers"] =
                json!(crate::models::care::person_carers::can_read(&tenant, person_id).await?);
            data["avatar_key"] = json!(avatar_key);
            data["own_avatar"] = json!(person_id == tenant.membership().person_id);
            if can_manage
                && let Some(authority) =
                    crate::models::profile::avatar_choice::managed::visible_authority(
                        &tenant,
                        crate::models::ids::PersonId::from_database(person_id),
                    )
                    .await?
            {
                data["managed_avatar"] = super::managed_avatar::form(
                    &tenant,
                    &principal,
                    self.session,
                    person_id,
                    authority,
                    self.avatar_error,
                );
            }
            avatar_context(&tenant, person_id, &mut data).await?;
            self.care_notice(&tenant, person_id, &mut data, labels);
            data["care_warning"] =
                crate::models::care::care_warning::project(&tenant, Some(&[person_id]))
                    .await?
                    .remove(&person_id)
                    .unwrap_or(Value::Null);
            Ok::<_, OperationError>(data)
        }
        .await;
        self.finish(tenant, "people/show.html", result, None).await
    }

    pub(super) async fn form_data(
        &self,
        id: Option<&str>,
        submitted: Option<&HashMap<String, String>>,
        error: Option<&OperationError>,
    ) -> Result<
        (
            TenantTransaction,
            crate::controllers::shell::ShellData,
            Value,
        ),
        Box<Response>,
    > {
        let page = crate::controllers::shell::start_page(
            self.ctx,
            self.session,
            self.slug,
            self.request_id.clone(),
        )
        .await?;
        let (person, identity) = people::browser::read_form(&page, id)
            .await
            .map_err(operation_error)?;
        let draft = submitted
            .cloned()
            .unwrap_or_else(|| rendering::draft(person.as_ref()));
        let labels = crate::models::care::report_pdf::shared_translations(self.form_language)
            .map_err(|_| unavailable())?;
        let mut data = rendering::form(
            self.slug,
            person.as_ref(),
            &draft,
            error,
            self.form_language,
            labels,
        );
        self.form_links(&mut data);
        let (tenant, layout) = crate::controllers::shell::ShellData::from_page(page, identity);
        Ok((tenant, layout, data))
    }

    fn form_links(&self, data: &mut Value) {
        data["language_suffix"] = json!(self.language_suffix());
        data["language_explicit"] = json!(self.explicit_language);
        if let Some(value) = data["cancel_url"].as_str() {
            data["cancel_url"] = json!(format!("{}{}", value, self.language_suffix()));
        }
    }

    async fn finish(
        &self,
        tenant: TenantTransaction,
        template: &str,
        data: std::result::Result<Value, OperationError>,
        error: Option<&OperationError>,
    ) -> Response {
        let mut data = match data {
            Ok(data) => data,
            Err(error) => return operation_error(error),
        };
        self.form_links(&mut data);
        let notice_key = data["care_notice_key"].as_str().map(str::to_owned);
        let response = rendering::render(self.view, self.token, template, data, error);
        commit_response(self.session, tenant, notice_key, response).await
    }

    pub(super) async fn save(self, id: Option<&str>, draft: HashMap<String, String>) -> Response {
        if self
            .token
            .verify(forms::field(&draft, "authenticity_token"))
            .is_err()
        {
            return operation_error(OperationError::Forbidden);
        }
        let (principal, tenant) =
            match begin(self.ctx, self.session, self.slug, &self.request_id).await {
                Ok(value) => value,
                Err(error) => return authentication_error(error),
            };
        let result = match id {
            Some(id) => {
                people::update(
                    &tenant,
                    id,
                    super::input::update(&draft),
                    chrono::Utc::now()
                        .with_timezone(&principal.time_zone())
                        .date_naive(),
                    Some(principal.provenance()),
                )
                .await
            }
            None => {
                let today = chrono::Utc::now()
                    .with_timezone(&principal.time_zone())
                    .date_naive();
                match super::input::creation(&draft)
                    .and_then(|input| people::CreateDependent::from_input(input, today))
                {
                    Ok(command) => {
                        people::create(&tenant, command, today, Some(principal.provenance())).await
                    }
                    Err(error) => Err(error),
                }
            }
        };
        match result {
            Ok(record) => {
                if tenant.commit().await.is_err() {
                    return unavailable();
                }
                (
                    StatusCode::SEE_OTHER,
                    [
                        (
                            header::LOCATION,
                            format!(
                                "/households/{}/people/{}{}",
                                self.slug,
                                record.id,
                                self.language_suffix()
                            ),
                        ),
                        (header::CACHE_CONTROL, "no-store".into()),
                    ],
                )
                    .into_response()
            }
            Err(error) => {
                if tenant.rollback().await.is_err() {
                    return unavailable();
                }
                let (tenant, _, data) = match self.form_data(id, Some(&draft), Some(&error)).await {
                    Ok(result) => result,
                    Err(response) => return *response,
                };
                let response = rendering::render(
                    self.view,
                    self.token,
                    "people/form.html",
                    data,
                    Some(&error),
                );
                commit_response(self.session, tenant, None, response).await
            }
        }
    }
}

pub(super) async fn commit_response(
    session: &Session<SessionPgPool>,
    tenant: TenantTransaction,
    notice_key: Option<String>,
    response: Response,
) -> Response {
    if tenant.commit().await.is_err() {
        return unavailable();
    }
    if response.status().is_success()
        && let Some(key) = notice_key
    {
        session.remove(&key);
    }
    response
}
