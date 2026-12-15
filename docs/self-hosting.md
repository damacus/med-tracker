# Self-host MedTracker

Choose how you want to run your own installation. Both routes use a released
MedTracker image and require PostgreSQL 18 or later. Start with a new empty database.
The supplied Docker Compose configuration defaults to PostgreSQL 19.

| Where you want to run MedTracker | Start here |
| --- | --- |
| One machine with Docker | [Install with Docker Compose](operations/loco-cutover-runbook.md#docker-compose) |
| Your Kubernetes cluster | [Install with Helm](operations/loco-cutover-runbook.md#helm) |
| An isolated development checkout | [Technical quick start](quick-start.md) |

For a reachable installation, have a public HTTPS origin and an SMTP provider
ready. Follow the install steps, then [create and verify the first owner's
account](operations/loco-cutover-runbook.md#first-sign-in). The owner can invite
others into their household. Use the [family setup guide](families/quick-setup.md)
for the next steps after signing in.

The system administrator role is separate from household ownership. Appoint one
if you need to manage registration settings, installation accounts or the NHS
medicine catalogue. See [first system administrator](kubernetes-user-seeding.md).

Existing installations should follow the upgrade steps for their deployment
method. Preserve the database, stored credentials and session keys during an
upgrade. Keep synthetic development fixtures on a private test installation.
