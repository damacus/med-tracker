# API contract conventions

The OpenAPI v1 contract is defined in [openapi.v1.yaml](openapi.v1.yaml).

The [portable data format](portable-data.md) defines record fields used by
mobile snapshots, sync, export, and import.

The [API versioning policy](versioning.md) defines compatible changes,
deprecation, stable generated names, and generated-client ownership.

## Rust response construction

Use serialisable response structs for fixed API fields through the HTTP
boundary. Preserve the OpenAPI field types, nullability, envelopes and headers.

ETags retain their existing JSON encoding. Idempotency storage retains the
original wire body for replay after current access checks. Versioned portable
documents, stored audit and review snapshots, and user-defined schedule
configuration retain their JSON formats. The OAuth library supplies its token
and protocol error bodies.

## Mobile authentication

Phones start at a user-selected instance URL and load
`/.well-known/oauth-authorization-server` plus `/api/v1/capabilities`.
Registered public client settings are in `authentication.mobile_oauth`.
Use the platform browser for OAuth authorization code login with S256 PKCE.
The application handles local sign-in, configured MFA and delegated OIDC
providers. Redeem and refresh through the discovered token endpoint.

The resulting credential identifies the account. `/auth/households` lists its
currently authorised households. Household selection is navigation and does not
exchange the token. `/auth/sessions` lists devices; deleting one session revokes
that device. Requests under `/households/{household_id}` check current membership
and person permissions. Restricted integration credentials retain their limits.

The old `/auth/login`, `/auth/oidc_exchange`, `/auth/select_household` and
`/auth/refresh` endpoints are removed. There are no active mobile clients to
migrate. API/MCP integrations use app tokens with a configurable maximum age;
see [authentication lifetimes](../two-factor-authentication.md).

## Current profile

`GET` and `PATCH /households/{household_id}/profile` read and update the
membership person linked to the signed-in account. The existing `/me` response
retains its identity contract. Profile identifiers are strings.

Submit a `profile` object with `date_of_birth`, `time_zone`, `gravatar_enabled`
or `mobile_shortcuts`. Person and account changes save in one transaction.
Unknown fields, including email and roles, are rejected. These operations are
online only. Current person permissions are checked before cached retries.

Age and person-type validation in the people and profile APIs uses the current
date in the application timezone (`TZ`, default `UTC`). The authenticated
account's timezone does not affect this reference date. A request that changes
both DOB and account timezone uses the same application date, and validation
failure rolls back both changes. This preserves the Rails API reference date.

Loco stores the application timezone in new accounts during password and passkey
signup. Account holders can change that preference later through their profile.
Existing accounts are not backfilled; an absent preference retains the existing
application-timezone fallback.

`PUT /households/{household_id}/profile/avatar` accepts a multipart `avatar`
file: PNG, JPEG or WebP, up to 5 MiB. `GET` on that path streams the image after
checking current person access; `DELETE` removes the attachment. No public or
presigned URL is returned. Invalid uploads and storage failures retain the
existing image. Avatar requests run online and do not cache multipart responses
under `Idempotency-Key`.

## Invitation acceptance

`POST /invitations/accept` accepts a `token` for the verified account behind a
user session, including a first-party mobile OAuth grant. Household app tokens and restricted integration OAuth grants cannot use
this account-level operation. The invitation email must match the account.

Acceptance creates the target-household person, membership and intended grants
in one transaction using the web signup grant workflow. Expired, revoked or
mismatched invitations and existing membership conflicts return the same
`invitation_unavailable` error. A retry returns the current active membership
without recreating revoked grants. The API does not issue a new credential;
reload `/auth/households` and use the same mobile account token for the new household.

`POST /households/{household_id}/admin/invitations/{id}/resend` requires current
administrator authority and a valid user session. It rotates the token and
queues the existing invitation email. Cached retries recheck authority and
session validity without sending duplicate mail. The response reports `queued`; it does
not expose the replacement token. If queueing fails, the old token remains valid.

## Queued care records

Capabilities expose `sync.operations`, the supported resource/action pairs, and
`sync.online_only_resources`. Unsupported pairs return
`sync_operation_unsupported` before any writes. Profile, avatar, invitation,
membership, access, location-person membership and report operations stay online.

Successful cached batch responses recheck current authority for every result.
Retired assignments retain their normal person-policy checks. Deleted health
events use the person reference in their tombstone; older tombstones without that
reference cannot authorise replay. Revoked access never returns the saved result.

