use super::*;
use crate::controllers::shell::ShellView as TeraView;
use crate::models::identity::browser::BrowserPrincipal;
use sea_orm::TransactionTrait;

pub(super) struct Page<'a> {
    ctx: &'a AppContext,
    session: &'a Session<SessionPgPool>,
    token: &'a CsrfToken,
    view: &'a mut TeraView,
    path: &'a (String, String, String, String),
    request_id: String,
    locale: &'static str,
    skip_key: Option<&'a str>,
    viewer: Option<&'a str>,
}
impl<'a> Page<'a> {
    pub(super) fn new(
        ctx: &'a AppContext,
        session: &'a Session<SessionPgPool>,
        token: &'a CsrfToken,
        view: &'a mut TeraView,
        path: &'a (String, String, String, String),
        request_id: String,
        headers: &'a HeaderMap,
    ) -> Self {
        Self {
            ctx,
            session,
            token,
            view,
            path,
            request_id,
            locale: report_pdf::locale(
                headers
                    .get(header::ACCEPT_LANGUAGE)
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or("en"),
            ),
            skip_key: headers
                .get("x-medtracker-dashboard-skip")
                .and_then(|value| value.to_str().ok()),
            viewer: headers
                .get("x-medtracker-dashboard-viewer")
                .and_then(|value| value.to_str().ok()),
        }
    }
    fn viewer_changed(&self, tenant: &TenantTransaction) -> bool {
        self.skip_key.is_some()
            && self.viewer.and_then(|viewer| viewer.rsplitn(3, ':').nth(2))
                != Some(crate::controllers::dashboard::viewer_membership(tenant).as_str())
    }

    fn location(&self, query: &dose_occurrences::RangeQuery) -> String {
        format!(
            "/households/{}/people/{}/treatments/{}/{}/doses?start_date={}&end_date={}",
            self.path.0,
            self.path.1,
            self.path.2,
            self.path.3,
            query.start_date.as_deref().unwrap_or_default(),
            query.end_date.as_deref().unwrap_or_default()
        )
    }
    async fn context(
        &self,
        tenant: &TenantTransaction,
        principal: &BrowserPrincipal,
        kind: Kind,
    ) -> Result<rendering::Context, OperationError> {
        let (person, _) = people::read(tenant, &self.path.1, principal.time_zone()).await?;
        let source = kind.read(tenant, &self.path.3).await?;
        if person.data.id != source.person_id {
            return Err(OperationError::NotFound);
        }
        self.context_for_source(tenant, person.data.name, source)
            .await
    }

