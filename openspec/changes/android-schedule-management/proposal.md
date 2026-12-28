# Manage treatment schedules

## Why

The phone can create simple schedules but carers still need the web app to change named times and taper steps.

Originating request from the Android daily-driver review on 28 December 2026. No GitHub issue was supplied.

## What Changes

Edit existing schedules, personal dose slots and taper steps, including intervals and daily limits. Show the effects before saving.

Out of scope — No local calculation of clinical eligibility or rewriting historical outcomes.

## Capabilities

### New Capabilities

- `android-schedule-management` — Manage treatment schedules.

### Modified Capabilities

None.

## Impact

Android phone app, its tests and the current household session. Check the published schedule and slot APIs against ADRs 0024 and 0028 before exposing each editor. Require server support for revision checks and atomic edits. Reuse the authorised household transport and the server calendar. Reload occurrences and reminders after success.
