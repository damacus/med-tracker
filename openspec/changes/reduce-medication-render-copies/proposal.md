# Proposal

## Why

The medicine page copies the translation catalogue repeatedly and duplicates the full page for the dose dialog.

## What Changes

Build a small dialog context and borrow cached translations where possible.

## Capabilities

### New Capabilities

- `reduce-medication-render-copies` covers medication detail rendering in MedTracker.

### Modified Capabilities

None.

## Impact

Compare ordinary and populated option detail reads. Check localisation, form values, access, callback limits and allocation counts. No API or schema changes.
