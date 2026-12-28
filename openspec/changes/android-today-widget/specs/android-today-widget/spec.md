# Show Today on the home screen

## Purpose

People need a glanceable next time and remaining count without leaving sensitive details on the launcher.

## ADDED Requirements

### Requirement: Show Today on the home screen

The Android app SHALL support this workflow within the active household. Offer an opt-in Android widget with next time, remaining count and a shortcut to Today.

#### Scenario: Aggregate view
- **GIVEN** two open slots and one completed slot
- **WHEN** the unlocked user enables the widget
- **THEN** it displays the next time and two remaining, without a person or medication name.

#### Scenario: Open Today
- **GIVEN** a current widget
- **WHEN** the user taps it twice
- **THEN** the app opens Today through its normal session and unlock checks and records no dose.

#### Scenario: Expired state
- **GIVEN** an expired summary or a locked, signed-out or switched account
- **WHEN** the widget updates
- **THEN** it clears old times and counts and shows a neutral prompt until authorised data returns.

#### Scenario: Household changes during an operation
- **GIVEN** an operation started in one household
- **WHEN** the session switches to another household before completion
- **THEN** the old result and pending actions are discarded without exposing names, raw errors or identifiers.
