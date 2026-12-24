# Proposal

## Why

Photo decoding and PNG encoding run synchronously on async request workers and generate a storage checksum on reads.

## What Changes

Move expensive image work off async workers, limit concurrent processing and compute checksums only where needed.

## Capabilities

### New Capabilities

- `isolate-avatar-processing` covers avatar processing in MedTracker.

### Modified Capabilities

None.

## Impact

Compare matched images and concurrent requests, including scheduler delay, CPU, memory and response time. Retain post-storage checks and invalid image coverage. No API or schema changes.
