# Production environment reference

Use the [installation guide](install-medtracker.md) for the complete Docker
Compose and Kubernetes procedures. Store credentials in private deployment
configuration.

## Public origin and sessions

| Variable | Purpose |
| --- | --- |
| `MEDTRACKER_PUBLIC_HOST` | Public HTTPS origin in Loco server configuration. |
| `MEDTRACKER_PUBLIC_ORIGIN` | Canonical public HTTPS origin for authentication and generated links. Set it to the same origin as the public host. |
| `MEDTRACKER_COOKIE_SECURE` | Leave `true` for production, including when TLS terminates at a reverse proxy. |
| `AUTH_SESSION_SECRET` | Persistent authentication and signing secret. |
| `MEDTRACKER_SESSION_KEY` | Persistent Base64-encoded 64-byte browser session key. |
| `PORT` / `BINDING` | Internal listen port and address. The release image defaults to `0.0.0.0:5150`. |

The Compose setup task generates the secrets and saves them in its configuration
volumes. Helm reads supplied secrets from `med-tracker-runtime`. Keep them
stable across replicas, upgrades and restarts.

## Database connections

Use PostgreSQL 18 or later. Docker Compose defaults to PostgreSQL 19.
Set `DATABASE_URL`, or supply `PGHOST`, `PGDATABASE`,
`PGUSER` and `PGPASSWORD` together. `PGPORT` defaults to 5432. An explicit
`DATABASE_URL` takes precedence.

| Process | Database access |
| --- | --- |
| Initial database setup | Administrator for the fresh database. |
| Schema update | Separate non-superuser schema-update login. |
| Web, worker, scheduler | Restricted runtime login, subject to row-level security. |

See [PostgreSQL connection fields](install-medtracker.md#postgresql-connection-fields)
for the setup credentials. The packaged configuration uses a database pool of
one to four connections per process and a PostgreSQL job queue. Account for
database connections across replicas and the queue. Run one scheduler and keep
runtime schema migration disabled.

## Registration policy

`INVITE_ONLY=true` requires an invitation for new registrations.
`INVITE_ONLY=false` explicitly opens registration. When unset, the service uses
the stored setting. A missing setting is initialised based on whether there is
an active household owner. An existing open setting stays open until changed.

For a fresh private self-hosted installation, allow the first owner to
register while the endpoint is restricted to the operator. Then set
**Invite only** under **Administration** → **Service settings** →
**Registration access**, or pin `INVITE_ONLY=true` in the runtime environment.
The stock Compose overlay uses the stored setting. To pin it in Compose, pass
the variable to the runtime containers through an additional Compose override.
Set the Kubernetes environment on the web container in the Helm runtime
values, which share their environment with worker and scheduler.

Keep the hosted beta invite-only. See the
[hosted beta runbook](hosted-private-beta-runbook.md) for separate household
provisioning status.

## Mail and optional integrations

- [Mail setup](../mail-setup.md) covers SMTP and verification.
- [Notification delivery](notification-delivery.md) covers push notification
  settings.
- [Optional integrations](optional-integrations.md) covers private object
  storage, catalogue services, AI help and OIDC.
- [Linux images](container-images.md) lists runtime processes, health probes and
  temporary storage requirements.