    async fn context_for_source(
        &self,
        tenant: &TenantTransaction,
        person_name: String,
        source: TreatmentSource,
    ) -> Result<rendering::Context, OperationError> {
        let medications = browser_query::dose_stock_cards(
            tenant,
            source.medication_id,
            source.original_product_matches,
            &source.eligible_stock_medication_ids,
        )
        .await?;
        let labels =
            report_pdf::translations(self.locale).map_err(|_| OperationError::Unavailable)?;
        Ok(rendering::Context {
            person_name,
            medication_id: source.medication_id,
            source: rendering::Source {
                dose_unit: source.dose_unit,
                can_manage: source.can_manage,
                can_record: source.can_record,
            },
            medications,
            locale: self.locale,
            labels,
        })
    }
    async fn list(
        &self,
        tenant: &TenantTransaction,
        principal: &BrowserPrincipal,
        kind: Kind,
        query: dose_occurrences::RangeQuery,
    ) -> Result<Vec<BrowserDoseOccurrence>, OperationError> {
        let secret = dose_occurrences::configured_signing_key(self.ctx.config.settings.as_ref())?;
        dose_occurrences::with_dashboard_timezone(
            principal.time_zone(),
            dose_occurrences::browser_list(tenant, kind.model(), &self.path.3, query, &secret),
        )
        .await
        .map(|body| body.data)
    }
    fn render(
        &self,
        context: rendering::Context,
        mut rows: Vec<BrowserDoseOccurrence>,
        query: &dose_occurrences::RangeQuery,
        zone: chrono_tz::Tz,
        feedback: (
            Option<&HashMap<String, String>>,
            Option<&OperationError>,
            StatusCode,
        ),
    ) -> Response {
        let (draft, error, status) = feedback;
        let Ok(authenticity_token) = self.token.authenticity_token() else {
            return browser::unavailable();
        };
        let template = if let Some(key) = self.skip_key {
            rows.retain(|row| row.occurrence.key == key);
            "dose_occurrences/skip.html"
        } else {
            "dose_occurrences/index.html"
        };
        let mut data = rendering::index(context, rows, query, zone, draft, error);
        data["slug"] = json!(self.path.0);
        data["authenticity_token"] = json!(authenticity_token);
        data["path"] = json!(format!(
            "/households/{}/people/{}/treatments/{}/{}/doses",
            self.path.0, self.path.1, self.path.2, self.path.3
        ));
        data["treatments_path"] = json!(format!(
            "/households/{}/people/{}/treatments",
            self.path.0, self.path.1
        ));
        match format::render().view(&*self.view, template, data) {
            Ok(response) => (
                status,
                self.token.clone(),
                [(header::CACHE_CONTROL, "no-store")],
                response,
            )
                .into_response(),
            Err(_) => browser::unavailable(),
        }
    }
    pub(super) async fn index(
        &mut self,
        query: dose_occurrences::RangeQuery,
        deferred: Option<crate::controllers::shell::DeferredShell>,
    ) -> Response {
        use crate::controllers::treatments::read;
        use crate::views::treatments::Treatment;
        let kind = match Kind::parse(&self.path.2) {
            Ok(kind) => kind,
            Err(error) => return browser::operation_error(error),
        };
        let mut page = match read::start(
            self.ctx,
            self.session,
            &self.path.0,
            &self.path.1,
            self.request_id.clone(),
        )
        .await
        {
            Ok(page) => page,
            Err(response) => return *response,
        };
        if self.viewer_changed(&page.page.tenant) {
            return browser::operation_error(OperationError::Forbidden);
        }
        let zone = page.page.principal.time_zone();
        let query = forms::range(query, zone);
        if !crate::models::care::valid_identifier(&self.path.3) {
            return browser::operation_error(OperationError::NotFound);
        }
        let selected = match kind {
            Kind::Schedule => page.schedule(&self.path.3).await,
            Kind::Assignment => page.assignment(&self.path.3).await,
        };
        let source = match selected {
            Ok((Treatment::Schedule(body), _)) => body.data.source,
            Ok((Treatment::Assignment(body), _)) => body.data.source,
            Err(error) => return browser::operation_error(error),
        };
        let context = match self
            .context_for_source(&page.page.tenant, page.subject.name.clone(), source)
            .await
        {
            Ok(context) => context,
            Err(error) => return browser::operation_error(error),
        };
        let secret =
            match dose_occurrences::configured_signing_key(self.ctx.config.settings.as_ref()) {
                Ok(secret) => secret,
                Err(error) => return browser::operation_error(error),
            };
        let rows = page
            .doses(
                dose_occurrences::RangeQuery {
                    start_date: query.start_date.clone(),
                    end_date: query.end_date.clone(),
                },
                &secret,
            )
            .await;
        let tenant = match read::finish(page, deferred, self.view, &self.path.0, self.token).await {
            Ok(tenant) => tenant,
            Err(response) => return *response,
        };
        let response = match rows {
            Ok(rows) => self.render(context, rows, &query, zone, (None, None, StatusCode::OK)),
            Err(error) => {
                return self.render(
                    context,
                    Vec::new(),
                    &query,
                    zone,
                    (None, Some(&error), browser_forms::status(&error)),
                );
            }
        };
        read::commit(tenant, response).await
    }

