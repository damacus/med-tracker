# Dashboard schedule history

## Purpose

Keep the work of displaying current doses independent of irrelevant retired schedule history while preserving live shared care decisions.

## ADDED Requirements

### Requirement: Dashboard history cost and correctness

The signed-in dashboard SHALL avoid materialising irrelevant retired schedules whose execution has ended and SHALL retain the live checks and reconciliation required for remaining links.

#### Scenario: Growing ended history
- **WHEN** the same authorised dashboard is read with 0, 10 and 100 retired linked schedules with ended executions
- **THEN** visible cards, dose actions and current state are equivalent, and those rows add no materialised schedule models or database callbacks
- **AND** no database callback fails

#### Scenario: Shared changes still require reconciliation
- **WHEN** a linked schedule eligible for refresh has a stale revision or a closed pause
- **THEN** the first read observes the current clinical state under the existing locks and the repeat read remains consistent
- **AND** measurements distinguish first-read work from recurring work

#### Scenario: Authority changes
- **WHEN** the session, permission or applicable sharing approval ceases to permit access
- **THEN** the dashboard preserves the existing denial and discloses no unauthorised data regardless of history size
