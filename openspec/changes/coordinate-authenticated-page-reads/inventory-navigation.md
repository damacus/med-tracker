# Medication inventory, locations and navigation

The baseline `2093af71e` has the same tree as main `22b28b705`. Full CI ran on source `fffdd5c70ca0b0c465e75776bf0099428c2b60b9714f4393fc70e953c1afdc1a`. Each list previously opened a second household transaction after the authenticated layout. Navigation is a separate JSON request. Adding its cost to ordinary full-page reads would double count work.

## Demand per signed-in GET

| Route | Database callbacks | PostgreSQL commands | Median protocol cycles | Transactions | Median database ms | Median response ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Inventory | 120 → 21 | 175 → 45 | 177 → 53 | 9 → 4 | 46.78 → 10.38 | 68.75 → 24.00 |
| Inventory by location | 121 → 22 | 176 → 46 | 178 → 54 | 9 → 4 | 42.43 → 8.78 | 62.87 → 20.79 |
| Locations | 110 → 19 | 165 → 43 | 167 → 51 | 9 → 4 | 37.64 → 7.63 | 56.62 → 18.39 |
| Navigation | 79 → 17 | 117 → 41 | 121 → 49 | 6 → 4 | 30.00 → 7.88 | 44.43 → 19.99 |

The [loopback diagnostic](dashboard.md) ran each route with one medicine and one location, then 30 additional medicines, locations and participants. Each size used three warm-ups per mode, 15 serial reads and five four-reader batches sharing a session. All 280 responses per revision passed content checks. Callback counts stayed the same at both sizes and reader counts. The table uses serial timings on the smaller fixture with the observer enabled. Estimated median inventory session lock time fell from 39.34 to 8.27 ms. With 31 medicines and four readers, median inventory response fell from 92.84 to 35.08 ms. Unpaginated lists still transfer and render more data as they grow.

## Signed-in browser

Chromium at 1440 × 1000 in light mode used the same local test profile, synthetic session setup and one-item fixture. After warm-up, two batches of 40 per revision ran in baseline, candidate, candidate, baseline order. Readiness starts at navigation start and ends after DOMContentLoaded with three consecutive animation frames with the matching signed-in household marker present and the heading and expected medicine or location visible. The ten-update episode was the control. All timings are milliseconds. Database time sums measured callbacks.

| Route | Ready p50 | Ready p95 | Response end p50 / p95 | Database p50 / p95 |
| --- | ---: | ---: | ---: | ---: |
| Inventory | 100.1 → 63.5 | 116.0 → 71.4 | 61.6 / 78.5 → 24.8 / 32.4 | 38.71 / 46.71 → 9.64 / 15.25 |
| Locations | 92.3 → 59.8 | 107.2 → 64.4 | 53.4 / 66.7 → 21.4 / 23.6 | 33.43 / 37.50 → 8.40 / 9.23 |
| Episode | 65.4 → 66.0 | 77.8 → 79.5 | 26.8 / 40.5 → 27.6 / 42.1 | 11.63 / 25.30 → 11.99 / 26.46 |

Inventory improved by 36.6 ms (36.6%) at p50 and 44.6 ms (38.4%) at p95. Locations improved by 32.5 ms (35.2%) and 42.8 ms (39.9%). Preflight idle CPU averaged 82.0–90.6% on 12 cores. No competing build was observed during sampling. Mean idle CPU during sampling was 47.0%, 76.7%, 75.3% and 73.7% in run order. Baseline locations p95 varied from 118.3 to 100.1 ms. Treat these as local diagnostics. The second baseline medians were 98.9 and 91.9 ms, within 2 ms of the first for both routes.

## Disclosure and regression checks

Both lists render under the restricted tenant transaction. Navigation builds the authenticated shell before commit and serialises JSON afterwards. The live session, selected household, route membership, roster, platform status and avatar consent are checked again. Inventory rechecks the scoped IDs, including a moved item outside the filter, and separately checks filtered categories. A stock adjustment can change quantity without changing visibility. Comparing update timestamps incorrectly returned 403 in that case. An independent review identified the issue and the concurrent adjustment regression passed after the correction.

Nine focused acceptance tests exercise the query budgets, filters, move notice, participant suspension, permission drift, session changes, consent, explicit household, HEAD and invalid inputs. Full queued CI passed 370 unit tests, 1,451 integration tests and 185 browser journeys. The change does not alter write handlers.

## Capacity evidence still needed

A local candidate-only diagnostic alternated inventory and locations across ten synthetic households and 500 sessions, using the [same pool and PostgreSQL limits as People](people-health.md). A memory-pressure stop during compilation prevented initial dispatch. After recovery the candidate verified 1,500 of 1,500 requests in each of two 15-second windows at 100 requests per second, with client p95 of 26.9 and 24.7 ms. The baseline was deliberately stopped before dispatch when the measurement plan changed. This observation cannot establish a capacity improvement.

Defer further timed and load comparisons until the authenticated-page sweep is complete, other Codex work has ended for the day, and both macOS and Docker are quiet. Compare a pinned current release with the completed sweep on the same disposable fixtures, resource limits and browser conditions. Check memory pressure, swap, competing work and unrelated containers before each run. Stop on pressure. Preserve existing databases and unrelated containers, volumes and caches.
