# Dashboard refresh results

Baseline `ba0006cac` and candidate, using the same native debug test profile on this Mac. Temporary probes counted process-wide Rust allocation and reallocation requests, including each requested new size. Bytes are cumulative requests, not resident memory. Process CPU uses the macOS process CPU clock. Elapsed times use a monotonic clock. Both builds include counter overhead. No instrumentation ships. These are local comparisons, not capacity or production latency estimates.

Ran restricted full-boot TestServer batches in baseline, candidate, candidate, baseline order. Each batch used 22 independent fixture accounts, excluding the first two pairs as warm-ups. Each pair included a new dose and an immediate replay. Counted 40 requests per action per revision from POST through body consumption. Kept the original grouping, stock, audit and one-record assertions. Database callbacks stayed at 53 + 18 on a fresh write and 36 + 18 on replay with zero failed callbacks.

| Metric | Dose before → after | Replay before → after |
| --- | ---: | ---: |
| Median allocations | 45,989 → 31,939 | 40,026 → 25,975 |
| Median requested bytes | 6,221,589 → 4,859,669 | 5,339,266 → 3,977,344 |
| Median CPU ms | 15.80 → 13.97 | 11.10 → 9.40 |
| Response p50 ms | 93.42 → 85.36 | 35.02 → 31.50 |
| Response p95 ms | 147.26 → 112.21 | 60.64 → 43.66 |
| Median refresh read start through commit ms | 23.39 → 20.93 | 8.72 → 7.07 |
| Median panel preparation through commit ms | 1.98 → 0.76 | 1.96 → 0.67 |

These transaction intervals start after the fresh tenant transaction opens. Percentiles use nearest rank. The first comparison showed a slower replay p95 (35.65 → 43.66 ms). The reverse run changed the pooled result. Host noise makes tail timing inconclusive. The allocation reduction was consistent.

The new regression originally failed because the panel copied unrelated schedule translations. The snapshot still reads the complete shared catalogue to compute statuses and schedules. Only the labels sent to the fragment template are restricted.
