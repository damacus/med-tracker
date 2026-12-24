# Design

## Context

Photo decoding and PNG encoding run synchronously on async request workers and generate a storage checksum on reads.

## Goals / Non-Goals

Preserve clinical behaviour and access checks. No changes to live data, deployments or full capacity testing.

## Decisions

Move expensive image work off async workers, limit concurrent processing and compute checksums only where needed. Compare matched images and concurrent requests, including scheduler delay, CPU, memory and response time. Retain post-storage checks and invalid image coverage.

## Risks / Trade-offs

Use the same disposable fixtures and build profile on both revisions. Keep timing out of CI assertions. Report measurement limits and retain security checks even when they cost more.
