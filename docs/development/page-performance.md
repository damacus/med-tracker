# Measuring signed-in page performance

Use this guide when adding a signed-in route, changing a shared loader or investigating a slowdown. Start with [the read architecture](../adrs/0031-authenticated-page-reads.md) and [the budget decision](../adrs/0032-page-performance-evidence.md).

## Find the work before changing it

Trace one complete request through session middleware, layout, household selection, handler, model, template and commit. Record each wait, permission decision and write. Draw a separate line for any navigation fetch, fragment, redirect or form submission. Counting panel work inside a full request and then adding the panel again overstates the cost.

| Observation | First investigation | Evidence to keep |
| --- | --- | --- |
| Calls rise with each row | Look for relation loads inside loops. Fetch the visible IDs together and map typed results back in order. | Equal counts for small and large fixtures, correct order and pagination |
| Calls stay flat but high | Count repeated session and household setup. Check which phases can share data before a wait invalidates it. | Calls and transactions by phase, revocation tests |
| Calls fall but the page slows | Check rows returned, joins, lock duration, template allocations and follow-up fetches. | Database, server and ready times for the same journey |
| Slow only under load | Check pool occupancy, acquisition latency, database CPU and unsent requests. | Offered and verified rates, errors, stop reason |
| Fast response with missing content | Check for redirects, denied access, empty fixtures and stale links. | Assertions on the actual record and its permitted actions |

## Make the regression reproducible

1. Pin the base and candidate revisions. Use disposable synthetic households and restricted runtime credentials. Keep fixture preparation outside the counter. Exercise the real middleware with full application boot and ConnectInfo where required.
2. Start from [person detail](../../tests/care_api/detail_read.rs) for a size comparison or [search](../../tests/care_api/search_read.rs) for role and representation variants. Observe a failing test on the unchanged path before changing behaviour. Assert status, expected content, absence of another household's data, no failed callbacks and the fixture ceiling. Include zero, typical and larger collections where relevant. Cross a pagination boundary.
3. Change authority during the request. Exercise a session that expires while waiting, a suspended participant, withdrawn consent or a retired source as appropriate. Check rollback, successful retry and unchanged audit, stock and replay semantics. Test a harmless concurrent change too. A stock adjustment must not cause a false access denial.
4. Follow visible links. For shared prescriptions check that the dose, product and destinations agree after remote edits, pauses and retirement. Check keyboard access, localisation and error states when the rendered journey changes.
5. Run focused tests and full CI for application changes under the repository verification rules. Confirm the filter selected tests and record the tested source. Check shared callers such as reminder workers. Obtain independent security review before adopting a new authority path.

For example, on the MedTracker verification Mac use Fish from the checkout root and keep the source stable while each queued command runs.

```fish
rtk proxy node ~/.local/lib/medtracker-verification/slots.mjs test:integration TARGET=care_api FILTER=episode_page_database_
rtk proxy node ~/.local/lib/medtracker-verification/slots.mjs ci
```

Elsewhere use the project's normal Task entry points for the same targets.

## Measure the claim you intend to make

- **Database work.** Count instrumented SeaORM callbacks for the whole request. Separately count completed PostgreSQL commands, protocol cycles and transactions when diagnosing driver work. Check returned rows and time as well. Keep observer overhead out of browser timings.
- **Usability.** Match hardware, profile, database version, fixtures, role, locale, viewport, cache state and service limits. Warm both versions equally. Alternate order, then reverse it. Include an unchanged page. Measure from navigation start until the expected signed-in content and action are usable for three consecutive frames. Report sample counts, median and p95. If the control drifts or repeats disagree, report uncertainty.
- **Capacity.** Use a quiet, isolated host. Define the request mix, independent sessions, pool size, resource limits, warm-up, duration and stop conditions before running. Raise offered load in steps. Validate content and isolation for every response. Report scheduled, sent, verified, failed and missed requests separately. Include pool acquisition p95, saturation, CPU units and timeouts. Stop on host pressure, unsafe contention or incorrect results. Preserve partial runs. Never extrapolate a short test to production capacity.

For the December sweep, [the rollout checklist](../../openspec/changes/coordinate-authenticated-page-reads/tasks.md) defers the release comparison until the remaining routes are covered and the host is quiet.

## Record enough for another reviewer

Copy this into the PR and fill in only the claims the evidence supports.

```text
Base and candidate revisions, profile, fixture, actor, route and representation
Expected content, denied cases, writes and linked actions checked
Calls before/after by size, failed calls, ceiling and exception rationale
PostgreSQL commands, transactions, connection occupancy and waits
Browser readiness definition, samples, order, p50/p95 and control
Offered load, verified responses, misses, errors, CPU and stop reason
Focused tests, full CI source, independent review, limitations and follow-up
```

Keep measurements free of personal data, raw query parameters and credentials. If the loader fails review, retain the new tests and permission fixes while restoring the previous safe behaviour.
