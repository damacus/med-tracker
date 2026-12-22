# Authenticated browser GET inventory

The dashboard candidate on base `70136afed` registers 136 GET paths through the browser layers in `src/app.rs`. The counts below cover 117 application and account paths and 19 authentication, protocol or retired paths. They count registrations, including aliases, once each. Full pages, fragments, redirects and downloads on the same path need separate checks. This is a source inventory. It does not establish timing, budget or security acceptance.

## Shared loaders

- `src/models/identity/browser.rs` applies browser session, identity and CSRF layers. Keep server-side session updates and response cookies in scope when measuring a request. Anonymous, expired, revoked and changed-household cases need their existing outcomes.
- `src/controllers/shell.rs` extracts `ShellViewEngine` before the handler. For a household shell it calls `begin_with_membership_lookup` in `src/controllers/medications.rs`, then `load_authorized`. The standard path authenticates and enters the requested tenant, reads account, management and portrait data, commits, loads the switcher roster and selection, then checks platform administration separately. The standard `medications::begin` spans authentication, a distinct scope lookup, then tenant admission and session revalidation in `BrowserPrincipal::begin_household_slug`. Many handlers call `medications::begin` again for the body. Count the full request once. Attribute calls by phase and transaction before adding any savings. Navigation calls `shell::load` directly.
- `src/models/identity/browser/page.rs` coordinates the episode pilot and candidate full dashboard. It locks the session for actor lookup, releases that connection, resolves platform navigation separately, enters the restricted tenant, locks and checks the session again, then verifies the roster, binding, platform state and model-supplied disclosure at the end. Keep required locks through rendering, commit before release and roll back on denial. A successful shell check cannot authorise a page's records.
- Profile and administration can resolve optional shell context from an explicit household or active selection. Profile can also use a sole membership. `src/controllers/profile/dialogs.rs` handles flow and fragment variants. Preserve account-only use without a household. A navigation flag cannot grant platform, guardian or personal-history access.

## Dashboard and controls · 2

| GET path | Loader, authority and effects |
| --- | --- |
| `/households/{slug}/dashboard` | Start with full GET in `src/controllers/dashboard.rs` and `src/models/care/dashboard/page.rs`. Exercise default, all, selected and empty results. Check participation, source revisions, stock, avatar consent and permissions. Stale shared schedules can trigger locked refresh, pause changes, audit and API events. Preserve atomic rollback. The `x-medtracker-dashboard-fragment` header selects a separate panel path. Keep HEAD and dose submission separate. |
| `/households/{slug}/dashboard/dose-form` | `src/controllers/dashboard/dose_form.rs` renders a dialog with the existing tenant and source checks. Preserve stock choices, time zone, CSRF and reuse on form failure. Measure separately from the panel. |

## People, navigation and search · 9

| GET paths | Loader, authority and effects |
| --- | --- |
| `/households/{slug}/people`, `/households/{slug}/health` | First follow-up. `src/controllers/people/page.rs` uses the same paginated list, warnings, portrait records and create permission for two templates. Compare small and large rosters, suspended participants and withdrawn consent. |
| `/households/{slug}/people/{id}` | The detail loader adds `browser_treatments::person_cards`, source and stock visibility, carer access, warnings and managed-avatar authority. Preserve session-bound form tokens and the one-use care notice after successful rendering and commit. |
| `/households/{slug}/people/new`, `/households/{slug}/people/{id}/edit` | The same page module distinguishes create permission from management of a currently visible person. Keep locale errors and form binding. |
| `/profile/households/{slug}/navigation` | `src/controllers/profile.rs` returns private JSON with shortcuts, links, shell and CSRF. Measure this request on its own and as a dependency only where the browser issues it. |
| `/households/{slug}/search`, `/households/{slug}/search.json`, `/households/{slug}/search/labels.json` | `src/controllers/searches.rs` separates HTML, results JSON and localised labels JSON. `src/models/care/global_search.rs` filters commands and records by current rights, including adult report access. Compare empty and populated queries. Keep labels authenticated. |

## Inventory and stock · 21

