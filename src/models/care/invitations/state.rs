use super::household_invitation::{Column, Model};
use chrono::NaiveDateTime;
use sea_orm::{ColumnTrait, Condition};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvitationStatus {
    Pending,
    Accepted,
    Revoked,
    Expired,
}

impl InvitationStatus {
    pub(super) fn at(invitation: &Model, now: NaiveDateTime) -> Self {
        if invitation.accepted_at.is_some() {
            Self::Accepted
        } else if invitation.revoked_at.is_some() {
            Self::Revoked
        } else if invitation.expires_at > now {
            Self::Pending
        } else {
            Self::Expired
        }
    }

    pub(super) fn condition(self, now: NaiveDateTime) -> Condition {
        match self {
            Self::Accepted => Condition::all().add(Column::AcceptedAt.is_not_null()),
            Self::Revoked => Condition::all()
                .add(Column::AcceptedAt.is_null())
                .add(Column::RevokedAt.is_not_null()),
            Self::Pending | Self::Expired => Condition::all()
                .add(Column::AcceptedAt.is_null())
                .add(Column::RevokedAt.is_null())
                .add(match self {
                    Self::Pending => Column::ExpiresAt.gt(now),
                    _ => Column::ExpiresAt.lte(now),
                }),
        }
    }
}
