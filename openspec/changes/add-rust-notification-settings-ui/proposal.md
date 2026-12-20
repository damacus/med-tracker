# Proposal

## Why

Profile already exposes personal notification settings. The browser journey needs
regression coverage for saved values, rejected saves and access changes. [Issue #2386](https://github.com/damacus/med-tracker/issues/2386)

## What Changes

- Verify the five switches and four reminder times through the existing Profile
  Notifications tab.
- Verify rejected submissions, current household access, person isolation,
  localisation and keyboard use at desktop and mobile widths.
- Keep the focused validation message visible below the sticky account header.

## Capabilities

### New Capabilities

- `profile-notification-preferences` records the existing Profile behavior.

### Modified Capabilities

None.

## Impact

Coverage uses the existing browser route and notification preference operation.
Browser push enrolment and delivery are outside this change.
