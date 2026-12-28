# Tasks

## 1. Red

- [x] 1.1 Add failing JVM coverage for review a reminder, snooze without recording and stale notification.
- [x] 1.2 Cover session replacement and safe errors. Confirm failures with `rtk task android:phone:test`.

## 2. Green

- [x] 2.1 Extend ReminderScheduler and ReminderBroadcastReceiver with immutable, occurrence-specific intents. Resolve the current household and occurrence again through the dashboard after unlock. Reuse the existing audited dose transaction. Replace any pending snooze for the same occurrence.
- [x] 2.2 Open the specific dose after unlock, offer a ten-minute snooze and require confirmation before recording.
- [x] 2.3 Verify the negative scenarios and session isolation with focused phone tests.

## 3. Refactor and verify

- [x] 3.1 Remove duplicated state handling and review privacy and accessibility.
- [x] 3.2 Run `rtk task android:phone:test`, `rtk task android:ci` and `rtk git diff --check`. Record device coverage separately.

## Verification

Android CI passed on the host on 28 December 2026, including 272 phone JVM
tests, lint, assembly and generated client verification. No device or emulator
was used. Notification delivery, unlock and snooze timing still need a device check.