| GET paths | Loader, authority and effects |
| --- | --- |
| `/households/{slug}/medications`, `/households/{slug}/medications/{id}` | `src/models/care/browser_query.rs` loads inventory or detail. Check location and category filters, move notices, scoped dose history, stock and person/source permissions. Preserve selected-dose validation. |
| `/households/{slug}/medications/new`, `/households/{slug}/medications/{id}/edit`, `/households/{slug}/medications/{id}/move` | `src/controllers/medications/management.rs` loads allowed forms, location choices and current stock snapshots. Retain version checks and optional locations. |
| `/households/{slug}/medications/stock-check`, `/households/{slug}/medications/{id}/stock/adjust`, `/households/{slug}/medications/{id}/order` | `src/controllers/medications/stock_check.rs`, `src/controllers/medications.rs` and `src/controllers/medication_orders.rs` load the permitted stock records and order or adjustment forms. Keep subsequent writes and replay protection independent. |
| `/households/{slug}/medications/{id}/doses/preview` | Tenant JSON preview checks stock, source, local time and ambiguous offsets. Preserve the no-store response without recording a dose. |
| `/households/{slug}/medications/finder`, `/households/{slug}/medication-finder`, `/households/{slug}/medications/lookup` | `src/controllers/medications/scanner.rs` provides two finder aliases and a JSON lookup. Preserve creation and adjustment rights. Isolate optional Open Food Facts work with a disposable stub. |
| `/households/{slug}/medications/workflow`, `/households/{slug}/add-medication` | `src/controllers/medications/workflow.rs` filters manageable people and can redirect to a treatment form based on account preferences and intent. Time the destination separately. |
| `/households/{slug}/locations`, `/households/{slug}/locations/new`, `/households/{slug}/locations/{id}`, `/households/{slug}/locations/{id}/edit` | `src/controllers/locations/page.rs` reads household locations and inventory. Creation and edit require management authority. A storage label grants no access. |
| `/households/{slug}/medications/{medication}/dosage_options`, `/households/{slug}/medications/{medication}/dosage_options/new`, `/households/{slug}/medications/{medication}/dosage_options/{id}/edit` | `src/controllers/dosage_options.rs` checks management, parent medication, child ownership and version. |

## Person care, treatments and reports · 35

| GET paths | Loader, authority and effects |
| --- | --- |
| `/households/{slug}/people/{id}/health`, `/households/{slug}/people/{id}/health_events` | `src/controllers/people/health_events.rs` shares the overview and event list handler. Preserve person scope, linked records, search, filters, disclosure and pagination. |
| `/households/{slug}/people/{id}/health_events/{event_id}` | Keep the ADR 0030 pilot as a control. `src/models/care/health_events/browser/read.rs` checks episode-specific disclosure, links, guardian rights and summary visibility. Preserve malformed filters, encoded slugs and HEAD fallbacks. |
| `/households/{slug}/people/{id}/health_events/new`, `/households/{slug}/people/{id}/health_events/{event_id}/edit`, `/households/{slug}/people/{id}/health_events/{event_id}/entries/{entry_id}/edit` | Event and entry forms require the correct subject, event and edit authority. Retain the offered choices and current revision. |
| `/households/{slug}/people/{id}/conditions`, `/households/{slug}/people/{id}/conditions/new`, `/households/{slug}/people/{id}/conditions/{condition_id}`, `/households/{slug}/people/{id}/conditions/{condition_id}/edit` | `src/controllers/people/conditions.rs` combines person and condition reads. Keep viewing, editing and linked-event visibility distinct. |
| `/households/{slug}/people/{id}/measurements`, `/households/{slug}/people/{id}/measurements/new`, `/households/{slug}/people/{id}/measurements/trend` | `src/controllers/people/measurements.rs` and its entry and trend modules check viewing and recording rights. Test hidden figures, confirmation, chart fragment, JSON state, stale stamp conflict and private cache headers. |
| `/households/{slug}/people/{id}/carer_relationships`, `/households/{slug}/people/{id}/carer_relationships/new` | Both use `src/models/care/person_carers.rs`. Recheck dependent status, capacity, delegation rights and eligible adults. |
| `/households/{slug}/people/{person}/dose-slots`, `/households/{slug}/people/{person}/treatments`, `/households/{slug}/people/{person}/treatments/{kind}/new`, `/households/{slug}/people/{person}/treatments/{kind}/{id}/edit`, `/households/{slug}/people/{person}/treatments/{kind}/{id}/doses` | Trace `src/models/care/browser_treatments.rs`, `src/controllers/treatments/page.rs` and `src/controllers/dose_occurrences/page.rs`. Retain slot revisions, schedule versus assignment binding, eligible stock, pauses and local dates. Schedule lifecycle reads can refresh shared projections. Verify stale and fresh paths separately. |
| `/households/{slug}/medicine-reviews`, `/households/{slug}/medicine-reviews/{id}/history` | `src/models/care/review_prompts.rs` checks adult status on both sides of the sync lock. Both GETs can refresh prompts. Preserve visibility, history, atomic effects and edit leases. |
| `/households/{slug}/reports`, `/households/{slug}/reports/measurements`, `/households/{slug}/reports/weekly/{week}`, `/weekly-recaps/{household_id}/{week}` | `src/controllers/reports.rs` and its measurements and weekly modules enforce report and person eligibility and the applicable personal or household dates. Both ordinary history and weekly recap call `src/models/care/reports.rs` where `ordinary_history` can refresh shared schedules. The recap link resolves a current membership before redirecting and stores a pending continuation when signed out. |
| `/households/{slug}/reports/gp-appointment`, `/households/{slug}/reports/gp-appointment/published/{person_id}/{id}` | `src/controllers/reports/appointments.rs` checks viewer and person authority. Preserve draft review session state, publication scope and the GET-only brief view audit. |
| `/households/{slug}/reports/follow-up/{person_id}`, `/households/{slug}/reports/follow-up/{person_id}/{surface}`, `/households/{slug}/reports/follow-up/{person_id}/shares/{task}`, `/households/{slug}/reports/shared-follow-up` | `src/controllers/reports/follow_up.rs` and its share module separate self-managed drafts, plan and print views, task sharing and recipient visibility. Test both surface values and unknown values. |
| `/households/{slug}/reports/follow-up/{person_id}/plan.pdf`, `/households/{slug}/reports/health-history`, `/households/{slug}/medicine-reviews/report` | Treat document generation separately from HTML. The review PDF requires an adult and can refresh prompts. Preserve revision or selection checks, final access checks, consent, audit commit, download headers and error responses. Check the static PDF route alongside the dynamic surface route. |

