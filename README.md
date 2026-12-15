# MedTracker

MedTracker is an open-source medication tracker for individuals, families and
carers. See what’s due, what’s already been taken and what’s running low, all
from one household dashboard.

[Install with Docker Compose](docs/operations/loco-cutover-runbook.md#docker-compose) ·
[Install on Kubernetes](docs/operations/loco-cutover-runbook.md#helm) ·
[Read the docs](https://damacus.github.io/med-tracker/)

![MedTracker dashboard preview showing the Carter household, a scheduled dose and stock](docs/screenshots/dashboard-preview.png)

*Illustrative dashboard preview with fictional household data.*

## What you can do

- **Plan medication.** Set up regular and as-needed treatments, and get reminders
  for scheduled doses.
- **Share care.** See separate routines for the people you support and invite
  family members or carers to the household.
- **Check what happened.** Record doses and see who recorded them and when.
- **Keep track of stock.** See what’s left and spot low stock.

## Run it your way

Run MedTracker on your own infrastructure using prebuilt container images.
Use the [MedTracker API](docs/api/README.md) to pull data you have access to,
such as schedules and stock levels, into Home Assistant or a dashboard you build.

The [hosted private beta guide](docs/operations/hosted-private-beta-runbook.md)
explains the invitation workflow and current availability.

> [!IMPORTANT]
> MedTracker is in beta. Use it alongside your existing medication routine.
> Keep your usual reminders and care guidance in place.

[Ask a question](https://github.com/damacus/med-tracker/discussions) ·
[Report an issue](https://github.com/damacus/med-tracker/issues/new/choose) ·
[Report a security issue privately](https://github.com/damacus/med-tracker/security/advisories/new) ·
[Contribute](CONTRIBUTING.md) · [Licence](LICENSE)
