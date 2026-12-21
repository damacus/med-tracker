# Security and feasibility review

The first experiment can proceed as measurement only once authorised. No
optimisation, capacity run or publication is approved by this review.

## Reference revision

The detached checkout at `e0442aa1c` predates [#3464](https://github.com/damacus/med-tracker/pull/3464).
GitHub [compares its merge with the reviewed main](https://github.com/damacus/med-tracker/compare/52eda3e0b7f3df68856fb418cc8985f3a139ded1...b3ade9751f12a8f5cca333ce449f07e5da34cac7)
as one CI commit ahead. Refresh main before implementation and pin the
actual base. Compare that base with the same code plus diagnostics. Keep
the PR table as historical evidence. Its nine rows include four episode
sizes and omit people, person detail and medications.

## First experiment

Can we account for the work of one signed-in episode detail GET with ten
updates? Use navigation as a separate control. Follow the [measurement
protocol](design.md#measure-before-changing-production-logic) on both builds
with full application boot, synthetic fixtures and restricted roles.

1. Start with failing tests for nested attribution, a failed database
   operation and overlapping requests from different households, including
   one denial. Synchronise the overlap and verify each result independently.
2. Use the existing task-local accumulator and callback in
   `src/telemetry/db.rs`. Attribute each event to the innermost active stage
   or an explicit remainder. Distinguish extractor and handler callers of
   `medications::begin` without counting their child operations twice.
   Keep the callback allocation-free. Use fixed labels and numeric totals
   only. Check captured output for private fixture markers.
3. Require exact agreement on calls, failed calls and accumulated microseconds
   within each request before rounding. Compare counts and HTTP results
   against the unchanged build, including visible updates, order, controls,
   redirects and applicable ETags. Preserve audit and telemetry. Report
   timing variation and failures. Never require identical elapsed times.
4. After the pilot passes, measure all eight budget rows, explicit profile
   and the remaining episode sizes (zero, one and five). Record small and
   large collection variants separately. Rank repeated groups by count
   and time before selecting a change. No target becomes a CI ceiling
   until verified on its own fixture.

## Review findings

| Severity | File:Line | Anti-Pattern | Concrete Fix |
| --- | --- | --- | --- |
| High | src/models/access.rs:374 | Treating a locked session as proof that account and lockout state remain current | Preserve session expiry, enabled account, lockout, membership and RLS checks at each existing boundary. Test changes committed before each check and after locks release. Never reuse authority across transactions. |
| High | src/telemetry/db.rs:30 | Assuming reconciliation proves coverage of all database work | The SQLx session store uses the underlying pool. Report work outside the SeaORM callback as unmeasured unless independently observed. Check scope propagation before attributing work in spawned tasks. |
| High | src/request_trace.rs:48 | Equating the return of the response with receipt of its body | Record server elapsed through the middleware return separately from client elapsed through body consumption. Label in-process timings explicitly. |
| High | tasks.md:7 | Assuming a library hook behind `cfg(test)` will be available to integration tests | Prove the diagnostic path is active in the booted test app with a known nonzero stage. Keep normal builds and exported telemetry unchanged. Do not replace the callback with the SELECT counter from #3464. |

If reference behaviour conflicts with the access requirements, stop and
report the discrepancy separately. A faster response cannot justify a
change to disclosure, consent or revocation behaviour.

Before capacity testing, agree the isolated host, fixture sizes, role mix
and resource stop thresholds. Rotate the route assignment across sessions
so a fixed 20-request cycle does not permanently pair a role with a route.
Keep capacity claims separate from this experiment.
