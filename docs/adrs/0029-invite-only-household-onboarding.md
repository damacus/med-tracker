# ADR 0029: Invite-only household onboarding

- Status
  Accepted direction for [#1892].
- Date
  2026-12-19

## Context

Hosted MedTracker keeps registration invite-only. Household administrators
can invite people into a household they manage. A separate household needs an
invitation for its first owner.

## Decision

A platform administrator confirms fresh MFA and supplies the household name
and first owner's email. MedTracker validates the request, provisions the
household and sends a single-use first-owner invitation. The email link opens
account setup directly. The recipient creates an account with the invited
email address and joins as the first owner. Existing-account transfers use a
separate flow and are outside this decision.

Keep hosted public registration closed throughout. Check platform authority
independently of household roles and support access. Rejected or retried
requests must preserve consistent state and must not create duplicate
households, memberships or invitations. Audit the request and outcome without
recording invitation tokens or health data.

```mermaid
flowchart TD
    A["Hosted registration is invite-only"] --> B{"How is the person joining?"}
    B -->|Existing household| C["Household administrator sends a member invitation"]
    B -->|Separate household| D["Platform administrator confirms fresh MFA"]
    D --> E["Provide household name and first owner's email"]
    E --> F["MedTracker creates the household and sends a first-owner invitation"]
    C --> G["Recipient opens the email link"]
    F --> G
    G --> H["Complete account setup, or sign in for an existing-household invite"]
    H --> I{"Accept invitation"}
    I -->|Existing household| J["Join with the invited role"]
    I -->|First-owner invitation| K["Join the new household as owner"]
```

## Verification

Cover household-admin denial, stale MFA, invalid input, retries, single-use
acceptance and household isolation. Document the supported operator steps in
the hosted-beta runbook once the flow is verified.

[#1892]: https://github.com/damacus/med-tracker/issues/1892
