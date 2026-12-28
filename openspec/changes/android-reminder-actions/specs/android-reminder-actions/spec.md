# Act on dose reminders

## Purpose

A reminder currently launches the phone app without selecting the dose. People need a quick way to review or defer the right reminder.

## ADDED Requirements

### Requirement: Act on dose reminders

The Android app SHALL support this workflow within the active household. Open the specific dose after unlock, offer a ten-minute snooze and require confirmation before recording.

#### Scenario: Review a reminder
- **GIVEN** two doses for one medicine
- **WHEN** the later notification is opened
- **THEN** unlock precedes review of the later occurrence and cancellation records nothing.

#### Scenario: Snooze without recording
- **GIVEN** an open dose
- **WHEN** the user snoozes twice
- **THEN** at most one replacement reminder is scheduled for ten minutes later without changing the dose or stock.

#### Scenario: Stale notification
- **GIVEN** an occurrence has been completed, removed or transferred out of scope
- **WHEN** a reminder action arrives
- **THEN** the app cancels it, reveals no details and makes no write.

#### Scenario: Household changes during an operation
- **GIVEN** an operation started in one household
- **WHEN** the session switches to another household before completion
- **THEN** the old result and pending actions are discarded without exposing names, raw errors or identifiers.
