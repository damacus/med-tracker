# Tasks

## 1. Red

- [x] 1.1 Add failing JVM coverage for aggregate view, open today and expired state.
- [x] 1.2 Cover session replacement and safe errors. Confirm failures with `rtk task android:phone:test`.

## 2. Green

- [x] 2.1 Derive the widget summary from authorised Today occurrences. Persist only the minimum aggregate and expiry for each widget. Use the application session and app lock. Invalidate on lock, household change, logout, midnight and loss of permission. Opening the app revalidates access.
- [x] 2.2 Offer an opt-in Android widget with next time, remaining count and a shortcut to Today.
- [x] 2.3 Verify the negative scenarios and session isolation with focused phone tests.

## 3. Refactor and verify

- [x] 3.1 Remove duplicated state handling and review privacy and accessibility.
- [x] 3.2 Run `rtk task android:phone:test`, `rtk task android:ci` and `rtk git diff --check`. Record device coverage separately.

## Verification

Android CI passed on the host on 28 December 2026, including 272 phone JVM
tests, lint, assembly and generated client verification. No device or emulator
was used. Launcher layout, lock transitions and alarm timing still need a device check.
