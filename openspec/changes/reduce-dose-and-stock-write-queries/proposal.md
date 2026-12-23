# Proposal

## Why

After the [signed-in browser work](https://github.com/damacus/med-tracker/pull/3507), the maintainer requested the same callback accounting for dose recording and manual stock adjustment. Existing GET budgets omit the command itself.

## What Changes

- Compare dashboard and medication dose submissions and stock adjustment against `6a5603e90` with disposable fixtures.
- Remove unnecessary reads and repeated session work only where write-time decisions, lock ordering and atomicity remain intact.
- Establish regression budgets for the write and distinguish any subsequent rendering.

## Capabilities

### New Capabilities

- `browser-medication-write-demand` covers measured demand for authenticated dose and stock commands.

### Modified Capabilities

None.

## Impact

Browser entry points, care models, restricted acceptance tests and documentation. No changes to public APIs, clinical rules, schemas, background jobs or the deferred capacity benchmark.
