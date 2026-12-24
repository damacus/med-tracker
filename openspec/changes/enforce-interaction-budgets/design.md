# Design

## Context

Playwright already observes browser activity. The test server already emits structured request logs with database callback and failure counts. The existing nextest jobs fail on Rust assertions.

## Goals / Non-Goals

Gate reproducible demand on disposable fixtures. Keep capacity tests and latency comparisons separate.

## Decisions

Reuse Playwright and nextest. Join response trace IDs to the isolated server's structured records for ordinary saves. Preserve the dashboard's separate through-body TestServer assertions. Use decoded bytes for the actual panel HTML. Keep limits next to the journeys. Review authenticated changes weekly for missing coverage.

## Risks / Trade-offs

A truncated log or missing trace must fail visibly. Avoid recording payloads, full URLs, cookies or identifiers in new diagnostics. Preserve necessary reloads, validation, live access checks and atomic stock behaviour. Count changes do not establish latency or capacity.
