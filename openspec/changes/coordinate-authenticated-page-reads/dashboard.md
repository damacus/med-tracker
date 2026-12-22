# Dashboard review and measurements

The baseline is `70136afed`. The application and tests in this slice passed queued CI ticket 114 with source identifier `d2eacdae9bd61ec4fb0028b0046fe922374bb414fbd41d7c3fc16ace740c8e15`. Diagnostic worktrees used the same Rust application sources for each revision plus identical temporary instrumentation. The change has no migration or deployment step.

## Database demand

The full signed-in dashboard GET now shares browser admission with the episode page. It reuses participant portraits and performs a final roster, source, consent and permission check inside the tenant transaction. Refresh panels, HEAD, dose forms and POST keep their existing loaders. Counts for a panel and a full GET overlap.

| Synthetic request | Instrumented calls before → after | PostgreSQL commands before → after | Median protocol cycles before → after |
| --- | ---: | ---: | ---: |
| Default selection | 106 → 25 | 144 → 49 | 148 → 57 |
| Everyone | 105 → 25 | 143 → 49 | 147 → 57 |
| Empty, Everyone | 98 → 20 | 136 → 44 | 140 → 52 |
| Three scheduled slots and one recorded dose | 109 → 32 | 147 → 56 | 151 → 64 |
| Refresh panel | 53 → 53 | 80 → 80 | 84 → 84 |

The common fixture had one as-needed assignment. Default, Everyone and panel counts held when adding 30 active members. Empty and scheduled rows used the larger household only. A separate default selection test measured 99 calls on an empty baseline. The 25-call ceiling covers the two default fixtures in CI. The earlier 10 empty and 20 populated stretch targets remain open. Scheduled care still needs slot history, dose, linked occurrence and stock work. The new history probe saves two calls with no matching history and costs one extra when any history exists. It uses the same tenant, source and date filters as the three existing reads.

An isolated loopback observer counted CommandComplete and ReadyForQuery messages on the application connection pool. These include transaction and driver work. The instrumented call counter alone understates PostgreSQL traffic. The Everyone route dropped from six transactions to four. No statement or relay errors were observed. The test used three warm-ups, 15 serial requests and five batches of four simultaneous requests sharing one session for each row and size, 280 requests per revision. The instrumented server and pool observer add overhead.

| Everyone fixture | Median response ms | Estimated connection ms per request | Estimated session lock ms per request |
| --- | ---: | ---: | ---: |
| Original, serial | 55.94 → 25.30 | 55.87 → 26.32 | 34.68 → 9.91 |
| Original, four readers | 81.43 → 39.45 | 82.97 → 39.79 | 51.71 → 17.11 |
| 30 additional members, serial | 59.83 → 25.80 | 60.10 → 26.94 | 39.25 → 12.61 |
| 30 additional members, four readers | 83.64 → 44.27 | 81.61 → 44.18 | 50.31 → 24.28 |

Pool occupancy and session relation locks are sampled estimates. Both versions reached all four connections during the concurrent batches. A relation lock sample cannot identify every row wait.

## Browser navigation

Chromium at 1440 × 1000 used signed-in synthetic data, the same test profile and UTC settings on the same 12-core Mac. PostgreSQL 18 had two CPUs and 1 GiB of memory, RustFS one CPU and 1 GiB. The protocol observer was off. From document time origin, the dashboard must show the correct household navigation, visible heading and visible synthetic medication task for three consecutive animation frames after DOM content loaded. Each batch also checked an episode with ten updates and opened its Add update dialog. No compiler was sampled during measurement. Preflight CPU idle averaged 87–91% per batch. Peak measured one-minute load was 6.69.

A is baseline and B is candidate. We repeated ABBA in reverse order BAAB after control variation. Each batch used five warm-ups and 40 measured navigations per route. All 160 observations per route per revision are included, using nearest rank.

| Metric | Before p50 / p95 | After p50 / p95 |
| --- | ---: | ---: |
| Everyone calls | 105 / 105 | 25 / 25 |
| Database time, ms | 34.65 / 46.34 | 11.13 / 18.94 |
| Server duration, ms | 50.63 / 69.21 | 23.53 / 40.86 |
| Response end, ms | 53.5 / 72.0 | 26.2 / 44.2 |
| Dashboard ready, ms | 91.8 / 109.9 | 65.2 / 82.9 |
| Episode control ready, ms | 64.1 / 80.7 | 64.8 / 82.1 |

