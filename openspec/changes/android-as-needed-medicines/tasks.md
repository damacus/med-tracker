# Tasks

## 1. Red

- [x] 1.1 Add failing JVM coverage for eligible assignment, confirm once and rejected take.
- [x] 1.2 Cover session replacement and safe errors. Confirm failures with `rtk task android:phone:test`.

## 2. Green

- [x] 2.1 Use the paginated person medication feed and the existing medication take endpoint. Bind the assignment ID, person and medicine to the current session. Preserve a submission UUID across uncertain retries. The server enforces live authority, interval, daily limit, stock and audit in the existing transaction.
- [x] 2.2 Show as-needed treatments separately for the selected person, with the prescribed amount and any recorded limits. Review before recording and refresh after confirmation.
- [x] 2.3 Verify the negative scenarios and session isolation with focused phone tests.

## 3. Refactor and verify

- [x] 3.1 Remove duplicated state handling and review privacy and accessibility.
- [x] 3.2 Run `rtk task android:phone:test`, `rtk task android:ci` and `rtk git diff --check`. Record device coverage separately.

## Verification

On 28 December 2026 the phone suite passed 258 JVM tests. Android CI, debug instrumentation compilation and whitespace checks passed. No emulator, physical device or live account was used for this delivery. Unconfirmed requests are held in the current session only.
