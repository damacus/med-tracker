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

## Connect a mobile app

Sign in on a desktop, open **My Profile → Connect mobile app** and scan the code with MedTracker on iOS. You can also type the displayed address. Both use the configured HTTPS origin, including any public port. No credentials, account details or sign-in tokens are encoded. The phone still needs network access, a trusted TLS certificate and its own sign-in. Register the iOS public client with the exact callback and the `medtracker offline_access` scopes. The release build uses `medtracker-ios` and `medtracker://oauth/callback`.

### Optional Bonjour discovery

Local discovery is off by default. Enable it on one web replica only if everyone on the LAN may see that a MedTracker server is present. Use a neutral name without household or patient details. The web process advertises `_medtracker._tcp.local.` with TXT fields `v=1` and `origin`. Clients use the HTTPS origin for requests. The origin must resolve on the phone and reach your reverse proxy or Ingress. The local service address may belong to the web host behind that proxy.

Set these variables on the web process and restart it.

```dotenv
MEDTRACKER_DISCOVERY_ENABLED=true
MEDTRACKER_DISCOVERY_NAME=MedTracker
```

- In Compose, set the variables in the deployment environment. Keep the existing reverse proxy and database network. A private bridge normally confines multicast to that bridge. A second LAN interface such as macvlan can provide multicast where the host supports it. Switching to host networking discards port mappings and may expose the internal HTTP listener.
- With Helm, set the variables under `controllers.web.containers.app.env`. The pod needs an interface with multicast access to the client LAN. An Ingress alone carries no mDNS traffic. The sample leaves host networking disabled.
- Allow link-local multicast on UDP 5353 on the intended network. Check from another Mac on the same LAN with `dns-sd -B _medtracker._tcp local.` and inspect the result with `dns-sd -L "MedTracker" _medtracker._tcp local.`. Confirm that the origin matches the desktop address and that the service disappears after graceful shutdown.

If the network isolates clients or crosses VLANs, use the code or manual address. Set `MEDTRACKER_DISCOVERY_ENABLED=false` and restart to withdraw advertising. This does not disable the desktop code or invalidate sessions.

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
