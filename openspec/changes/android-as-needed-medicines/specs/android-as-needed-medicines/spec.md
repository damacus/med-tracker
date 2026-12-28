# Record as-needed medicines

## Purpose

Scheduled rows cannot represent an optional dose. People need to record a dose against the correct active assignment without manufacturing a due time.

## ADDED Requirements

### Requirement: Record as-needed medicines

The Android app SHALL support this workflow within the active household. Show as-needed treatments separately for the selected person, with the prescribed amount and any recorded limits. Review before recording and refresh after confirmation.

#### Scenario: Eligible assignment
- **GIVEN** active, paused and routine assignments for two people
- **WHEN** a person is selected
- **THEN** only their active, unpaused as-needed assignments appear with amount, unit and available limits, outside the scheduled counts.

#### Scenario: Confirm once
- **GIVEN** a reviewed assignment and a pending submission
- **WHEN** the user confirms twice or retries an ambiguous result
- **THEN** the same submission cannot cause two stock deductions, and only a confirmed result updates the history.

#### Scenario: Rejected take
- **GIVEN** a server refusal for access, stock or a dose limit
- **WHEN** the request fails
- **THEN** the app shows a safe failure, reports no success and leaves server stock and history unchanged.

#### Scenario: Household changes during an operation
- **GIVEN** an operation started in one household
- **WHEN** the session switches to another household before completion
- **THEN** the old result and pending actions are discarded without exposing names, raw errors or identifiers.
