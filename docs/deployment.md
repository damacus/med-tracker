# Deploy MedTracker

[Install MedTracker](operations/install-medtracker.md) with Docker Compose
or on Kubernetes using Helm. Both use the same released image and require a fresh
database on PostgreSQL 18 or later. Docker Compose defaults to PostgreSQL 19.
A first-run account needs email verification. Configure
[SMTP](mail-setup.md) before registering the household owner.

## Before starting

- Choose a release and use its matching deployment files. See
  [Linux images](operations/container-images.md) for image tags and checks.
- Choose a stable HTTPS origin before anyone creates a passkey. Set
  `MEDTRACKER_PUBLIC_HOST` and `MEDTRACKER_PUBLIC_ORIGIN` to that origin.
  The production Compose overlay derives both settings from
  `MEDTRACKER_PUBLIC_HOST`. Internal listen ports can differ from the public
  origin.
- Use distinct database identities for initial setup, schema updates and
  runtime. Initial setup creates the internal roles and access policies.
  Reserve the administrator credential for the one-off operator process.
- Keep the same authentication secrets across replicas and restarts. Use the
  generated Compose configuration or supply persistent secrets through the
  deployment's secret manager. See the
  [production environment reference](operations/production-environment.md).
- Set up private object storage if using avatars or NHS dm+d. Check that the
  installation has a working recovery path before entering real care records.

## Check the installation

1. Confirm the setup and update processes completed and the HTTPS
   `/health` endpoint responds successfully.
2. Check that the web service, worker and single scheduler are running.
3. [Register and verify the first owner](operations/install-medtracker.md#first-sign-in)
   and confirm they can sign in.
4. Confirm the [registration policy](operations/production-environment.md#registration-policy)
   matches how people should gain access.
5. Send a household invitation to a test address you control and confirm that
   the worker delivers it and its link opens on the public origin.

See [Passkey setup](passkey-setup.md) and [Two-factor
authentication](two-factor-authentication.md) for account security after sign-in.
For an upgrade, follow the steps in the installation guide for your platform.
