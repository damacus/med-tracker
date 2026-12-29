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

## Guard a complete interaction

Use the existing Playwright journeys and nextest CI job. No extra runner or tracing service is required. Start with a named disposable fixture, role, viewport and visible result. Record the baseline through the final usable state. Count document navigation separately from fetch and XHR. Include redirects and any follow-up request needed to make the result current.

For a non-streaming enhanced save with one POST and one subsequent GET, use [Interaction](../../tests/support/interaction.rs). Register the observer once per page. Call `begin()` immediately before submission, verify the current visible result and then check the budget. For example, the [medication journey](../../tests/browser/medication_management.rs) uses this sequence.

```rust
let mut budget = crate::interaction::Interaction::observe(journey).await;
budget.begin();
// Submit and wait for the saved option and refreshed controls.
budget.assert_save(journey, "create option", false, 77).await;
```

Wait for the usable result before calling the assertion. Once the expected trace records arrive, the observer waits another 150 ms for extra navigations, fetches, XHRs or explicitly tracked images. Any such request fails the current interaction. The wait counts towards the three-second evidence timeout and adds no application delay. If a feature schedules work later, wait for that work explicitly before asserting. Calling `begin()` starts a fresh observation and clears earlier events.

The boolean indicates whether the GET navigates the document. The helper checks the observed request sequence, correlates response trace IDs with the isolated server's structured request records and sums database callbacks. Missing, duplicate or failed evidence fails the test. The helper reports the action and counts. The existing browser harness also prints a test server log tail on panic, which can contain trace IDs. Use disposable fixtures and keep raw logs out of PRs. Static assets and unrelated server records do not contribute to the sum.

| Fixture action | Maximum callbacks | Document navigations |
| --- | ---: | ---: |
| Medicine edit / move | 81 / 82 | 1 |
| Dose option create / update / delete | 77 / 87 / 88 | 0 |
| Built-in avatar / time zone / shortcuts | 173 / 149 / 149 | 0 |
| Dashboard Skip dialog / confirm and refresh | 35 / 94 | 0 |
| Record event from history / Health with Care history and Referrals | 171 / 177 | 0 |

The [Health browser journey](../../tests/browser/typed_care_operations.rs)
saves a suspected side effect and follows the redirect in the same document.
The combined dashboard refresh adds measurement, active condition, referral
and care history reads, two personal access checks and a batched audit write.
Reusing the selected person from the roster saves one lookup. The combined
save took 181 callbacks before consolidating the audits and final access check.
The default Health read retains its 25-call ceiling. The self view with both
personal tiles has a separate 26-call ceiling.

The [scheduled dose fixture](../../tests/browser/dashboard_timeline.rs) uses
two doses for one person. Opening Skip takes 35 callbacks with either flow.
Both submit through the same writer, which went from 218 to 61 callbacks.
The dashboard fragment adds 33 callbacks. The standalone history page after
the native redirect adds 35. The successful POST uses one locked source
authorisation and skips building the page shell. A history range uses its
own capacity check when it scans a different window from the target dose.
Validation and conflict responses reload the history with a fresh access check.

For inline panels assert the decoded HTML byte ceiling alongside fragment content and standalone document behaviour. Allow modest space for varying tokens, generated IDs and copy. Trace the access-denied and stale-viewer fallback separately. Keep required security reloads.

For streamed results the request log ends too early. Follow the [dashboard dose test](../../tests/care_api/dose_write_budget.rs) to measure the writer and consume the response body under a separate database scope. Keep the 53-call writer and 18-call refresh ceilings, replay limits and clinical assertions. Use a separate browser check for the one POST and zero document navigations.

## Review changes weekly

Review the last seven days of authenticated changes on main. Compare redirects, automatic reloads, duplicated session or household work, growing fragments and serialization against the covered actions. Check for missing or increased limits and inspect failed CI runs. For each candidate name the source, measured evidence or uncertainty, and a regression test that would expose it. Never infer capacity from a callback count.

For a budget increase, include the old and new limit, fixture, measured reason and reviewer in the PR. Preserve necessary authority checks. Seek independent security review of changes to access, refresh, clinical writes or replay. Reproduce over-budget failures before accepting any exception.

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
