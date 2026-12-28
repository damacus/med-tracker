# Design

## Context

A reminder currently launches the phone app without selecting the dose. People need a quick way to review or defer the right reminder.

## Goals / Non-Goals

Open the specific dose after unlock, offer a ten-minute snooze and require confirmation before recording. No lock-screen clinical writes, changes to dose times or exact alarm guarantees.

## Decisions

Extend ReminderScheduler and ReminderBroadcastReceiver with immutable, occurrence-specific intents. Resolve the current household and occurrence again through the dashboard after unlock. Reuse the existing audited dose transaction. Replace any pending snooze for the same occurrence.

Use the active household and person permissions for each operation. Discard late responses when the session changes. Keep clinical data, tokens and raw server errors out of diagnostics. Preserve the existing audit and transaction boundaries.

## Risks / Trade-offs

A notification can outlive a session or dose edit. Cancel obsolete alarms on reconciliation and discard stale targets. Keep private notification text generic. Direct recording would bypass review.

Rejected alternative — storing a separate copy of the household record on the phone. It would outlive authorisation and require independent reconciliation.

## Open questions

No product decisions outstanding. Verify platform and API support before enabling the feature.
