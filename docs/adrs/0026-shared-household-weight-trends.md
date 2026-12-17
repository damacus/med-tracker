# ADR 0026 — Shared household weight trends

15 December 2026 · Proposed

## Context

[Manual weight readings](0025-manual-weight.md) record both the observed
instant and the person's local date. Charts need one calculation that uses the
same dates and canonical masses across clients and updates after a correction
or deletion. Some viewers choose to see direction without weight figures.

## Decision

Read trends for one person in the selected household under current household
care authority. Group canonical kilograms by stored local date. Average
within each day, then give each recorded day equal weight across the period.
Keep missing days out of the calculation and report coverage for every point.

A rolling point includes its visible date and the preceding six days. A
calendar point covers an intersecting Monday–Sunday week, including any days
outside the requested dates. Mark the caller's current week in progress and
count its elapsed dates including today. Keep dates without readings as
gaps. Read the current measurements for each request.

The figures projection can include individual readings within the
requested dates. The direction-only projection carries coverage, qualitative
change and ordinal position. Do not include averages, units, individual
readings or numeric deltas in this projection. Compare adjacent periods
with sufficient evidence. A gap breaks continuity. Repeating an average
based on the same single recorded day cannot establish a direction.

Send no-store responses and audit the read under current authority. Keep
measurement values out of the audit. Define the three display responses in
[OpenAPI](../api/openapi.v1.yaml). Share the wire examples with native clients.

## Consequences

A caller can request at most 366 visible dates. The individual-reading
projection rejects requests whose calculation would need more than
10,000 observations. Average and direction requests use daily aggregates.

The display choice applies to the trend response. Reading history follows
its own authority under the manual weight decision.