Sync batches support person create/update, health-event create/update/delete,
location create/update/delete and medication-review update. Mutable operations
require `if_match` with the latest ETag. Person creation uses the online grant
workflow; location deletion preserves administration history; review updates
preserve evidence and record the existing audit event. A failed operation rolls
back the entire batch, including grants, audit records and change-feed entries.

Care results include a string `record_id`. People, health events and locations
also return `record_portable_id`. Review snapshots use their server ID because
they do not have portable IDs. Reuse an `Idempotency-Key` to recover a lost batch
response without repeating creation.

Creating a person changes access grants and can invalidate the current session's
permission version. Re-authenticate before replay when the server returns 401;
the same account can recover the saved batch response with the original key.

## Queued inventory

Medication batches accept `create`, `update`, guarded `delete`,
`adjust_inventory`, `mark_as_ordered`, `mark_as_received` and `remove_stock`.
Dosage options use `medication_dosage_option` with `create` or `update`.
These writes use the same permitted fields and stock/order services as online
requests. Related records must belong to the current household.

Updates, deletes, stock counts, orders and receipts require `if_match`.
`remove_stock` instead requires a unique `submission_id` with the same decimal
quantity, reason and optional dosage ID used by the online removal endpoint.
Reusing that submission cannot subtract stock twice. Removal changes inventory
and records a stock-removal event; it does not record a clinical dose.

## Queued assignment actions

Schedules and direct assignments support `pause` and `resume` in addition to
create/update and retirement through `delete`. Direct assignments also support
`reorder` with `direction: up` or `direction: down`. These actions require the
current `if_match` ETag and management access. Retired sources cannot resume.

A pause accepts a reason and note and records its period at server replay time;
resume closes that period through the existing workflow. Reuse the same batch
key after losing a response to avoid repeating pause or reorder actions.

## Canonical addressing

The document's first server URL is `/api/v1`. Path keys are relative to that
server and must begin with `/` without repeating `/api/v1`. The
`/households/{household_id}/people` path resolves to
`/api/v1/households/{household_id}/people`.

## Operation IDs

Every HTTP operation must declare a unique, stable lower-camel-case
`operationId`. Use an action-aware verb: `list` for collection reads, `get`
for singular reads, `create`, `update`, `replace`, or `delete` for CRUD, and a
precise verb such as `pause`, `resume`, `adjust`, `test`, or `dryRun` for a
custom action. PATCH and PUT operations on the same resource need distinct
IDs.

## Tags

Every operation has exactly two tags: one audience tag and one resource tag.
The audience tag is one of `Public`, `Account`, `Household`, or `Household
administration`; the resource tag identifies the narrowest responsible API
domain. Define each used tag once in the top-level `tags` array with a concise
description, and do not define tags that no operation uses.

## Medication pause periods

Discover `medication_pause_periods.supported` in `/api/v1/capabilities` before using this feature. The capability lists the five public reasons. If it is absent, clients must report that the server does not support recording pause context.

- `GET /api/v1/households/:household_id/medication_pause_periods` lists visible current and completed periods newest first with normal `page` and `per_page` pagination. Supply `source_type` and portable `source_id` together for one source's history. Authorised history remains visible after retirement; retired sources cannot be paused or resumed.
- `POST` to the same path accepts `{ "medication_pause_period": { "source_type": "schedule", "source_id": "portable UUID", "reason": "out_of_supply", "note": "Delivery tomorrow" } }`. The other source type is `person_medication`. The reason is required; the note is optional.
- `POST /api/v1/households/:household_id/medication_pause_periods/:portable_id/resume` accepts no attributes. It closes only the addressed period. A retry for an older completed period cannot close a newer pause.

Writes require manage access to the source person. Start and end times are server acceptance times. Clients cannot backdate or edit periods. Both writes support `Idempotency-Key`; resume also supports `If-Match`. Responses contain the portable period and source IDs, retained reason and note, start/end timestamps, actor membership IDs and display names, and the legacy-context flag. Unknown legacy start times and actors remain null.

Schedule and direct-assignment reads add `current_pause_period` when pause context is loaded. It is null when there is no open pause. Historical reasons and notes are available through the history endpoint.

The existing schedule and direct-assignment pause/resume operations are deprecated in favour of these operations. They remain compatible for at least two minor releases and 90 days after the first released replacement, as required by [the versioning policy](versioning.md). Old pause requests still accept an empty body and record `reason_not_recorded`. This is an unreleased deprecation notice; release notes must name the first released replacement and earliest removal date before the notice period begins.
## Stock removal

