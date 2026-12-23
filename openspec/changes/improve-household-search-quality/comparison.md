# Search quality comparison sheet

Copy this sheet for each candidate. A dash means unmeasured. Record failed and skipped runs explicitly. No prior architecture benchmark supplies an accuracy baseline.

## Run identity

Record baseline and candidate SHAs, original reference, same-base control, seed and label checksums, split, sample sizes, clock, locale, actor mix, build profile, PostgreSQL version, fixed CPU and memory limits, browser versions, viewport, host readings, run order and exclusions. Use isolated disposable containers on the quiet Mac after competing builds finish. Run revisions serially and stop on memory pressure or new swap-outs.

## Quality

Repeat by query family, role, household size, locale and surface. Give numerator and denominator for rates. Report both equal-user and usage-weighted aggregates. Specify which objective is primary before tuning.

| Metric | Before | After | Paired difference and 95% interval |
| --- | --- | --- | --- |
| Visible first-choice accuracy | — | — | — |
| Default Enter accuracy | — | — | — |
| HTML and JSON first-result accuracy, separately | — | — | — |
| Top-three success and reciprocal rank | — | — | — |
| Recall at twelve and ceiling-adjusted coverage | — | — | — |
| Confirmed negative false positives | — | — | — |
| Positive queries missing all relevant records | — | — | — |
| Ambiguous cases with distinguishable alternatives | — | — | — |
| Scripted completion and keystrokes to target | — | — | — |
| Wrong identifier, person or strength first, separately | — | — | — |
| Unauthorized disclosures or stale destinations | — | — | — |

List gained, lost and unchanged intents by synthetic case key. For each loss record retrieval, ranking, presentation or access cause. Include no live identifiers or search terms.

## Usage and cost

Repeat for light, central, heavy and burst windows. Record actual window duration and number of repetitions. Give absolute and percentage differences for timings and resource cost.

| Metric | Before | After | Difference |
| --- | --- | --- | --- |
| Starts, completions, abandonments and failures | — | — | — |
| Requests, retries and cancellations per start | — | — | — |
| Desktop and mobile visible results p50 and p95 in ms | — | — | — |
| Server response and database elapsed p50 and p95 in ms | — | — | — |
| Database CPU ms per start and per completion | — | — | — |
| Callbacks and rows returned per start and per completion | — | — | — |
| Connection occupancy, pool wait and timeout counts | — | — | — |
| Offered and achieved journeys/s | — | — | — |

## Decision

Record pass, fail or inconclusive for each gate, with the evidence and independent reviewer. State which change to retain or revert, what remains unknown and whether another labelled evaluation is required.
