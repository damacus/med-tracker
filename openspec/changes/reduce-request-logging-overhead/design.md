# Design

## Context

The shared JSON writer serialises and flushes each event synchronously. Slow output may delay unrelated requests.

## Goals / Non-Goals

Preserve clinical behaviour and access checks. No changes to live data, deployments or full capacity testing.

## Decisions

Measure the writer and reduce interference from logging while preserving privacy and whole records. Compare normal and delayed sinks and check throughput, tail latency, allocation, record integrity, failure and shutdown. Document delivery trade-offs.

## Risks / Trade-offs

Use the same disposable fixtures and build profile on both revisions. Keep timing out of CI assertions. Report measurement limits and retain security checks even when they cost more.
