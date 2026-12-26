# Design

## Context

At 2bbf45fec, load_sources in src/models/care/dashboard.rs includes non-retired rows or any row with a person schedule ID. In person_schedules/projection.rs, dashboard_schedules excludes ended executions from reconciliation, checks revisions, approvals and pauses for remaining links, refreshes stale rows in sorted order and only then drops retired rows. A retired local copy alone cannot establish the state of the shared plan.

## Goals / Non-Goals

Measure server work for GET /households/{slug}/dashboard through full body consumption. Hold actor, household, selected people, visible schedules, dose history, zone, locale and time window constant. Exclude redirects, browser rendering, other routes and load testing.

## Decisions

1. Use the existing dashboard_read full-boot harness, a signed-in household member with access and disposable PostgreSQL. Populate 0, 10 and 100 retired linked schedules through supported lifecycle states. Verify counts and linkage outside timed requests. Separate ended executions from links still eligible for reconciliation. Use unlinked retirement as a control.
2. Compare steady reads with first and repeat reads of equivalent fixtures after a shared revision. Recreate the stale state for each first read. Verify which transitions are reachable before constructing them. Never time setup or warm away the effect.
3. Pin revisions and use matching native profiles, probes and data. Warm the process separately, collect at least 20 observations per measured condition and revision, and reverse batch order where practical. Report sample size, p50 and p95 elapsed ms, DB callbacks and failures, DB time, schedule rows returned to Rust before filtering, allocations and cumulative requested bytes. Record load, absolute and percentage changes and noise. Rows returned do not measure PostgreSQL rows scanned. Keep sensitive values and timing assertions out of CI.
4. If growth is confirmed, first consider excluding only rows proved irrelevant in the tenant-scoped SeaORM query. Reject a blanket retired filter unless current state and access semantics are proved equivalent. Retain the existing 25-call budget for its current cases. Compare shared workloads separately and explain all extra checks.
5. Gate adoption on equivalent visible cards, actions and dose state plus unchanged rejection, reconciliation and lock behaviour. If no improvement is justified, retain the baseline and document why the candidate was rejected or omitted.

## Risks / Trade-offs

A first read may write projection state. Treat it separately from repeat reads. Check revoked sharing, concurrent changes, expired sessions, selected-person permissions and tenant isolation. Do not reorder locks, omit post-wait checks, alter audit or sync behaviour, or bypass RLS. Roll back a loader change by reverting the patch without changing stored schedules.
