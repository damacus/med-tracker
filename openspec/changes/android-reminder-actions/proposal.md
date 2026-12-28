# Act on dose reminders

## Why

A reminder currently launches the phone app without selecting the dose. People need a quick way to review or defer the right reminder.

Originating request from the Android daily-driver review on 28 December 2026. No GitHub issue was supplied.

## What Changes

Open the specific dose after unlock, offer a ten-minute snooze and require confirmation before recording.

Out of scope — No lock-screen clinical writes, changes to dose times or exact alarm guarantees.

## Capabilities

### New Capabilities

- `android-reminder-actions` — Act on dose reminders.

### Modified Capabilities

None.

## Impact

Android phone app, its tests and the current household session. Extend ReminderScheduler and ReminderBroadcastReceiver with immutable, occurrence-specific intents. Resolve the current household and occurrence again through the dashboard after unlock. Reuse the existing audited dose transaction. Replace any pending snooze for the same occurrence.
