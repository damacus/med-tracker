# Design

## Accepted Rust direction

The root application uses [Loco 1.4](../Cargo.toml), Tera/DaisyUI and PostgreSQL.
The Rails application is archived in Git history. The accepted decisions guide
implementation and have their own verification requirements.

PostgreSQL 18 is the minimum. CI runs integration and browser tests on PostgreSQL 19.
Local Compose defaults to PostgreSQL 19. For a disposable PostgreSQL 18 database,
set `MEDTRACKER_POSTGRES_IMAGE=postgres:18-alpine` and use a fresh data volume.
Keep any existing PostgreSQL 19 data volume with a PostgreSQL 19 image. Changing
the image cannot downgrade a data volume.

When moving an existing cluster to a newer major version, follow the
[PostgreSQL major-version upgrade guide](https://www.postgresql.org/docs/19/upgrading.html).

For the current Rust role checks, administration pages, platform-only NHS dm+d
importer and synthetic seed limitations, see [Manage People and Household
Access](user-management.md#household-roles).

- [Accounts, people and households](adrs/0013-accounts-people-and-households.md)
- [Household inventory and personal care](adrs/0014-household-inventory-and-personal-care.md)
- [Authentication, membership and tenancy](adrs/0015-authentication-membership-and-tenancy.md): native authentication maps directly to Account–Person, without a separate `users` table
- [Fresh Rust without legacy compatibility](adrs/0016-fresh-rust-without-legacy-compatibility.md)
- [Personal-history download authorisation and audit](adrs/0017-personal-history-download-authorisation-and-audit.md): design accepted; implementation and verification pending
- [SMART deferral and future interoperability uses](adrs/0018-defer-smart-and-record-interoperability-uses.md): SMART implementation deferred until after migration; candidate uses are exploratory
- [Explicit household permission for AI suggestions](adrs/0021-household-ai-consent.md): default off, manager-controlled and rechecked before each outbound step
- [Personal care history follows the person](adrs/0023-personal-care-history-and-guardian-access.md). This decision covers history after household deletion and a minor’s guardian’s access across households.
- [Daily schedules follow the person’s named dose slots](adrs/0024-person-owned-dose-slots.md).
- [Invite-only household onboarding](adrs/0029-invite-only-household-onboarding.md).
- [Weekly recap delivery](adrs/0027-weekly-recap-delivery.md).
- [The household owns the care time zone](adrs/0028-household-time-zone.md).
- [Coordinate the signed-in episode read](adrs/0030-episode-read-pilot.md).
- [Share signed-in page reads within one request](adrs/0031-authenticated-page-reads.md).
- [Set performance budgets per request and fixture](adrs/0032-page-performance-evidence.md).
- [Use DaisyUI defaults for web components](adrs/0033-daisyui-component-decisions.md).
- [Keep a reviewed monitor photo with a blood pressure reading](adrs/0038-reading-photos.md).

Proposed connected services decisions cover [personal connections](adrs/0034-connected-health-services.md),
[source identity](adrs/0035-imported-health-data.md) and
[disclosure and withdrawal](adrs/0036-connected-service-disclosure.md).

[ADR 0037](adrs/0037-reviewed-as-needed-doses.md) proposes how the phone and server preserve a reviewed as-needed dose across concurrent edits and retries.

An active minor who has no effective guardian in any household may have an
eligible open local guardian link restored, or a household owner or administrator
may appoint a currently eligible adult participant through the dedicated
recovery journey. Each appointment creates new attributable declaration authority;
withdrawn and superseded declarations remain final. Recovery confirmation uses
opaque latest-history and local-link snapshots plus a reason; the link snapshot
rotates on activation/deactivation. The database rechecks global
authority under a subject lock. The birthday rule conservatively spans UTC−12
through UTC+14, which can delay recovery for about 26 hours near adulthood.

## Purpose

MedTracker records medication schedules, direct assignments, and
administrations with guardrails for timing, dose limits, and stock, while
preserving attributable history inside a household authorization boundary.

## Architecture

MedTracker is a modular monolith. Loco owns application boot and registration.
Domain operations enforce business rules on the server, and
[Tera templates](../assets/views/) render the browser UI. The
[bounded-context map](adrs/0009-bounded-context-map.md) describes how the
domain responsibilities fit together. The accepted Rust decisions above
govern current identity and care authority.

### MedTracker choices beyond stock Loco

- **Domain workers and tasks.** Loco workers and tasks live with their domain
  code under `src/models/` so entry points and business rules share ownership.
  For example, review-prompt refresh defines both its worker and its task in
  [the review-prompt module](../src/models/care/review_prompts/refresh.rs).
  [The application hooks](../src/app.rs) register them with Loco.
- **Transactional invitation mail.** Issuing or resending a mail-enabled
  invitation writes the invitation change, audit effects, delivery attempt and
  `pg_loco_queue` job in the same tenant transaction. The job must become visible
  only if the invitation commits, and a failed enqueue must roll back the
  invitation and its audit effects. The outbox inserts the job through that
  transaction, and the worker rechecks eligibility before sending through
  Loco's mailer. See [invitation creation](../src/models/care/invitations/issuing.rs),
  [resend](../src/models/care/invitations/lifecycle.rs),
  [outbox](../src/models/care/invitations/delivery.rs),
  [worker](../src/models/care/invitations/delivery/worker.rs) and
  [rollback coverage](../tests/care_api/invitations.rs).
- **Better Auth for authentication.** The published Rust Better Auth releases
  provide the native SeaORM store and authentication plugins for passwords,
  verification and recovery, sessions, passkeys, MFA, provider sign-in and
  personal API keys. MedTracker maps identity to Account and Person, checks
  account activation and credential scope, and owns current household membership,
  care disclosure and PostgreSQL row-level security (RLS). This gives household
  authority a single owner and keeps invitation acceptance and audit effects
  within application transaction boundaries. See [dependencies](../Cargo.toml),
  [native wiring](../src/models/identity/better_auth/native_instance.rs),
  [tenant access](../src/models/access.rs) and
  [ADR 0015](adrs/0015-authentication-membership-and-tenancy.md).
- **Server-side browser sessions.** The browser identity bridge adapts a
  verified Better Auth session for MedTracker's browser handlers. The
  `axum_session` store persists browser state in `browser_sessions` via
  `axum_session_sqlx`, reusing the PostgreSQL pool held by Loco's SeaORM
  connection. This gives browser routes server-side state and application
  session lifetime checks under the existing database configuration. See
  [browser identity and session setup](../src/models/identity/browser.rs).
- **Acceptance tests with real RLS and runtime credentials.** Boot the real
  Loco application to exercise its routes, middleware and database policies.
  Use Loco `TestServer` for in-process HTTP acceptance, with `ConnectInfo` for
  peer-aware middleware. Keep real socket coverage for transport behaviour,
  including actual peer addresses, and for browser journeys. API scenarios use
  a run-owned PostgreSQL database prepared by [nextest setup](../.config/nextest.toml),
  with restricted runtime credentials and tenant-scoped fixtures. Browser
  journeys use template-cloned databases with restricted logins. Privileged
  setup stays in the harness. See
  [RLS and TestServer coverage](../tests/shared_api.rs),
  [socket-based API coverage](../tests/care_api.rs) and
  [browser harness](../tests/support/harness.rs).
- **PostgreSQL-specific fresh-schema operations.** The fresh baseline uses
  SeaORM's `SchemaManager` and SeaQuery for ordinary tables and foreign keys.
  PostgreSQL roles and grants, forced RLS and its policies, and PL/pgSQL
  function and trigger bodies require database features those builders do not
  expose. Keep those operations isolated so PostgreSQL enforces tenant and
  audit invariants. Use SeaORM wherever it can express the operation and
  document the exact limitation for each new exception. See
  [fresh migration](../migration/src/fresh/mod.rs),
  [RLS setup](../migration/src/fresh/security.sql),
  [an example migration](../migration/src/m20261028_000020_person_schedules.rs)
  and [ADR 0016](adrs/0016-fresh-rust-without-legacy-compatibility.md).
- **Global truncation is disabled.** The Loco truncate hook returns an error
  and application configuration disables truncation, protecting retained data
  from framework-wide reset. Tests isolate data in disposable databases and
  tenant scenarios. See [the hook](../src/app.rs),
  [test configuration](../config/test.yaml) and
  [database fixture lifecycle](../tests/support/db.rs).
- **Explicit browser and HTTP middleware.** Loco route hooks attach the
  Better Auth identity bridge, session store and CSRF layers to browser
  routes. The shared HTTP boundary derives the request source from socket
  peer and trusted-proxy information for authentication and API rate limits.
  Request tracing wraps these layers so rejected requests can be correlated
  without logging clinical input. See [route hooks](../src/app.rs),
  [browser layers](../src/models/identity/browser.rs),
  [identity HTTP boundary](../src/models/identity/better_auth/http.rs),
  [API rate limiting](../src/controllers/api/rate_limit.rs) and
  [request tracing](../src/request_trace.rs).

## Core Domain Records

| Record | Present responsibility |
| --- | --- |
| `Person` | Demographic details, care capacity, and the individual whose care data is tracked |
| `Account` | Authentication identity and profile linked directly to one person |
| `HouseholdMembership` | An account's participation and role in one household |
| `CarerRelationship` | Descriptive care responsibility between two people; not authority by itself |
| `Medication` | Shared catalogue, administration-default, and inventory persistence record for one medicine/product |
| `MedicationDosageOption` | Shared selectable dose identity, age-based and regimen administration defaults, and optional dose-specific inventory record |
| `Schedule` | Medication schedule supporting planned doses and retained PRN semantics |
| `PersonMedication` | Direct routine or as-needed administration source without a schedule |
| `MedicationTake` | Immutable record of one completed administration from exactly one source |
| `HealthEvent` | Recorded illness or suspected side effect for a person |
| `MedicationReviewPrompt` | Practitioner-review state with an immutable medication-interaction evidence snapshot |

Use the [Glossary](glossary.md) as the source of truth for these terms and for
the distinction between care responsibility and authority.

## Medication Safety Rules

`Schedule` and `PersonMedication` expose the applicable dose and timing rules.
For ordinary dose recording, the [dose-writing operation](../src/models/care/doses/writing.rs)
checks dose and timing rules and applies the stock change when creating a
`MedicationTake`. The take stores a dose snapshot and its concrete source.
Persisting a valid take mutates only the selected tracked inventory source when
inventory tracking is enabled and retains the selected source on the historical
record. A valid take may use untracked inventory without changing a quantity.

Stock choices and dose submission use the same exact identity rule. An
alternative row requires a complete NHS dm+d system, product class (`VMP`,
`AMP`, `VMPP` or `AMPP`), code and stock unit that match the applicable source.
For a linked schedule, use the product, stock unit and dose default saved in
the prescription. For an unlinked schedule or direct assignment, use the
original inventory row's values. The original row remains available without
catalogue metadata for unlinked sources and under the private-schedule fallback
in [ADR 0014](adrs/0014-household-inventory-and-personal-care.md).
Those product concepts identify medicine, formulation and strength; broader
`VTM`, trade-family and unknown catalogue concepts cannot establish a match.
The inventory `portable_id` identifies a stock row, not a medicinal product.
The medication `dose_amount` is an administration default, not chemical strength.
Names, descriptive dose text and unit conversions never establish a match.
Catalogue class semantics follow the [NHS dm+d model](https://digital.nhs.uk/services/terminology-and-classifications/dm-d).

[Portable import](../src/models/care/portable_imports/writing.rs) restores
immutable history without replaying stock changes.

Important timing concepts include:

- `max_daily_doses`
- `min_hours_between_doses`
- `dose_cycle`
- schedule-specific effective doses and dates

## Person Types and Authority

Person type models care capacity:

- `adult`
- `minor`
- `dependent_adult`

Household membership role models tenant governance:

- `owner`
- `administrator`
- `member`

Current household membership governs household access. Cross-household
disclosure and guardian authority follow the accepted care rules in
[ADR 0014](adrs/0014-household-inventory-and-personal-care.md) and
[ADR 0023](adrs/0023-personal-care-history-and-guardian-access.md).

## Supporting Read Models and Delivery

[Reports](../src/models/care/reports.rs) build read-only projections from care
records. [Review prompts](../src/models/care/review_prompts.rs) manage
medication-safety evidence and practitioner review state.

Notifications own person preferences, subscriptions, delivery deduplication,
and push transport. Reminder and stock notification jobs consume outcomes from
the contexts that own administration and inventory rules.

## Auditing and Compliance

Critical model changes are versioned for traceability. Security and workflow
events are recorded with household, account, membership, and request context,
then projected into append-only compliance evidence. Audit records observe
domain outcomes; they do not own medication, inventory, or authorization
decisions. See [Audit Trail](audit-trail.md).

## UI and Accessibility Direction

UI behavior and styling are guided by:

- [Web UI decisions](ui.md)
- [Accessibility](accessibility.md)
- [Theming](theming.md)
