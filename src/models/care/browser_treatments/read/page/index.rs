use super::*;

fn decimal(value: Option<impl ToString>) -> Option<String> {
    value.map(|amount| medications::decimal_string(amount.to_string()))
}

impl ReadCards {
    fn current_pause(&self, schedule: Option<i64>, assignment: Option<i64>) -> Option<Value> {
        self.periods
            .iter()
            .find(|period| {
                period.ended_at.is_none()
                    && period.schedule_id == schedule
                    && period.person_medication_id == assignment
            })
            .map(|period| json!({"reason": period.reason, "note": period.note}))
    }

    fn stock_name(&self, id: i64) -> &str {
        self.medicines
            .get(&id)
            .and_then(|stock| {
                stock
                    .friendly_name
                    .as_deref()
                    .filter(|name| !name.is_empty())
                    .or(stock.name.as_deref())
            })
            .unwrap_or("Medication")
    }

    fn list(&self, person_name: &str, can_manage: bool, page: i64, has_next: bool) -> Value {
        let reference_date = Utc::now().with_timezone(&self.app_zone).date_naive();
        let schedules = self
            .schedules
            .iter()
            .map(|card| {
                let row = &card.row;
                let (stock, name) = match &card.medicine {
                    CardMedicine::Stock(id) => (Some(*id), self.stock_name(*id)),
                    CardMedicine::Prescription(name) => (None, name.as_str()),
                };
                json!({
                    "id": row.id,
                    "medication_id": stock,
                    "medication_name": name,
                    "dose_amount": decimal(row.dose_amount),
                    "dose_unit": row.dose_unit,
                    "dose_cycle": row.dose_cycle.and_then(DoseCycle::from_database),
                    "max_daily_doses": row.max_daily_doses,
                    "min_hours_between_doses": decimal(row.min_hours_between_doses),
                    "active": projection::schedule_active(row, reference_date),
                    "paused": !row.active,
                    "can_manage": can_manage,
                    "notes": row.notes,
                    "frequency": row.frequency,
                    "start_date": row.start_date,
                    "end_date": row.end_date,
                    "schedule_type": projection::schedule_type(row.schedule_type),
                    "schedule_config": row.schedule_config,
                    "origin_time_zone": row.origin_time_zone,
                    "current_pause_period": self.current_pause(Some(row.id), None)
                })
            })
            .collect::<Vec<_>>();
        let assignments = self
            .assignments
            .iter()
            .map(|row| {
                let kind = if row.administration_kind == 0 {
                    AdministrationKind::Routine
                } else {
                    AdministrationKind::AsNeeded
                };
                json!({
                    "id": row.id,
                    "medication_id": row.medication_id,
                    "medication_name": self.stock_name(row.medication_id),
                    "dose_amount": decimal(row.dose_amount),
                    "dose_unit": row.dose_unit,
                    "dose_cycle": row.dose_cycle.and_then(DoseCycle::from_database),
                    "max_daily_doses": row.max_daily_doses,
                    "min_hours_between_doses": decimal(row.min_hours_between_doses),
                    "active": row.active,
                    "paused": !row.active,
                    "administration_kind": kind,
                    "can_manage": can_manage,
                    "notes": row.notes,
                    "current_pause_period": self.current_pause(None, Some(row.id))
                })
            })
            .collect::<Vec<_>>();
        json!({
            "title": format!("Treatments for {person_name}"),
            "can_manage": can_manage,
            "page": page,
            "has_next": has_next,
            "groups": [
                {"kind": "schedules", "label": "Schedules", "records": schedules},
                {"kind": "assignments", "label": "Medication assignments", "records": assignments}
            ]
        })
    }
}

impl TreatmentPage {
    pub(crate) async fn index(&mut self, page: i64) -> Result<Value, OperationError> {
        if page < 1 {
            return Err(OperationError::Validation {
                details: json!({"errors": {"page": ["must be positive"]}}),
            });
        }
        let offset = page.saturating_sub(1).saturating_mul(20) as u64;
        let (cards, more) = cards(&self.page.tenant, self.subject.id, Some(offset)).await?;
        self.disclosure = self
            .disclosure
            .clone()
            .and(cards.disclosure(&self.page.tenant)?);
        let manage = self.management().await?;
        Ok(cards.list(&self.subject.name, manage, page, more))
    }
}
