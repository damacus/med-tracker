# Proposal

## Why

[PR #3479](https://github.com/damacus/med-tracker/pull/3479) reduced signed-in search to 23 HTML and 22 JSON database callbacks on the [recorded fixtures](../coordinate-authenticated-page-reads/search.md). Each search can still transfer every household person and location and sort every matching treatment in Rust. Some sources discard candidates before scoring, so a strong match can also miss the first twelve.

This follows a maintainer request. No originating issue was supplied.

## What Changes

- Compare the existing search, PostgreSQL queries against live tables and a dedicated PostgreSQL table of searchable candidates on identical synthetic households.
- Require the same visible results, ordering, links and live access checks. Report missed matches separately for a product decision.
- Choose a design using work per search, capacity, write costs and recovery evidence. Try live tables first. Keep the current path if neither alternative earns adoption.

This proposal authorizes planning only. Implementation and rollout require separate decisions. Exclude external search services, new searchable content, fuzzy matching, personal history, clinical notes, catalogue search and changes to permissions or client contracts.

## Capabilities

### New Capabilities

- `household-search` defines visible search results, freshness, access checks and evidence required to replace the current implementation.

### Modified Capabilities

None.

## Impact

Future work may affect browser search, care models, PostgreSQL indexes and, for a projection, every source writer and schema upgrade. Keep the shared authenticated page checks and existing search failure recovery. This plan changes no runtime code or stored data.
