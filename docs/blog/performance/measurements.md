# Performance measurements, 21–22 December 2026

[Read the story](index.md) · [How to measure a page](../../development/page-performance.md)

These tables cover 14 merged performance PRs through [#3480](https://github.com/damacus/med-tracker/pull/3480). Each arrow compares the original and revised code **within one experiment**. The baseline changes between PRs. Calls count application database callbacks across the signed-in request. Commands count completed PostgreSQL commands. Times are local, with synthetic data. A dash means the table has no paired measurement.

## 21 December · where the work started

In [#3464](https://github.com/damacus/med-tracker/pull/3464) one warm-up preceded 15 successful requests per case. Median response time ends when the client receives the body, before the browser renders it. The small regressions on profile and navigation are included because local load varied.

| Request | Calls | Median response, ms |
| --- | ---: | ---: |
| Episode, no updates | 175 → 170 | 78.7 → 76.2 |
| Episode, one | 179 → 172 | 82.3 → 76.2 |
| Episode, five | 187 → 172 | 84.8 → 76.7 |
| Episode, ten | 197 → 172 | 89.8 → 75.5 |
| Empty dashboard | 101 → 98 | 47.4 → 46.7 |
| Populated dashboard | 107 → 106 | 51.6 → 50.8 |
| Profile, implicit household | 208 → 206 | 106.3 → 109.3 |
| Profile, explicit household | 185 → 184 | 104.7 → 99.9 |
| Navigation | 80 → 79 | 36.3 → 38.2 |

## 22 December · episode detail with ten updates

Each row compares one change with its own baseline. Database and server times are medians in milliseconds.

| Change | Calls | DB, ms | Server, ms |
| --- | ---: | ---: | ---: |
| [#3467](https://github.com/damacus/med-tracker/pull/3467) combine live checks | 172 → 118 | 53.98 → 40.43 | 74.63 → 60.52 |
| [#3473](https://github.com/damacus/med-tracker/pull/3473) reuse post-lock identity | 118 → 91 | 39.98 → 32.86 | 59.76 → 49.99 |
| [#3474](https://github.com/damacus/med-tracker/pull/3474) combine layout reads | 91 → 78 | 32.83 → 28.82 | 50.36 → 45.88 |
| [#3475](https://github.com/damacus/med-tracker/pull/3475) share household work | 78 → 22 | 28.95 → 11.04 | 45.88 → 23.30 |

| Browser comparison | Ready p50, ms | Ready p95, ms |
| --- | ---: | ---: |
| [#3467](https://github.com/damacus/med-tracker/pull/3467) | 132.0 → 117.4 | 147.8 → 129.2 |
| [#3473](https://github.com/damacus/med-tracker/pull/3473) | 100.1 → 91.1 | 113.1 → 103.0 |
| [#3474](https://github.com/damacus/med-tracker/pull/3474) | 91.5 → 86.0 | 104.7 → 102.9 |
| [#3475](https://github.com/damacus/med-tracker/pull/3475) | 86.4 → 65.0 | 108.3 → 71.9 |

Each comparison used 80 navigations per version except [#3474](https://github.com/damacus/med-tracker/pull/3474), which used 120 after a reverse-order repeat. In that experiment database p95 rose from 41.74 to 43.47 ms. Browser p95 changed direction between batches. The 118-call baseline also shows why timings from separate experiments cannot be joined into a single speedup.

The [episode pilot measurements](../../../openspec/changes/pilot-episode-read-architecture/measurements.md) include the driver observations. Median protocol cycles fell from 125 to 54 and transactions from seven to four. The unchanged dashboard stayed at 105 calls.

## Signed-in pages and navigation

| Request | Calls | PostgreSQL commands |
| --- | ---: | ---: |
| [#3476](https://github.com/damacus/med-tracker/pull/3476) Dashboard, default | 106 → 25 | 144 → 49 |
| Dashboard, Everyone | 105 → 25 | 143 → 49 |
| Dashboard, empty Everyone | 98 → 20 | 136 → 44 |
| Three slots, one recorded dose | 109 → 32 | 147 → 56 |
| Panel refresh | 53 → 53 | 80 → 80 |
| [#3477](https://github.com/damacus/med-tracker/pull/3477) People | 151 → 23 | 206 → 47 |
| Health | 151 → 19 | 206 → 43 |
| [#3478](https://github.com/damacus/med-tracker/pull/3478) Inventory | 120 → 21 | 175 → 45 |
| Inventory by location | 121 → 22 | 176 → 46 |
| Locations | 110 → 19 | 165 → 43 |
| Navigation | 79 → 17 | 117 → 41 |

The [dashboard](../../../openspec/changes/coordinate-authenticated-page-reads/dashboard.md) browser test used 160 navigations per version per route. Median database time fell from 34.65 to 11.13 ms. With history present, the new history check itself adds one call. Full GET and panel counts overlap.

[People and Health](../../../openspec/changes/coordinate-authenticated-page-reads/people-health.md) each went from nine transactions to four. [Inventory and Locations](../../../openspec/changes/coordinate-authenticated-page-reads/inventory-navigation.md) did too, while navigation went from six to four. Browser comparisons used 80 navigations per measured route per version. The episode control moved from 64.1 to 66.4 ms median during the People comparison and 65.4 to 66.0 ms during Inventory.

## Search and person detail

These are full-boot counts. Timing and load comparisons are pending.

| Request | Manager calls | Member calls |
| --- | ---: | ---: |
| [#3479](https://github.com/damacus/med-tracker/pull/3479) Search HTML | 138 → 23 | 144 → 23 |
| Results JSON | 64 → 22 | 70 → 22 |
| Blank HTML | 101 → 17 | 101 → 17 |
| Blank JSON | 49 → 17 | 55 → 17 |

[Search labels](../../../openspec/changes/coordinate-authenticated-page-reads/search.md) went from 27 to 16 calls. Counts stayed flat at 0, 1, 6 and 15 matching medicines, including a check of the first 12 results. Blank JSON still returns commands. Blank HTML shows no matches.

[Person detail](../../../openspec/changes/coordinate-authenticated-page-reads/person-detail.md) in [#3480](https://github.com/damacus/med-tracker/pull/3480) went from 172 to 22 calls for both one and ten assignments. A receiving household took 24 with one or two shared schedules. Each fixture size had one measured request.

## Short load tests

The local test profile used a pool of up to four connections. Each repeat warmed for five seconds and scheduled traffic for 15 seconds. The latency stop was a rolling p95 above 300 ms over 20 responses. Each pair of numbers below gives the client p95 for two repeats. The browser readiness measurements above include more work.

| Mix and offered requests/s | Before, ms | After, ms | Verified after, both repeats |
| --- | ---: | ---: | ---: |
| Dashboard, 2 | 116.2 and 105.8 | 67.0 and 210.5 | 60 / 60 |
| Dashboard, 20 | 58.2 and 55.2 | 42.2 and 39.5 | 600 / 600 |
| Dashboard, 50 | 86.6 and 76.9 | 27.6 and 37.3 | 1,500 / 1,500 |
| Dashboard, 100 | Stopped in warm-up | 32.1 and 33.3 | 3,000 / 3,000 |
| People and Health, 2 | 128.7 and 119.8 | 91.0 and 61.0 | 60 / 60 |
| People and Health, 20 | 79.5 and 82.5 | 37.7 and 36.7 | 600 / 600 |
| People and Health, 50 | Stopped after 36 starts | 26.3 and 36.7 | 1,500 / 1,500 |
| People and Health, 100 | Never reached | 34.2 and 33.6 | 3,000 / 3,000 |

The original dashboard completed 65 of 500 warm-up starts at 100 requests/s. No measured window followed. At 50 requests/s the original People and Health run verified all 36 dispatched requests before stopping. At 20 requests/s mean PostgreSQL CPU fell from roughly 30% of one core to 13.9%. The linked reports include pool acquisition, CPU samples and stopping conditions.

At two dashboard requests per second, the revised version had the slowest client p95 of the completed dashboard runs in one repeat. Server p95 reached 209.8 ms, above the mixed workload objective. The higher rates looked more consistent. These runs cannot tell us why the low-rate spike occurred.

## Work outside the database

| Change | What the experiment measured | Before → after |
| --- | --- | ---: |
| [#3455](https://github.com/damacus/med-tracker/pull/3455) Borrow cached translations | Episode template preparation | 1.83 → 1.22 ms |
| Same | PDF template preparation | 1.16 → 0.40 ms |
| Same | Provider labels | 1.03 → 0.71 ms |
| [#3461](https://github.com/damacus/med-tracker/pull/3461) Only load administration scripts where used | Admin modules on login and medications | 5 → 0 requests, 19,676 → 0 body bytes |
| [#3463](https://github.com/damacus/med-tracker/pull/3463) Keep dose rows typed | Assemble 84 rows | 299 → 117 µs |
| Same | Eligibility with 64 choices | 430 → 23 ns |
| [#3469](https://github.com/damacus/med-tracker/pull/3469) Keep treatment cards typed | Assemble 48 cards | 355.2 → 83.6 µs |
| Same | Allocation calls | 7,602 → 1,843 |
| Same | Extract IDs | 4.11 → 0.09 µs |

The translation probe used nine batches of 100 operations on warm English and Welsh fixtures. Administration still loaded all five modules where needed. The Rust probes isolate individual operations. None of these figures measures a whole page becoming usable.

See the [route inventory](../../../openspec/changes/coordinate-authenticated-page-reads/inventory.md) and [remaining work](../../../openspec/changes/coordinate-authenticated-page-reads/tasks.md) before applying these results to other pages.