    pub(super) async fn change(&self, action: &str, draft: HashMap<String, String>) -> Response {
        if self
            .skip_key
            .is_some_and(|key| action != "not_taken" || key != browser_forms::field(&draft, "key"))
        {
            return browser::operation_error(OperationError::Forbidden);
        }
        if self
            .token
            .verify(browser_forms::field(&draft, "authenticity_token"))
            .is_err()
        {
            return browser::operation_error(OperationError::Forbidden);
        }
        let kind = match Kind::parse(&self.path.2) {
            Ok(kind) => kind,
            Err(error) => return browser::operation_error(error),
        };
        let (principal, tenant) =
            match browser::begin(self.ctx, self.session, &self.path.0, &self.request_id).await {
                Ok(value) => value,
                Err(error) => return browser::authentication_error(error),
            };
        if self.viewer_changed(&tenant) {
            return browser::operation_error(OperationError::Forbidden);
        }
        let context = match self.context(&tenant, &principal, kind).await {
            Ok(value) => value,
            Err(error) => return browser::operation_error(error),
        };
        let query = forms::range(
            dose_occurrences::RangeQuery {
                start_date: browser_forms::optional(&draft, "start_date"),
                end_date: browser_forms::optional(&draft, "end_date"),
            },
            principal.time_zone(),
        );
        if let Err(error) = self
            .list(
                &tenant,
                &principal,
                kind,
                dose_occurrences::RangeQuery {
                    start_date: query.start_date.clone(),
                    end_date: query.end_date.clone(),
                },
            )
            .await
        {
            return self.render(
                context,
                Vec::new(),
                &query,
                principal.time_zone(),
                (None, Some(&error), browser_forms::status(&error)),
            );
        }
        let secret =
            match dose_occurrences::configured_signing_key(self.ctx.config.settings.as_ref()) {
                Ok(value) => value,
                Err(error) => return browser::operation_error(error),
            };
        let savepoint = match tenant.transaction().begin().await {
            Ok(value) => value,
            Err(_) => return browser::unavailable(),
        };
        let result = async {
            dose_occurrences::authorize(&tenant, kind.model(), &self.path.3, action).await?;
            let input = forms::payload(
                (kind.model(), &self.path.3),
                action,
                &draft,
                principal.time_zone(),
            )?;
            dose_occurrences::with_dashboard_timezone(
                principal.time_zone(),
                dose_occurrences::change(
                    &tenant,
                    (kind.model(), &self.path.3),
                    action,
                    input,
                    browser_forms::optional(&draft, "etag").as_deref(),
                    &secret,
                    Some(principal.provenance()),
                ),
            )
            .await
        }
        .await;
        match result {
            Ok(_) => {
                if savepoint.commit().await.is_err() || tenant.commit().await.is_err() {
                    return browser::unavailable();
                }
                if self.skip_key.is_some() {
                    return (
                        StatusCode::NO_CONTENT,
                        [(header::CACHE_CONTROL, "no-store")],
                    )
                        .into_response();
                }
                (
                    StatusCode::SEE_OTHER,
                    [
                        (header::LOCATION, self.location(&query)),
                        (header::CACHE_CONTROL, "no-store".into()),
                    ],
                )
                    .into_response()
            }
            Err(error) => {
                if savepoint.rollback().await.is_err() {
                    return browser::unavailable();
                }
                if !matches!(
                    error,
                    OperationError::Validation { .. } | OperationError::Conflict { .. }
                ) {
                    return browser::operation_error(error);
                }
                let rows = match self
                    .list(
                        &tenant,
                        &principal,
                        kind,
                        dose_occurrences::RangeQuery {
                            start_date: query.start_date.clone(),
                            end_date: query.end_date.clone(),
                        },
                    )
                    .await
                {
                    Ok(value) => value,
                    Err(error) => return browser::operation_error(error),
                };
                let status = if matches!(&error,OperationError::Conflict {code,..} if code == "precondition_required")
                {
                    StatusCode::PRECONDITION_REQUIRED
                } else {
                    browser_forms::status(&error)
                };
                self.render(
                    context,
                    rows,
                    &query,
                    principal.time_zone(),
                    (Some(&draft), Some(&error), status),
                )
            }
        }
    }
}
