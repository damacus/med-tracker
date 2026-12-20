use super::*;
use sea_orm::ActiveEnum;
use sha2::{Digest, Sha256};

impl Detail {
    pub(crate) fn revision(&self) -> Uuid {
        let mut digest = Sha256::new();
        digest.update(self.id().as_bytes());
        for entry in &self.evidence {
            digest.update(entry.id.as_bytes());
        }
        revision_id(digest)
    }
}

fn revision_id(hash: Sha256) -> Uuid {
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&hash.finalize()[..16]);
    uuid::Builder::from_custom_bytes(bytes).into_uuid()
}

pub(super) fn stale() -> OperationError {
    OperationError::Conflict {
        code: "referral_changed".into(),
        details: serde_json::json!({}),
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Submission {
    #[serde(skip_serializing)]
    pub(crate) authenticity_token: String,
    pub(crate) revision: Uuid,
    #[serde(skip_serializing)]
    pub(crate) viewer: String,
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
        access: &Access<'_>,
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
                let mut digest = Sha256::new();
                digest.update(access.recorder.id.to_be_bytes());
                digest.update(access.subject.get().to_be_bytes());
                digest.update(self.revision.as_bytes());
                let id = revision_id(digest);
                if referral::Entity::find_by_id(id).one(db).await?.is_some() {
                    return Err(stale());
                }
                Ok(create_with_id(db, access, input, id).await?.id())
            }
            (Some(id), Some(kind), None) => {
                update(
                    db,
                    access,
                    id,
                    UpdateInput { kind, evidence },
                    Some(self.revision),
                )
                .await?;
                Ok(id)
            }
            _ => Err(validation("body", "invalid referral form")),
        }
    }
}
