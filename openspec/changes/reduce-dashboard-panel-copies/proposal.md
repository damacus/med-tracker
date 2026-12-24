# Proposal

## Why

The post-commit refresh copies the full translation catalogue while holding a fresh tenant transaction.

## What Changes

Limit translation data sent to the fragment and keep full document rendering intact.

## Capabilities

### New Capabilities

- `reduce-dashboard-panel-copies` covers dashboard dose panel rendering in MedTracker.

### Modified Capabilities

None.

## Impact

Measure the complete stream and time inside the fresh transaction. Check all five locales, single deduction, replay and the 53 + 18 callback ceilings. No API or schema changes.
