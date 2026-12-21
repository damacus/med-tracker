# Proposal

## Why

A signed-in user opening an episode with ten updates triggered 172 database operations even after [PR #3464](https://github.com/damacus/med-tracker/pull/3464) eliminated the per-entry reads. A standalone navigation request took 79. The [earlier dashboard and profile budget issue](https://github.com/damacus/med-tracker/issues/1475) is closed. This proposal follows the user's request to establish safe performance targets for the current Rust application. Its concurrent capacity is unknown.

## What Changes

- Measure whole requests and attribute repeated work to the components responsible. Preserve the distinction between the page, its fragments and separate navigation requests.
- Reduce redundant work in the shared layout, session and household setup, and individual page projections. Demonstrate unchanged access decisions under concurrent changes.
- Guard achieved budgets in CI and measure latency, errors and connection pressure under a reproducible workload.

## Capabilities

### New Capabilities

- `authenticated-page-performance` covers per-request database work, access-preserving optimisation and capacity verification.

### Modified Capabilities

None. Existing observability and access requirements continue to apply.

## Impact

The first slice adds diagnostic and acceptance coverage. Later slices may change Rust/Loco browser extractors, typed SeaORM projections and query composition. Each slice needs its own before/after evidence and independent review.

### Non-goals

No changes to public API or MCP contracts, clinical decisions, tenant policies, permissions, mutation semantics, database schema or production configuration. No production traffic, cross-request authorisation caches or claims about production capacity.
