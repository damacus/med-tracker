# Proposal

## Why

The shared JSON writer serialises and flushes each event synchronously. Slow output may delay unrelated requests.

## What Changes

Measure the writer and reduce interference from logging while preserving privacy and whole records.

## Capabilities

### New Capabilities

- `reduce-request-logging-overhead` covers request logging in MedTracker.

### Modified Capabilities

None.

## Impact

Compare normal and delayed sinks and check throughput, tail latency, allocation, record integrity, failure and shutdown. Document delivery trade-offs. No API or schema changes.
