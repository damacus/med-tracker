## 1. Dashboard

- [x] 1.1 Trace layout overlap, selection, fragments, dose writes and shared schedule refresh.
- [x] 1.2 Demonstrate failing authority tests with restricted credentials.
- [x] 1.3 Share browser admission and final disclosure with episode detail and coordinate dashboard data.
- [x] 1.4 Verify populated and empty query budgets, rollback, authority, consent, episode parity and full CI.
- [x] 1.5 Compare matched browser and database samples, larger rosters and concurrent readers. Review security and adoption independently.

## 2. Remaining authenticated pages

- [x] 2.1 Inventory signed-in GETs, including fragments, and group by authority and side effects. Record explicit exclusions.
- [x] 2.2 Verify and measure People index and Health picker.
- [x] 2.2a Verify person detail and measure database calls for assignments and shared schedules.
- [x] 2.2c Verify signed-in search and measure database calls for HTML, results JSON and labels.
- [x] 2.2b Verify and measure medication inventory, location list and navigation.
- [x] 2.3 Verify remaining medication, stock, order, location and dosage views. See [stock and dosage](https://github.com/damacus/med-tracker/pull/3488), [medication detail](https://github.com/damacus/med-tracker/pull/3489) and [management and preview](medication-management.md).
- [x] 2.4 Verify and measure person care, treatments, dose, episode lists, prompts and reports. See [clinical reads and form coverage](coverage.md#evidence-by-group).
- [x] 2.5 Verify and measure profile, account, avatar and household switching.
- [x] 2.6 Verify and measure guardians, sharing, invitations, administration and platform views.
- [x] 2.7a Reconcile [candidate coverage, exceptions and budgets](coverage.md).
- [ ] 2.7b Confirm coverage at delivery. Run the full comparison against the current release only after the sweep, when other Codex work has finished for the day and macOS and Docker are quiet.
