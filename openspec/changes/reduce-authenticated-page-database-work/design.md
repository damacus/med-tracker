# Design

## Context

[PR #3464](https://github.com/damacus/med-tracker/pull/3464) contains the nine matched measurements and method. Its timings cover a local HTTP response through body receipt. Server percentiles under concurrent load require a separate experiment. The [runtime comparison](../../../docs/development/runtime-benchmark-2026-10-23.md) describes a different workload.

## Goals / Non-Goals

Aim for roughly 60–75% fewer operations in the first pass and about 20 on typical pages over time. Use the per-page budgets below and [acceptance scenarios](specs/authenticated-page-performance/spec.md) to determine progress. Protect correctness first. A missed performance objective is actionable evidence. It never authorises weaker access checks.

Scope covers signed-in browser reads. A separate review is needed for any future change to writes, public interfaces or deployment.

## Decisions

### Page budgets

| Scenario | Historical calls | First milestone | Target |
| --- | ---: | ---: | ---: |
| Navigation endpoint | 79 | 20 | 8 |
| Dashboard without dose sources | 98 | 25 | 10 |
| Populated dashboard | 106 | 35 | 20 |
| People | 152 | 40 | 20 |
| Person detail | 173 | 45 | 25 |
| Medications | 121 | 35 | 20 |
| Episode with ten updates | 172 | 45 | 25 |
| Profile with implicit household | 206 | 50 | 25 |

Historical values for people, person detail and medications predate PR #3464. Other rows were measured on its branch. Measure all rows again on the selected base. Track explicit profile separately as a control.

### Measure before changing production logic

Start with full App::boot acceptance and real restricted database roles. Use the existing request scope in `src/request_trace.rs` and callback in `src/telemetry/db.rs`. Count each callback once, including context setup. Report unobserved driver work separately if detected. Do not equate callbacks with physical network trips or unique SQL statements. Use fixed low-cardinality stage names and test-only counters. Avoid replacing the existing callback or logging SQL. Verify counts against the uninstrumented path. Use exclusive attribution for nested stages. Concurrent database durations may overlap.

For each revision record commit, fixture sizes, account roles, pool configuration, tool versions and host load. Use identical fixtures, at least one warm-up and 15 successful measured reads per scenario, repeated on both revisions. Report failures separately, medians, variation and database runtime. Compare equivalent status, redirects, rendered records, controls and ETags. Treat machine-sensitive timing as benchmark evidence. Gate CI on deterministic counts and correctness.

### Sequence work by measured cost

1. Trace the shared browser extractor and page handler separately. Check `src/controllers/shell.rs`, `src/controllers/medications.rs` and `src/controllers/people/health_events.rs` for repeated entry through `begin`. A standalone navigation count cannot be subtracted from another request to infer layout cost.
2. Inspect `src/models/identity/browser.rs` and `src/models/access.rs`. Consider returning already validated typed account fields to the immediate caller, while preserving later live checks. Test the current transaction and lock order before proposing changes.
3. Inspect navigation, linked person, avatar and consent reads. Consider sharing immutable presentation fields only inside the same authorised request and scope. Discard them on identity, household, permission or transaction changes. Preserve fresh consent and privilege checks.
4. Batch page-specific reads using SeaORM and typed projections. Check row multiplication, returned bytes and database time. Prioritise savings supported by traces. Split independently testable changes.

### Capacity experiment

Proposed starting workload, to be recorded or adjusted before baseline collection.

- Use an isolated synthetic environment with fixed resources, identical release builds, PostgreSQL 18, restricted application roles and no outbound messages. Use separate sessions, multiple households and both management and restricted viewers. Pin a seed, page sizes, fixture distribution and connection pool limits.
- Cycle through 20 authorised requests per workload mix. Use six populated dashboards, two empty dashboards, two people lists, two person details, two medication lists, two episode details, two profiles and two navigation requests. Spread starts evenly. Use equal implicit and explicit profile traffic. Ensure all expected pages are represented.
- Schedule one request per active user every five seconds, starting with 10 users as a control. The 100, 250 and 500 levels offer 20, 50 and 100 requests per second. Report scheduling delay, dropped sends and actual throughput. Count missed starts as failures. A slow server must not silently reduce the denominator.
- Warm up for two minutes. Measure ten minutes per level and repeat three times. Report each run and sample counts. Extend runs when tail estimates are unstable. Capture server and end-to-end percentiles separately, plus app and database CPU, memory, pool wait, saturation and timeouts. Count unexpected statuses, redirects, content mismatches and timeouts once per scheduled request. Keep deliberate negative tests separate.
- Require the spec objectives in each measured run before advancing. Abort on any isolation error or unsafe resource pressure. Report incomplete cases. Never extrapolate these results to production.

## Risks / Trade-offs

A session row lock alone does not guarantee freshness of account lockout state. Reject removing rechecks solely to lower counts. Reject cross-request permission caches, privileged runtime connections, raw SQL shortcuts, per-record logging, and pool increases that obscure redundant work. A broad join may lower query counts while increasing latency. Revert the individual slice if checks regress.

## Open decisions

The benchmark host, representative household sizes, production traffic mix and minimum safe query floor remain unverified. Establish a reproducible reference environment first. If a budget is incompatible with required checks, document the measured floor and seek review before revising the target.
