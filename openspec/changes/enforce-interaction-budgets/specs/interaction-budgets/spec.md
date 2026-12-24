# Interaction budgets

## Purpose

Detect avoidable work from submission to the usable result.

## ADDED Requirements

### Requirement: Signed-in interaction budgets
The existing CI tests SHALL fail when a protected action exceeds its fixture-specific request, navigation, database callback or fragment size limit. Missing measurements and failed database callbacks SHALL fail verification.

#### Scenario: Extra work under an unchanged request count
- **WHEN** a successful option create uses two requests and more than 77 callbacks
- **THEN** verification fails and identifies the action and exceeded ceiling

#### Scenario: Incomplete evidence
- **WHEN** a response has no matching database counters
- **THEN** verification fails even if the user interface looks correct

#### Scenario: Streamed work
- **WHEN** the dashboard sends clinical updates after committing a dose
- **THEN** enforce both writer and through-body refresh limits and verify clinical outcomes

### Requirement: Adoption
Contributors SHALL document fixture, observed demand, review and reasons for changes to limits.

#### Scenario: Access checks
- **WHEN** a live permission check increases demand
- **THEN** retain the check and review the measured cost before revising the budget
