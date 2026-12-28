# Tasks

## 1. Red

- [x] 1.1 Add failing JVM coverage for named slots, taper review and concurrent edit.
- [x] 1.2 Cover session replacement and safe errors. Confirm failures with `rtk task android:phone:test`.

## 2. Green

- [x] 2.1 Check the published schedule and slot APIs against ADRs 0024 and 0028 before exposing each editor. Require server support for revision checks and atomic edits. Reuse the authorised household transport and the server calendar. Reload occurrences and reminders after success.
- [x] 2.2 Edit existing schedules, personal dose slots and taper steps, including intervals and daily limits. Show the effects before saving.
- [x] 2.3 Verify the negative scenarios and session isolation with focused phone tests.

## 3. Refactor and verify

- [x] 3.1 Remove duplicated state handling and review privacy and accessibility.
- [x] 3.2 Run `rtk task android:phone:test`, `rtk task android:ci` and `rtk git diff --check`. Record device coverage separately.

## Verification

Android CI passed on the host on 28 December 2026, including 272 phone JVM
tests, lint, assembly and generated client verification. No device or emulator
was used. Full project CI passed, including the stale revision and guardian revocation tests. Verify the editor on a phone against a server with the new dose slot routes.
