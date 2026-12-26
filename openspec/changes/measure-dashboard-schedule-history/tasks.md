See [paired measurements](measurements.md).

## 1. Baseline

- [x] 1.1 Confirm queue recovery before native work, pin main and verify reachable retirement and shared revision states.
- [x] 1.2 Build disposable 0, 10 and 100 fixtures. Verify identical cards and actions. Observe a failing deterministic growth check before changing application code.
- [x] 1.3 Measure the baseline for steady, first and repeat reads using the design protocol. Identify where rows, callbacks and allocations grow.

## 2. Candidate

- [x] 2.1 Implement only a supported optimisation or record the evidence against changing the loader.
- [x] 2.2 Verify live permissions, RLS, revoked approvals, pause and revision changes, lock order, post-wait checks and equivalent output.
- [x] 2.3 Repeat matched measurements and record results, exceptions, regressions and limitations.

## 3. Review and delivery

- [x] 3.1 Obtain independent Astra security review of the diff and evidence. Resolve findings and rerun affected tests.
- [x] 3.2 Run queued full CI for application changes, strict OpenSpec validation, documentation checks and diff checks.
- [x] 3.3 Publish the independently verified slice against main with evidence. Do not merge or deploy.
