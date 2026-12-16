# Security audit

MedTracker records security events for operations such as account changes,
household membership changes and access to protected records. The current
application stores these events in PostgreSQL and maintains a chained audit
ledger. Operational logs serve a separate purpose. See
[Application observability](operations/application-observability.md).

## View a household's audit events

1. Sign in with permission to manage the household and select that household.
2. Open **Administration**, then **Security audit**.
3. Filter entries by event type or date.
4. Open an event to see its details.

The household view is scoped to the selected household. Treat details such as
actor names and operational identifiers as sensitive. Share audit evidence
only through the deployment's approved records process.

## Operate and retain evidence

Include the PostgreSQL database when rehearsing backup and recovery. Protect
the database owner's credentials separately from the restricted runtime
login.

The current application has no supported command for an independent audit
ledger verification, signed evidence export, or Object Lock publication. See
[Audit evidence operations](operations/audit-evidence-runbook.md) for the
operational gap and [the audit retention policy](compliance/audit-retention-policy.md)
for the records-governance policy.
