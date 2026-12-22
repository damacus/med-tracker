## Why

The signed-in ten-update episode page still records 118 database calls after #3467. Two household setups cost 38 calls before either the shell or detail reads its content. The earlier reduce-authenticated-page-database-work change establishes accounting and safety requirements. This proposal defines the episode GET architecture needed to pursue 20–25 calls.

## What Changes

- Give this GET a typed read path for identity, shell and clinical projections.
- Measure each reduction against the whole request and a matched signed-in browser control.
- Require security review before changing any authorisation or lock boundary. Keep the safest measured ceiling if 25 cannot be reached.

## Capabilities

### New Capabilities

- `episode-read-context` governs request-local display data, live authority and the measured cost of signed-in episode detail.

### Modified Capabilities

None.

## Impact

Browser identity, household access, shell and episode rendering, and restricted integration tests. No schema, API, write, session storage or deployment changes.
