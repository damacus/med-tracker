# Tasks

## 1. Whole-request accounting and baseline

- [ ] 1.1 Check current main, PR #3464 and overlapping work. Record revisions, fixtures and observed behaviour. Review the live access boundaries with Astra.
- [ ] 1.2 Red. Add failing tests for attribution, nested stages, concurrent session isolation, failed requests and diagnostic privacy. Verify the failure reason.
- [ ] 1.3 Green. Add the minimum test instrumentation needed to reconcile stage totals with the existing accumulator. Confirm unchanged HTTP behaviour and telemetry.
- [ ] 1.4 Refactor. Remove temporary diagnostics. Record the nine reference rows, record-count variants and repeated operation groups. Rank candidates by calls and database time.

## 2. Query budgets and access preservation

- [ ] 2.1 Establish current verified ceilings per fixture. Demonstrate the check detects a regression. Ensure the growth tests exercise empty and nonempty cases separately.
- [ ] 2.2 Red. For each selected slice, reproduce excess work and cover revocation, lockout, expiry, cross-household denial, session selection and consent where affected. Include rollback, replay, audit and outbox assertions for shared mutation paths.
- [ ] 2.3 Green. Implement one measured change with Sol. Start with shared paths where the evidence supports them. Retain real permission checks and transaction semantics.
- [ ] 2.4 Refactor. Compare equivalent output and measured costs, tighten the achieved ceilings and rerun tests. Obtain independent Astra security review on identity, authorisation, tenant and RLS changes before handoff.

## 3. Capacity and delivery

- [ ] 3.1 Red. Demonstrate that the workload report flags missed requests, incorrect responses, isolation failures, pool timeouts and latency breaches.
- [ ] 3.2 Green. Reproduce the pinned workload on the base and candidate. Apply the stop criteria in the design. Record sample sizes, throughput, resource pressure and any first failing level.
- [ ] 3.3 Refactor. Preserve a repeatable Task entry point and document the environment and limitations. Separate routine CI checks from controlled capacity runs.
- [ ] 3.4 For each slice run the focused tests, full CI and diff check. Independently review the diff and evidence. Include before/after calls, database time, response latency, safety coverage and rollback in each PR.

## Verification commands

From the source checkout on this Mac use Fish and the current global AGENTS.md. Check disk and launcher status first. Replace the example filter with each new test name and verify it actually ran.

```fish
rtk proxy node ~/.local/lib/medtracker-verification/slots.mjs --status
rtk proxy node ~/.local/lib/medtracker-verification/slots.mjs test:integration TARGET=care_api FILTER=episode_detail_batches_entry_reads
rtk proxy node ~/.local/lib/medtracker-verification/slots.mjs ci
rtk git diff --check
```