## Profile, account and household switching · 25

| GET paths | Loader, authority and effects |
| --- | --- |
| `/`, `/households/choose` | `src/controllers/home.rs` resolves the session's active household, switch request or available memberships. Check sign-in and dashboard redirects, invitation continuation, one-use notice and accounts with no household. Selection itself is a POST. |
| `/profile`, `/profile/households/{slug}/push` | `src/controllers/profile/account_profile.rs` combines account, optional tenant, notification and security data with a session-bound avatar form. Exercise the full page, `profile_flow` and `text/vnd.medtracker.profile-flow+html` dialog requests. `src/controllers/profile/push.rs` returns tenant-authorised JSON configuration. |
| `/profile/avatar`, `/households/{slug}/people/{id}/avatar` | `src/controllers/profile/account_profile/avatar.rs` and `src/controllers/profile/avatar.rs` serve private image bytes. Close the account or tenant transaction for storage and decode. Reopen and recheck identity, access and the attachment key before release. |
| `/profile/history`, `/profile/care-history/{person_id}`, `/profile/schedules` | `src/controllers/profile/account_profile/history.rs` and `person_schedules.rs` use account transactions. Distinguish self taken doses, self or eligible guardian care history and own plans. Preserve read audits, refusal handling and access without household membership. |
| `/profile/care-history/{person_id}/referrals`, `/profile/care-history/{person_id}/referrals/{id}` | `src/controllers/profile/account_profile/history/referrals.rs` scopes each referral to the authorised subject and viewer. Include the viewer check and its empty success response, audit and final authorisation. |
| `/profile/care-history/{person_id}/timeline`, `/profile/care-history/{person_id}/timeline/source/{kind}/{id}`, `/profile/care-history/{person_id}/timeline/authority` | `src/controllers/profile/account_profile/history/timeline.rs` checks viewer, source, dates and subject again after audit work. Test current and stale state headers with 204 and 409 responses. |
| `/profile/care-history/{person_id}/measurements`, `/profile/care-history/{person_id}/measurements/export` | `src/controllers/profile/account_profile/history/measurements.rs` handles HTML, JSON and JSON download. Keep subject and note disclosure, audit, attachment and no-store behaviour. |
| `/account/security`, `/account/security/keys`, `/account/security/email`, `/account/security/email/pending`, `/account/security/password`, `/account/security/passkey`, `/account/security/totp`, `/account/security/provider/link` | Keep native Better Auth checks in `src/controllers/identity_onboarding.rs` and its modules. Test redirects, profile flow, eligible key households, provider availability and session states. These routes have no generic tenant coordinator requirement. |
| `/account/security/provider/confirm` | Exclude from ordinary read optimisation. `src/controllers/identity_onboarding/oidc.rs` can complete an operation and return cookies or a one-time secret. Use isolated protocol tests and never capture the response in benchmarks. |

## Guardians, sharing and administration · 25

