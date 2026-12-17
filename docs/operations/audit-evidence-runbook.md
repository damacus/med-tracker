# Audit evidence operations

The current application exposes household-scoped **Security audit** and
stores audit records and the chained ledger in PostgreSQL. See
[Security audit](../audit-trail.md) for the available operator view.

Independent ledger verification, signed exports, and Object Lock publication
have no supported operator commands in the current application. If your
deployment requires independent verification or immutable external evidence,
record that as an unmet acceptance requirement.

## Back up and rehearse recovery

Include the audit tables in the PostgreSQL recovery set. Use the
[isolated restore checklist](upload-storage-backup-and-restore.md) and
record the restored version, recovery point, operator, duration, and
verification result. Test that an authorised account can view the expected
household audit events and that a separate household cannot access them.
These checks cover recovery and access through the application.

## Preserve incident evidence

Preserve relevant database snapshots and deployment logs through the
approved incident process. Record opaque request or trace references and
access the evidence only through authorised operator accounts. Keep audit
records intact while investigating. Follow the
[retention policy](../compliance/audit-retention-policy.md) for approval,
legal holds, and disposal.
