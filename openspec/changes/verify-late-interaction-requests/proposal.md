## Why

An extra request arriving after expected trace evidence can escape verification and be discarded by the next observation.

## What Changes

Extend the browser test observer through a defined completion interval and exercise a delayed duplicate with a clean control.

## Capabilities

### New Capabilities

- `verify-late-interaction-requests` — Interaction completion checks.

### Modified Capabilities

None.

## Impact

Keep exact request order, existing redirect, trace and failure checks and separate streamed-body tests. Require callers to reach the usable UI first. Define a finite observation window, test both sides deterministically and report detection and verification overhead. Avoid attributing unrelated later actions to a completed interaction. No application behaviour changes.