| GET paths | Loader, authority and effects |
| --- | --- |
| `/profile/guardian-declarations`, `/profile/care-sharing`, `/households/{slug}/admin/shared-plans` | `src/controllers/guardian_declarations.rs` uses the caller's declaration transaction. `src/controllers/care_sharing.rs` separates account sharing and a one-use withdrawal notice from manager-only household binding choices. Preserve withdrawal, approver eligibility and live plan scope. |
| `/households/{slug}/admin`, `/households/{slug}/admin/users`, `/households/{slug}/admin/memberships/{id}`, `/households/{slug}/admin/users/{id}/edit`, `/households/{slug}/admin/memberships/{id}/edit` | `src/controllers/administration/page.rs` checks household administration. Measure cross-household cards and optional platform status separately. Keep member history, role limits, invitation panel, identifier semantics and clearing the bulk review after a successful users page. |
| `/households/{slug}/admin/audit_logs`, `/households/{slug}/admin/audit_logs/{id}` | `src/controllers/administration/audit_logs.rs` requires household authority. Verify tenant scope, cursor and date filters, redaction and detail access. |
| `/households/{slug}/admin/carer_relationships`, `/households/{slug}/admin/carer_relationships/new`, `/households/{slug}/admin/carer_relationships/recover`, `/households/{slug}/admin/carer_relationships/recover/{id}` | Administration screens must preserve eligibility, current declaration status, global guardian checks and recovery snapshots. Management alone grants no guardian history rights. |
| `/households/{slug}/admin/users/invitations`, `/invitations/accept` | `src/controllers/invitations.rs` loads manager-filtered invitations. `src/controllers/invitations/acceptance.rs` previews an opaque token for signed-in and anonymous callers and stores a continuation. Isolate from acceptance, audit and mail writes. |
| `/administration`, `/administration/users`, `/administration/users/invite-owner`, `/administration/settings`, `/administration/owner-recovery` | `src/controllers/platform.rs` and its submodules use platform authority. Exercise standalone use, household cards and service status. Keep account and recovery checks separate from household management. |
| `/administration/support`, `/administration/support/{id}` | `src/models/platform/support.rs` locks the support session for detail and checks the assigned administrator, current approval, activation, expiry and open household. Preserve expiry handling and narrowly scoped disclosure. |
| `/administration/nhs-dmd`, `/administration/nhs-dmd/progress` | `src/controllers/nhs_dmd.rs` checks active platform administration on every request. Measure the full page separately from each HTML progress fragment. No import is required. |

## Authentication and protocol exclusions · 19

These paths still need compatibility coverage if shared middleware changes. Keep them out of ordinary signed-in page measurements.

| GET paths | Reason |
| --- | --- |
| `/login`, `/create-account`, `/reset-password`, `/reset-password/confirm`, `/verify-account-confirm`, `/verify-account-resend` | Public or mixed identity flows with notices, verification, profile variants and signed-in redirects. |
| `/auth/passkey/setup`, `/auth/passkey/complete`, `/auth/totp`, `/auth/oidc/register`, `/auth/oidc/callback` | Enrolment, challenges and provider callbacks. The configured provider callback path replaces the default. Count it once. Preserve continuations, identity transitions and cookies. |
| `/authorize` | `src/controllers/oauth_server/consent.rs` validates the OAuth request, persists pending and displayed consent with a nonce, and may redirect to sign-in or household choice. |
| `/multifactor-manage`, `/webauthn-setup`, `/webauthn-remove`, `/webauthn-login/options`, `/webauthn-auth`, `/otp-auth`, `/recovery-auth` | `src/controllers/auth.rs` returns 410 for retired routes. |

## Reconcile coverage before closing the change

1. At the delivery revision follow each browser-wrapped route group in `App::routes` to its registrations, including `src/controllers.rs`, the consent re-export, generic handlers, chained methods and configured callback. Join each prefix to its path and normalise a group root to the prefix. Compare the resulting set against the GET paths in these tables in both directions. Explain additions, removals and aliases. The initial counts sum to 136.
2. Exclude non-browser API, MCP, native authentication endpoints, discovery, health, assets and service workers. Keep HEAD, non-GET methods and form-error rendering in compatibility tests. Do not count them as separate GET paths.
3. For each path and material response variant record its owner, disposition, authority tests, query budget, measurements and PR or a justified exemption. Verify actual browser requests against the source list, including background requests and redirects. Recheck every caller when changing a shared loader.
4. Use the same disposable fixtures and runtime configuration on pinned revisions. Separate full navigation to signed-in content readiness from fragment completion, redirects, storage and downloads. Record sample count, p50 and p95, database calls and time, host load, larger fixtures and concurrency. Keep an unchanged control. Repeat noisy comparisons and retain live checks even if a target is missed.
