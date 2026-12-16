# ADR 0027: Weekly recap delivery

- Status
  Accepted
- Date
  2026-12-15

## Decision

Use push for actionable carer alerts. Offer email for the opt-in weekly recap
because an inbox is suitable for later review. The email links to a signed-in
report and carries no care details. Consent belongs to the current membership
period. Evaluate the previous Monday through Sunday
at 08:00 on Monday in the household time zone. A refill need alone warrants a
recap. Keep the refill forecast current when someone opens the report.

Keep one delivery per recipient, household and recap week. A pending delivery
can retry until a newer recap enters delivery for that recipient and household.
A quiet week leaves any pending retry alone. An accepted SMTP submission is
sent. A replaced delivery is cancelled. Record named transitions and attempt
outcomes without retaining message content or recipient addresses in the audit.

## Verification

Check recipient and household eligibility before each attempt and current care
access when opening the report. Exercise revoked access, opt-out, tenant
isolation, stale claims, concurrent workers, replacement while a retry is
pending, and SMTP failure and recovery. An unacknowledged SMTP attempt can be
retried and may produce a duplicate. Confirm delivery using local Mailpit with
synthetic fixtures.
