# ADR 0030: Coordinate the signed-in episode read

- Status
  Accepted for episode detail, 2026-12-22

## Context

The episode GET performs independent shell and clinical tenant setups. Earlier optimisations brought the ten-update fixture to 78 instrumented operations. A read coordinator might eliminate repeated setup without caching a grant.

## Decision

Use one actor lookup, a separate platform policy decision and one freshly authenticated tenant phase for both clinical and shell data. Release the actor connection before acquiring the tenant connection. Recheck authority after waits and before disclosure. Hold the session and any guardian declaration locks through rendering and commit before returning the response.

The model returns clinical data and presentation together only after checking current membership, subject participation, guardian eligibility and consent. The controller renders that result. HEAD, malformed filters, profile flows and encoded household slugs keep their existing extraction paths. Other pages require separate evidence before adopting this design.

## Alternatives

- One transaction across the entire page extends the session lock through account and platform work and removes a tested revocation opportunity.
- A separate platform read after tenant release can block after the last clinical check. Keep it before tenant acquisition and check for drift.
- A materialised projection risks stale clinical state and consent. Start with typed SeaORM projections under existing RLS. A schema change needs evidence that query composition cannot express the required operation.
- Deferred form loading would change the journey and could move database work to extra requests.

## Consequences

The isolated pilot met all three targets on the ten-update fixture. Instrumented calls fell from 78 to 22, median database time from 28.95 to 11.04 ms and median signed-in readiness from 86.4 to 65.0 ms. The PostgreSQL command count fell from 119 to 46. The separate dashboard control retained 105 calls.

The additional model code makes the order of live checks explicit. Linked clinical records, guardian checks and optional summaries can cost more. Keep the request budgets and the tests that change authority during reads. Revert the application change and its budgets together if a regression emerges. No data migration is involved.
