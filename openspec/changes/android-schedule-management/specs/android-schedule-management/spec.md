# Manage treatment schedules

## Purpose

The phone can create simple schedules but carers still need the web app to change named times and taper steps.

## ADDED Requirements

### Requirement: Manage treatment schedules

The Android app SHALL support this workflow within the active household. Edit existing schedules, personal dose slots and taper steps, including intervals and daily limits. Show the effects before saving.

#### Scenario: Named slots
- **GIVEN** a recorded breakfast and an open evening slot
- **WHEN** an authorised user changes the evening time
- **THEN** the open dose and reminder move together and breakfast retains its identity.

#### Scenario: Taper review
- **GIVEN** a schedule with multiple steps
- **WHEN** the user edits a step, limits or dates
- **THEN** review shows dates, times, amounts, units and limits, and invalid or overlapping steps cannot be saved.

#### Scenario: Concurrent edit
- **GIVEN** a stale revision or revoked permission
- **WHEN** the user saves
- **THEN** the server rolls back the change and the app offers a safe reload without leaking another household’s data.

#### Scenario: Household changes during an operation
- **GIVEN** an operation started in one household
- **WHEN** the session switches to another household before completion
- **THEN** the old result and pending actions are discarded without exposing names, raw errors or identifiers.