Inventory managers can create and list stock removals at
`/households/{household_id}/medications/{medication_id}/stock_removals`.
The medication path accepts its numeric or portable identity.

Send `stock_removal` with a positive decimal-string `quantity`, a supported
`reason` and a stable UUID `submission_id`. Optional fields are `note` and
`dosage_id`, the numeric string for a tracked dosage stock source. The API
uses the same stock validation, locking and audit transaction as the web.
It does not create a medication take.

Retry the same submission ID with the same facts to retrieve the original
removal without another stock decrement. Changed facts are rejected.
Permission is checked again before replaying an idempotency-cached response.

History is newest first. Use `page` and `per_page` (maximum 100); the response
includes pagination metadata, saved quantities, reason, note, time and the
actor membership ID when retained. Read access requires the same inventory
management permission as recording a removal.

## Location management

Household managers can create locations and edit or delete them using the
location's current `ETag` in `If-Match`. A missing version returns 428; a
stale version returns 409. Deletion retains both actual administrations and
saved dose decisions. Numeric and portable location identities are accepted.

Locations label medication inventory. People responses return empty
`location_ids` and `location_portable_ids` arrays for compatibility. The
person-location membership write routes have been retired.

## Care management authority

Active household members can view and record care for participating people.
Managing a person's care requires canonical self authority or a current eligible
guardian declaration. Household roles and historical person-access grants do not
permit editing another person's care. Capability `manage_ids` and treatment
`can_manage` flags reflect this rule; writes recheck it. Creating a dependent
requires household owner or administrator authority and the existing explicit
initial guardian declaration.

## Medicine reviews

The review queue is available at
`/households/{household_id}/medication_review_prompts`. Use `review_status`,
`priority` and `show_hidden` with the same meanings as the web queue, plus
`page` and `per_page` for bounded reads. Each prompt includes its immutable
evidence snapshot and ETag. Responses use `Cache-Control: no-store`.

Read an individual prompt or update it below that collection using its
returned ID. Updates require the current ETag in `If-Match` and manage
access to the prompt's person. Practitioner review statuses require a name,
role and review date. Evidence fields cannot be changed through this API.
The review and its audit event commit together; diagnostics filter private
practitioner details and notes. Current access is checked before cached replay.

## Episode care actions

On a dated `care_contact`, submit `care_action` with the selected code and
catalogue. For example, an English self-care selection on the default
deployment uses `{"code":"self_care","catalogue":"neutral.en.v1"}`.
The server supplies the display text. The optional `action_taken` field keeps
the recorder's own words.

The default catalogue covers self-care, pharmacy advice, GP contact, urgent
care and hospital care. Set `MEDTRACKER_CARE_JURISDICTION=uk` to add NHS 111
and A&E. The catalogue identifier combines the jurisdiction, the displayed
language (`en`, `cy`, `ga`, `es` or `pt`) and `v1`. A change in language or
deployment leaves earlier selections intact. On correction, omit the field
to preserve the original selection or submit `null` to clear it.

For episode reads set `include_entries=true`, `include_details=true` and
`include_care_actions=true`. Sync snapshots need the latter two options.
Each selected action returns `jurisdiction`, `code` and `display`. Older
entries have no inferred action.

Request encrypted portable export version 5 for current care actions and
the records included in version 4. Earlier formats omit the selection.
Restoring an older entry leaves an existing selection intact. Version 5
can explicitly clear it with `null`. The export excludes removed entries
and earlier revisions.

## Protected reports

Read typed JSON snapshots at
`/households/{household_id}/reports/health_history` and
`/households/{household_id}/reports/medication_reviews`. Append `.pdf` for
the corresponding binary download operation. Separate operation IDs keep
PDF bytes out of generated clients' JSON response decoders.

Both reports require one `person_id` (numeric or portable), use `no-store`,
and audit successful JSON and PDF downloads. Health history requires manage
access and accepts ISO `start_date` and `end_date` values. Their maximum
difference is 366 days, matching the web GP report. Set
`include_medication_takes=1` to include actual administrations.

Medicine review reports require view access to the selected person and the
existing adult review permission. They show the current visible queue, with
an optional exact `status` filter. They do not accept date filters.
Both formats share the web report queries and PDF renderers. Rendering or
download-audit failures return a stable `report_unavailable` response.
