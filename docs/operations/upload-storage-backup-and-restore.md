# Storage backup and restore

Protect the PostgreSQL database and any configured S3-compatible storage
needed to recover the installation. The database contains MedTracker's
accounts, household and clinical records, imported catalogue records, and audit
history. See the [storage handoff](home-ops-portable-storage-handoff.md)
for the optional avatar and NHS dm+d archive stores.

## Record a recovery point

1. Record the application image, schema version, database recovery point,
   storage configuration, and time.
2. Capture a coordinated database and object-store recovery point. If an
   NHS dm+d import is in flight, account for its queued work and upload
   archive when choosing the recovery point.
3. Store recovery references in the approved records system. Protect and
   encrypt backup material and restrict access to recovery operators.

## Rehearse an isolated restore

1. Restore into an isolated database and, where used, isolated object
   storage with separate credentials. Keep outbound notifications and other
   production integrations disabled.
2. Start the matching image against the recovered services with the
   [restricted runtime database login](loco-cutover-runbook.md).
3. Verify sign-in, representative household data and role checks, and
   access to configured objects through the application. Check that a
   separate household cannot access another household's protected records.
4. Record the duration, image, recovery references, results and any gaps.
   Remove the rehearsal environment through your approved process.

MedTracker's household exports cover the [portable data contract](../api/portable-data.md).
Use the database and required object-store recovery points for full
installation recovery.
