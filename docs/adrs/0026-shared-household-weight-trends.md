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

## Personal history on the web

The large Health widget and Weight page default to a single person's
full history when figures are enabled. The web projection orders current
observations by instant and ID, averages the last three canonical kilogram
values before rounding, and labels each point with its observation-local
date. The time axis and date controls use UTC so a clock change cannot
reverse the order of observations. Zooming does not change the calculation. With individual readings
enabled, the first two points use the available observations. Average only
starts with the first complete window and omits individual weights.
Direction only remains the default and uses the existing qualitative view.
The compact widget and Measurements summary follow the manual weight
decision. They show the latest reading by default and hide it when the
viewer explicitly chooses Average only or Direction only.

This projection is separate from the weekly and rolling API periods.
It stops at 10,000 readings and offers access to a shorter date range
through history, retaining the individual-weight confirmation. Connecting
observations across gaps is a visual guide. No readings are imputed.
