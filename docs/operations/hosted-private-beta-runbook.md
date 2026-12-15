# Hosted private beta

The hosted beta is intended to serve separate households on a shared MedTracker
installation. Onboarding new households is gated on the household-unspecific
invitation flow and a production-like restore rehearsal for the current release.

For your own installation, use the [self-hosting guide](../self-hosting.md) or
the [Kubernetes deployment guide](../deployment.md).

## Invitation workflow

This diagram records the approved onboarding design. The Rust app supports
household-specific invitations today. The household-unspecific path still needs
implementation before operators can use it
([new-household onboarding](https://github.com/damacus/med-tracker/issues/1892)).

In the intended hosted flow, people read the public documentation and receive
their private link directly. Each link is single-use, tied to the recipient’s
verified email address, and expires after seven days. The current
household-specific invitation screen delivers its links by email.

```mermaid
flowchart TD
    A["Open private invitation link"] --> B{"Link valid and verified email matches?"}
    B -->|No| C["Invitation cannot be redeemed"]
    B -->|Yes| D{"Invitation type"}

    D -->|"Household-specific"| E["Join the named household with the invited role"]
    D -->|"Household-unspecific"| F["Welcome to MedTracker. You don’t belong to a household yet."]
    F --> G["Create a household and become its first owner"]
    F --> H["Leave setup for later"]
    G --> I["Invite others to the new household"]
```

Joining an existing household requires a household-specific invitation for that
household. The recipient joins after redeeming the link with the matching email,
with no further approval step.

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
  [installation runbook](loco-cutover-runbook.md).
- Rehearse recovery in an isolated environment using a current backup and its
  matching upload storage. Record the result against the
  [restore rehearsal issue](https://github.com/damacus/med-tracker/issues/1621).
  See [upload storage backup and restore](upload-storage-backup-and-restore.md)
  for recovery inputs and checks.

The [historical hosted hardening audit](../security/hosted-multi-tenant-hardening-audit.md)
records the previous deployment’s evidence and can inform checks for the current release.
