# Show Today on the home screen

## Why

People need a glanceable next time and remaining count without leaving sensitive details on the launcher.

Originating request from the Android daily-driver review on 28 December 2026. No GitHub issue was supplied.

## What Changes

Offer an opt-in Android widget with next time, remaining count and a shortcut to Today.

Out of scope — No recording from the launcher, medicine names, person names or independent network credentials.

## Capabilities

### New Capabilities

- `android-today-widget` — Show Today on the home screen.

### Modified Capabilities

None.

## Impact

Android phone app, its tests and the current household session. Derive the widget summary from authorised Today occurrences. Persist only the minimum aggregate and expiry for each widget. Use the application session and app lock. Invalidate on lock, household change, logout, midnight and loss of permission. Opening the app revalidates access.
