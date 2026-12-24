# Design

## Context

The post-commit refresh copies the full translation catalogue while holding a fresh tenant transaction.

## Goals / Non-Goals

Preserve clinical behaviour and access checks. No changes to live data, deployments or full capacity testing.

## Decisions

Limit translation data sent to the fragment and keep full document rendering intact. Measure the complete stream and time inside the fresh transaction. Check all five locales, single deduction, replay and the 53 + 18 callback ceilings.

## Risks / Trade-offs

Use the same disposable fixtures and build profile on both revisions. Keep timing out of CI assertions. Report measurement limits and retain security checks even when they cost more.
