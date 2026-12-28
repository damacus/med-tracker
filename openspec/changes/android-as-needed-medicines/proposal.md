# Record as-needed medicines

## Why

Scheduled rows cannot represent an optional dose. People need to record a dose against the correct active assignment without manufacturing a due time.

Originating request from the Android daily-driver review on 28 December 2026. No GitHub issue was supplied.

## What Changes

Show as-needed treatments separately for the selected person, with the prescribed amount and any recorded limits. Review before recording and refresh after confirmation.

Out of scope — No automatic recommendations, schedule changes or offline replay of a new as-needed submission.

## Capabilities

### New Capabilities

- `android-as-needed-medicines` — Record as-needed medicines.

### Modified Capabilities

None.

## Impact

Android phone app, its tests and the current household session. Use the paginated person medication feed and the existing medication take endpoint. Bind the assignment ID, person and medicine to the current session. Preserve a submission UUID across uncertain retries. The server enforces live authority, interval, daily limit, stock and audit in the existing transaction.
