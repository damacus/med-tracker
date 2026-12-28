# Connected health services

These integration requirements are under development. No live installation or household is authorised by this document.

## A family with a shared scale

Each adult signs in to MedTracker and chooses their own Withings profile.
The scale can be shared. The connection and the resulting history belong to
one person. Repeat the flow for the other adult.

```mermaid
flowchart TD
    A["Adult signs in"] --> B["Choose data and start date"]
    B --> C["Authorise one profile"]
    C --> D["Confirm profile number"]
    D --> F["Private connection"]
    F -->|New or earlier readings| H["Personal history"]
```

Children can have a MedTracker record without a login. Their guardian
cannot use this flow for them. Record their readings manually until a
separate child grant and guardian authority can both be verified.

## Provider checks before enabling Withings

The [API terms](https://static.withings.com/content/api/terms-of-use/index.html) restrict eligibility to a legal entity or professional activity. Confirm that the operator qualifies and has permission for the intended service. Register separate applications for development and production. Keep registration credentials on the server. Record the approved use and actual user limit. The [plan page](https://developer.withings.com/developer-guide/v3/withings-solutions/withings-api-plans/) advertises 100 users while section 5 of the terms defaults to ten before approval. Use the lower limit until confirmed. Check individual Withings+ entitlements for newer accounts.

Each adult grants access separately. Withings supports [child profiles](https://support.withings.com/hc/en-us/articles/27000326231697-Account-Managing-User-Profiles). Public OAuth has not been proved to issue separate child grants. Never link a parent's personal readings to a child. Confirm the provider's age limits independently of MedTracker guardianship. Leave child access disabled until verified.

Confirm permission for guardian disclosure, retention, individual exports and handling deletion requests. Review sections 7–11 of the terms. Exclude geolocation and AI processing. Protect credentials and imported data with encryption, access controls and access logging. Plan incident notification within the provider's 24-hour deadline. Test erasure after backup recovery.

## Development

Both settings that enable a connection default to false. For a disposable local
installation, set these variables in the Fish session that starts the server
and its background worker. Use the same key in both processes. Change the port
to match the server and sign in using that exact origin.

```fish
set -gx MEDTRACKER_WITHINGS_SIMULATOR true
set -gx MEDTRACKER_WITHINGS_KEY (openssl rand -hex 32)
set -gx MEDTRACKER_WITHINGS_REDIRECT_URI http://127.0.0.1:5150/profile/connected-services/withings/callback
```

The simulator uses fixed fictional client credentials. Production rejects
simulator mode. Persist the encryption key in the installation's secret store
for any database that will be reused. Losing the key makes retained history
unreadable. Keep it separate from browser and export keys.

An approved external installation would need `MEDTRACKER_WITHINGS_CLIENT_ID`,
`MEDTRACKER_WITHINGS_CLIENT_SECRET`, the exact registered HTTPS redirect URI
and `MEDTRACKER_WITHINGS_ENABLED=true`. Leave this switch off until the provider
checks, deletion handling and release checks have passed. Suppress request
query strings on the callback paths in proxy and application access logs.

Run the simulator from the source root with `rtk task withings:dev`. It listens on
`127.0.0.1:8788` by default. In a second terminal run the following.

```fish
rtk task withings:seed
rtk task withings:measure FAMILY=weight VALUE=81000 USERID=900001
rtk task withings:scenario SCENARIO=correction
rtk task withings:test
```

The value for weight is in grams. The first synthetic day is 1 January 2026.
Use a separate numeric user ID from 900001 upwards for each fictional profile.
The simulator accepts `sim_user` on the authorisation URL to select that profile
and `sim_deny=1` to decline access. The default user is 900001.
Other scenarios include `duplicate`, `failure`, `rate-limit`, `pagination` and
`expired-token`. The `update`, `unlink` and `delete` scenarios send
[account notifications](https://developer.withings.com/developer-guide/v3/integration-guide/public-health-data-api/data-api/notifications/notification-content/).
Unlinking withdraws the grant. Deleting a synthetic account also removes its
readings. Restarting the simulator clears the in-memory state.

Open **My profile → Connected services** as the first adult. Select the
categories and a start date on or before the first fixture. Confirm the
profile number and check the readings. Repeat in another browser as the
second adult with a different synthetic profile. Reusing the first number
must fail without revealing its owner. Disconnect to stop new imports while
retaining history. Use **Remove Withings data** to erase local imports. Check
that the second adult and both adults' manual records remain unchanged.

Use fictional data. The [OAuth demo](https://developer.withings.com/developer-guide/v3/integration-guide/public-health-data-api/get-access/oauth-authorization-url/) uses mode=demo. The [stage service](https://developer.withings.com/developer-guide/v3/maintain-your-integration/test-upcoming-changes/) previews API changes. Neither proves child-profile selection, isolation or control over incoming events. Never put live tokens in fixtures.

| Family | Request | Access and processing |
| --- | --- | --- |
| Weight, body composition, vitals and other spot readings | measure getmeas | user.metrics, category 1, group identity and exact decimal exponent |
| Daily activity, intraday activity and workouts | v2/measure | user.activity, daily dates or session identity, at most 24 hours for intraday |
| Sleep summaries and stages | v2/sleep | user.activity, at most 24 hours for detail |
| Heart and stethoscope recordings | list and get | user.metrics and explicit entitlement, protected signal content |
| Provider lifecycle | notification category 46 | user.info, distinguish update, unlink and delete |

Verify the [API reference](https://developer.withings.com/api-reference/) against the registered plan, device and region. Scores and contract-only fields cannot be presumed available. Avoid unnecessary profile scopes. Do not silently treat goals as measured observations.

## Reliable operation

Match the registered redirect URI exactly. Validate one-time state and exchange the code within 30 seconds. Save the replacement [refresh token](https://developer.withings.com/developer-guide/v3/integration-guide/public-health-data-api/get-access/access-and-refresh-tokens-no-recover/) before using the new access token. Keep credentials, callback query strings and health payloads out of traces.

A public [webhook](https://developer.withings.com/developer-guide/v3/integration-guide/public-health-data-api/data-api/notifications/notification-overview/) needs a reachable HTTPS host and a successful HEAD check. Authenticate the callback and enqueue only an opaque reference. A callback is a hint to fetch authoritative data. For gaps, resume from the [last committed modification time](https://developer.withings.com/developer-guide/v3/tutorials/how-to-compute-lastupdate/) with overlap. Respect the application-wide quota of 120 requests per minute unless the agreement specifies otherwise. Distinguish missing permission, subscription lapse, transient failure and an empty page.

## Adding another provider

Implement only supported capabilities. Map provider documents into the shared typed records, supply stable source identity and declare units, time semantics and privacy restrictions. Add synthetic contract tests for overlap, revision, cancellation, access loss and sparse data. Confirm downstream exclusions and paged access. The [Oura proposal](../../openspec/changes/add-oura-connector/proposal.md) is a future design reference.
