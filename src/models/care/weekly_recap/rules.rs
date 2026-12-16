#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeliveryState {
    Pending,
    Sent,
    Cancelled,
}

impl DeliveryState {
    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Sent => "sent",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Outcome {
    SmtpFailure,
    AcceptanceUnknown,
    Accepted,
    Replaced,
}

impl Outcome {
    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::SmtpFailure => "smtp_failure",
            Self::AcceptanceUnknown => "acceptance_unknown",
            Self::Accepted => "smtp_accepted",
            Self::Replaced => "newer_recap",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Rule {
    Retry,
    Accepted,
    Replaced,
}

impl Rule {
    pub(super) const fn label(&self) -> &'static str {
        match self {
            Self::Retry => "retry",
            Self::Accepted => "accepted",
            Self::Replaced => "replaced",
        }
    }
}

pub(super) struct Decision {
    pub(super) state: DeliveryState,
    pub(super) rule: Rule,
}

pub(super) fn transition(state: DeliveryState, outcome: Outcome) -> Option<Decision> {
    if state != DeliveryState::Pending {
        return None;
    }
    let (state, rule) = match outcome {
        Outcome::SmtpFailure | Outcome::AcceptanceUnknown => (DeliveryState::Pending, Rule::Retry),
        Outcome::Accepted => (DeliveryState::Sent, Rule::Accepted),
        Outcome::Replaced => (DeliveryState::Cancelled, Rule::Replaced),
    };
    Some(Decision { state, rule })
}

#[cfg(test)]
mod tests {
    use super::{DeliveryState, Outcome, Rule, transition};

    #[test]
    fn pending_retries_until_accepted_or_replaced() {
        for outcome in [Outcome::SmtpFailure, Outcome::AcceptanceUnknown] {
            let decision = transition(DeliveryState::Pending, outcome).unwrap();
            assert_eq!(decision.state, DeliveryState::Pending);
            assert_eq!(decision.rule, Rule::Retry);
        }
        let sent = transition(DeliveryState::Pending, Outcome::Accepted).unwrap();
        assert_eq!(sent.state, DeliveryState::Sent);
        assert_eq!(sent.rule, Rule::Accepted);
        let replaced = transition(DeliveryState::Pending, Outcome::Replaced).unwrap();
        assert_eq!(replaced.state, DeliveryState::Cancelled);
        assert_eq!(replaced.rule, Rule::Replaced);
    }

    #[test]
    fn terminal_deliveries_cannot_be_retried_or_replaced() {
        for state in [DeliveryState::Sent, DeliveryState::Cancelled] {
            for outcome in [
                Outcome::Accepted,
                Outcome::SmtpFailure,
                Outcome::AcceptanceUnknown,
                Outcome::Replaced,
            ] {
                assert!(transition(state, outcome).is_none());
            }
        }
    }
}
