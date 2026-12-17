# Self-host MedTracker

Docker Compose and Kubernetes use a released MedTracker image and require
PostgreSQL 18 or later. Start with a new empty database.
The supplied Docker Compose configuration defaults to PostgreSQL 19.

| Where you want to run MedTracker | Start here |
| --- | --- |
| One machine with Docker | [Install with Docker Compose](operations/install-medtracker.md#docker-compose) |
| Your Kubernetes cluster | [Install with Helm](operations/install-medtracker.md#helm) |

If you’re developing MedTracker from a local checkout, see the
[technical quick start](quick-start.md).

For a reachable installation, have a public HTTPS origin and an SMTP provider
ready. Follow the install steps, then [create and verify the first owner's
account](operations/install-medtracker.md#first-sign-in). The owner can invite
others into their household. Use the [family setup guide](families/quick-setup.md)
for the next steps after signing in.

The system administrator role is separate from household ownership. Appoint one
if you need to manage registration settings, installation accounts or the NHS
medicine catalogue. See [first system administrator](kubernetes-user-seeding.md).

Existing installations should follow the upgrade steps for their deployment
method. Preserve the database, stored credentials and session keys during an
upgrade. Keep synthetic development fixtures on a private test installation.
