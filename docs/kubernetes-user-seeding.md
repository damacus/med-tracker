# First accounts on Kubernetes

Follow [Install with Helm](operations/loco-cutover-runbook.md#helm) to create
the service. Make sure the HTTPS origin and [SMTP](mail-setup.md) are working.
Use [first sign-in](operations/loco-cutover-runbook.md#first-sign-in) to
register and verify the first household owner through the browser.

## Appoint the first system administrator

The system administrator manages installation-wide settings and is a separate
role from household owner. Appoint an existing verified and enabled account.

Use a one-off operator process or Kubernetes Job with the deployed image and
the PostgreSQL superuser connection for this database. Read the database
connection from a Secret scoped to that process. Supply the following arguments
to the image entrypoint, substituting the verified account's email and the
operator's own identity and reason:

```text
--environment production task platform-admin-bootstrap email:owner@example.org operator:installation-owner "reason:Initial system administrator"
```

A Job uses an argument array with the reason string as a single element. Keep
the bootstrap credential out of the web, worker and scheduler workloads. The
host equivalent is described in [Manage people and household
access](user-management.md#appoint-the-first-system-administrator).

The task records the appointment in the audit trail. Repeating it for the
same active administrator is safe. After the task succeeds, sign in to the
account and confirm that **Administration** includes **Service settings**.
On a private installation, select **Invite only** in **Registration access**,
or set the deployment's `INVITE_ONLY` policy after the first account exists.

## Invite household members

Sign in as the household owner or administrator. Open **Administration** →
**Users** in that household and send an invitation to the person's email
address. The invitation grants access to that household. Ask the recipient to
follow the [family setup guide](families/quick-setup.md).

For a private hosted installation that needs to provision a separate household,
see the [hosted beta runbook](operations/hosted-private-beta-runbook.md).