Dashboard median improved by 26.6 ms (29.0%) and p95 by 27.0 ms (24.6%). The reverse-order repeat alone measured 94.0 / 111.2 → 65.1 / 74.6 ms. Control calls stayed at 22. Its database p95 varied from 13.68 to 27.05 ms across revisions, so the exact tail gain is less certain.

## Safety and verification

The baseline failed tests for suspended participants, permission version changes and withdrawn avatar consent on the former path. Review also identified a full GET carrying only the dose header, existing ended executions, concurrent linked plan edits and partial history reads. Tests cover those cases. A concurrent actual dose of three tablets must never appear as the prescribed two. The final implementation skips all three history reads together only when the whole history is empty.

Shared schedule refresh still uses the existing locks. Denial rolls back the projection, pause closure, audit version and API event. An authorised retry commits once and keeps private notes out of the page. A larger async projection caused two reminder worker stack overflows and two denied reminder deliveries in the first CI run. Moving the range projection future to the heap retained the authority checks. All four reminder tests passed on the rerun. Independent security review cleared the revised code. CI passed 368 unit, two additional unit, 1,435 integration and 185 browser tests. Documentation checks covered 95 routes.

## Dashboard load test

A separate open-loop HTTP diagnostic used a single native test-profile server with four worker threads, a 1–4 connection application pool, ten synthetic households, five administrators and five members. Each household had three people and one assignment. The 500 distinct sessions were distributed over ten accounts. Each active session requested Everyone every five seconds. The PostgreSQL 18 container had the same two-CPU and 1 GiB limits. The API fixture login forces generic query plans. No live accounts or external services were used.

Both worktrees had the same test-only pool timing hook and driver. A 60 ms checkout delay measured 62.1 and 63.0 ms in calibration. Acquisition includes connection setup and validation as well as queuing. The measurements include successful app pool acquisitions within each window. Timeouts were observed through request errors and database timeout telemetry. In-use samples were taken every 10 ms. PostgreSQL CPU is the mean of eight Docker readings per window, where 100% is one core. Each repeat warmed for five seconds then scheduled 15 seconds of traffic independently of prior responses. Automatic retries and redirects were disabled. Responses had to match the session household, expected dose action and fixture data without foreign sentinels.

| Requests/s | Revision | Verified / scheduled per repeat | Client p95 ms | Pool acquisition p95 ms | PostgreSQL CPU | Samples with all 4 busy |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 2 | Before | 30/30 twice | 116.2, 105.8 | 1.35, 0.92 | 4.1%, 3.5% | 0%, 0% |
| 2 | After | 30/30 twice | 67.0, 210.5 | 1.19, 15.20 | 2.8%, 3.3% | 0%, 0% |
| 20 | Before | 300/300 twice | 58.2, 55.2 | 0.37, 0.36 | 19.2%, 19.3% | 0%, 0% |
| 20 | After | 300/300 twice | 42.2, 39.5 | 0.50, 0.45 | 12.9%, 12.3% | 0%, 0% |
| 50 | Before | 750/750 twice | 86.6, 76.9 | 1.36, 0.79 | 58.8%, 60.5% | 14.8%, 13.5% |
| 50 | After | 750/750 twice | 27.6, 37.3 | 0.51, 0.71 | 25.7%, 29.5% | 0.4%, 1.9% |
| 100 | Before | Stopped in warm-up | — | — | — | — |
| 100 | After | 1,500/1,500 twice | 32.1, 33.3 | 0.80, 0.83 | 59.1%, 57.7% | 4.1%, 4.5% |

The baseline hit the rolling 20-response p95 stop at 300 ms during 100 requests/s warm-up. It completed 65 of 500 planned warm-up starts with p95 393.8 ms and all four connections busy in 61 of 65 samples. The remaining 435 warm-up starts and 1,500 measured starts were unsent. No repeat was attempted at that level. All completed windows achieved the offered rate with no missed starts, failed responses, isolation failures or observed database timeouts. The candidate used 25–30 calls across roles versus 105–112, averaging 27.5 versus 108.5. Its two 100 requests/s windows had client p99 of 50.4 and 51.9 ms.

These are short diagnostics. Low-rate tail variability includes a candidate server p95 of 209.8 ms, above the mixed workload objective. Host memory pressure during compilation prevented an earlier launch on each revision. Those attempts dispatched no requests. The recorded runs followed recovery with the same pressure stops. These figures do not qualify release builds, establish a maximum sustainable rate or replace the full mixed-route capacity test.
