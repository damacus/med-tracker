# Hosted private beta

The hosted beta is intended to serve separate households on a shared MedTracker
installation. Onboarding new households is gated on the first-owner
invitation flow and a production-like restore rehearsal for the current release.

For your own installation, use the [self-hosting guide](../self-hosting.md) or
the [Kubernetes deployment guide](../deployment.md).

## Invitation workflow

A household administrator can invite someone to an existing household. A system
administrator can create a separate household and invite its first owner.
Both links are sent by email, expire after seven days and can be redeemed once.
Public signup stays closed.

```mermaid
flowchart TD
    A["Open the private link from the email"] --> B{"Is the link valid and unused?"}
    B -->|No| C["Ask the sender for a new invitation"]
    B -->|Yes| D{"Invitation type"}
    D -->|Existing household| E["Join the named household with the invited role"]
    D -->|New household| F["Set up an account using the invited email address"]
    F --> G["Become the new household’s first owner"]
    G --> H["Invite other household members"]
```

### Invite the first owner

1. Sign in as a system administrator with a password and authenticator app
   enrolled.
2. Open **Administration → Users → All accounts → Invite new household owner**.
3. Enter the household name and the first owner’s email. Use an email address
   that does not have a MedTracker account yet.
4. Confirm with your password and a current authenticator code. MedTracker creates
   the household and queues the setup email together.
5. The recipient follows the emailed link, completes account setup and verifies
   their email. They can then sign in to their new household as its owner.

If the link has expired, repeat the steps with the same household name and email
to renew the invitation for the existing new household.

## Release checks

Before onboarding a new household:

- Keep `INVITE_ONLY=true` on the hosted service. See the
  [production environment](production-environment.md) for registration and
  database credential settings.
- Verify both invitation journeys and their audit events with the release
  candidate under restricted runtime credentials. Exercise mismatched emails,
  expired and reused links, concurrent redemption, and denial of access to an
  unrelated household.
- Verify the deployed release and its database roles against the
  [installation runbook](install-medtracker.md).
- Rehearse recovery in an isolated environment using a current backup and its
  matching upload storage. Record the result against the
  [restore rehearsal issue](https://github.com/damacus/med-tracker/issues/1621).
  See [upload storage backup and restore](upload-storage-backup-and-restore.md)
  for recovery inputs and checks.

The [historical hosted hardening audit](../security/hosted-multi-tenant-hardening-audit.md)
records the previous deployment’s evidence and can inform checks for the current release.
