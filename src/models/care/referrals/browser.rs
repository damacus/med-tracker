use super::*;
use sea_orm::ActiveEnum;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Submission {
    #[serde(skip_serializing)]
    pub(crate) authenticity_token: String,
    title: Option<String>,
    kind: Option<UpdateKind>,
    status: Status,
    source: String,
    event_date: String,
    factual_update: String,
    private_notes: String,
    expected_window: String,
    closure_reason: Option<String>,
    closure_wording: Option<String>,
}

impl Submission {
    pub(crate) async fn save(
        &self,
        db: &DatabaseTransaction,
        actor: AccountId,
        id: Option<Uuid>,
    ) -> Result<Uuid, OperationError> {
        let closure_reason = self
            .closure_reason
            .as_ref()
            .filter(|reason| !reason.is_empty())
            .map(|reason| {
                ClosureReason::try_from_value(reason)
                    .map_err(|_| validation("closure_reason", "invalid reason"))
            })
            .transpose()?;
        let evidence = EvidenceInput {
            status: self.status,
            source: self.source.clone(),
            event_date: (!self.event_date.is_empty()).then(|| self.event_date.clone()),
            factual_update: Some(self.factual_update.clone()),
            private_notes: Some(self.private_notes.clone()),
            expected_window: Some(self.expected_window.clone()),
            closure_reason,
            closure_wording: self.closure_wording.clone(),
        };
        match (id, self.kind, &self.title) {
            (None, None, Some(title)) => {
                let input = CreateInput {
                    title: title.clone(),
                    evidence,
                };
                Ok(create(db, actor, input).await?.id())
            }
            (Some(id), Some(kind), None) => {
                update(db, actor, id, UpdateInput { kind, evidence }).await?;
                Ok(id)
            }
            _ => Err(validation("body", "invalid referral form")),
        }
    }
}
