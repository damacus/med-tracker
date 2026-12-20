# Spec Delta

## Purpose

Document how signed-in people edit their existing notification preferences through Profile.

## ADDED Requirements

### Requirement: Personal notification preferences in Profile

The Profile Notifications tab SHALL display and save the signed-in person's
reminder, dose-due, missed-dose, low-stock and privacy switches and reminder times.

#### Scenario: Reopen saved preferences

- **GIVEN** a signed-in person with access to the selected household
- **WHEN** they save the form and return to the tab
- **THEN** all five switches and four reminder times reflect the saved values
- **AND** weekly recap remains off and other people's preferences stay unchanged

### Requirement: Notification form validation and permissions

The form SHALL verify CSRF and current household access, use the authenticated
person as the subject and reject invalid submissions without partial writes.

#### Scenario: Invalid reminder time

- **GIVEN** a signed-in person with saved preferences
- **WHEN** they submit an invalid reminder time with other changes
- **THEN** the form reports a validation failure and the saved preferences stay unchanged

#### Scenario: Stale or untrusted submission

- **GIVEN** a person has opened the notification form
- **WHEN** they submit without a valid CSRF token, target another person or
  household they cannot access, or submit after their membership is revoked
- **THEN** the application rejects the submission and preserves the saved state

### Requirement: Accessible localised controls

The tab SHALL provide labelled controls in English, Welsh, Irish, Spanish and
Portuguese and SHALL support keyboard use at desktop and mobile widths.

#### Scenario: Keyboard submission fails validation

- **GIVEN** the form is usable by keyboard at the current viewport width
- **WHEN** submission returns a validation failure
- **THEN** focus moves to the visible error below the sticky header and remains within reach of the form
- **AND** they can correct the time, resubmit and verify the saved correction
