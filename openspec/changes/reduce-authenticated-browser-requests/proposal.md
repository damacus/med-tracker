# Proposal

## Why

The [authenticated page sweep](https://github.com/damacus/med-tracker/pull/3505) budgets individual GETs. The browser can still load private photos, refetch a chart it already has and read push configuration behind a hidden tab. The follow-up comes from the maintainer's request after that review.

## What Changes

- Reduce database calls for uploaded portraits while preserving current access before and after object retrieval.
- Avoid duplicate weight trend work when the initial page already provides a chart.
- Read push status when the notification controls are needed.
- Account for the initial document and follow-up requests on each journey. Keep broader capacity and latency testing, unrelated writes and search out of scope.

## Capabilities

### New Capabilities

- `authenticated-browser-requests` covers database demand across a signed-in document and its dependent requests.

### Modified Capabilities

None.

## Impact

Browser controllers, templates, scripts and restricted acceptance tests. Preserve clinical decisions, API contracts, audit semantics, fallback rendering and accessibility. No schema changes or new services.
