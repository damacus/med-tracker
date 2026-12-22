# People and Health picker

The baseline `2ccf5eeaa` has the same tree as main `73b0a6656`. Queued CI used source ID `64a16b92a433d21947d1dc447498dcc442c4b3ef793710829cc1399a400bdc93`. Both GETs previously loaded the standard layout and reopened household access. Both also projected the same management and treatment data. The Health template needs names, portraits and pagination.

## Demand per signed-in request

| Route | Calls | Completed PostgreSQL commands | Median protocol cycles | Transactions |
| --- | ---: | ---: | ---: | ---: |
| People | 151 → 23 | 206 → 47 | 208 → 55 | 9 → 4 |
| Health | 151 → 19 | 206 → 43 | 208 → 51 | 9 → 4 |

The [dashboard diagnostic method](dashboard.md) used a separate loopback observer, with the signed-in fixture and again with 30 more active participants. Each route and size ran three warm-ups per mode, 15 serial reads and five four-reader batches using the same session, 140 measured responses per revision. Counts held in each case with no observed statement or relay errors. At four readers with the larger roster, estimated median connection use per request fell from 110.33 to 53.16 ms on People and 111.75 to 40.45 ms on Health. Estimated median session lock time fell from 71.54 to 29.80 ms and 72.14 to 18.64 ms respectively. These estimates are sampled, with observer overhead.

## Short load test

The local loopback driver alternated People and Health per session, checking expected household, synthetic people, names, links, treatment count and Create visibility as applicable. Ten households each had three participants and one assignment. Five accounts were administrators and five were members. The test used 10, 100, 250 and 500 independent sessions at one scheduled request per session per five seconds. Each repeat warmed for five seconds then scheduled 15 seconds of traffic. The candidate ran first. A baseline attempt stopped on host memory pressure during compilation before dispatch. The recorded baseline ran after recovery.

The native test-profile app used four worker threads and a pool of one to four connections, with generic plans and PostgreSQL 18 limited to two CPUs and 1 GiB. The same temporary acquisition timing hook measured 62.3 and 62.0 ms on a deliberate 60 ms wait. Acquisition includes checkout overhead. Each completed repeat had eight Docker CPU samples. Percentages use one core as 100%.

| Offered requests/s | Version | Verified per repeat | Client p95 ms | Acquisition p95 ms | PostgreSQL CPU |
| ---: | --- | ---: | ---: | ---: | ---: |
| 2 | Before | 30/30 twice | 128.7, 119.8 | 1.03, 1.24 | 4.6%, 5.1% |
| 2 | After | 30/30 twice | 91.0, 61.0 | 0.95, 1.31 | 3.8%, 3.5% |
| 20 | Before | 300/300 twice | 79.5, 82.5 | 0.36, 0.37 | 30.2%, 30.0% |
| 20 | After | 300/300 twice | 37.7, 36.7 | 0.45, 0.49 | 13.9%, 13.9% |
| 50 | Before | 36/750, stopped | 303.8 partial | 30.41 partial | Insufficient samples |
| 50 | After | 750/750 twice | 26.3, 36.7 | 0.39, 0.45 | 27.0%, 26.6% |
| 100 | Before | Never reached | — | — | — |
| 100 | After | 1,500/1,500 twice | 34.2, 33.6 | 0.98, 0.81 | 56.2%, 54.4% |

At 50 requests/s the baseline exceeded the rolling 20-request p95 stop of 300 ms. It verified the 36 dispatched requests, missed the remaining 714 scheduled starts and used all four connections in 70 of 71 samples. At the same offered rate the candidate used all four connections in 16 of 3,000 samples. Completed windows achieved their offered rate without errors, missed starts or observed database timeouts. Candidate client p99 at 100 requests/s was 64.4 and 56.1 ms. These short observations do not establish sustained mixed-route release capacity.

## Browser

Chromium at 1440 × 1000 measured document time origin through three consecutive animation frames with signed-in household navigation, heading and the visible fixture participant's card or Health link after DOM content loaded. The control checked an episode with ten updates. Four batches ran candidate, baseline, baseline, candidate with five warm-ups and 40 measured navigations each. Nearest-rank percentiles include 80 observations per route per revision. Preflight CPU idle averaged 87.8–89.6% across batches on the same 12-core Mac. Peak sampled one-minute load was 6.72 with no competing compiler.

| Route | Database p50 / p95 ms | Server p50 / p95 ms | Browser ready p50 / p95 ms |
| --- | ---: | ---: | ---: |
| People | 49.04 / 56.52 → 11.75 / 21.13 | 70.12 / 86.24 → 24.81 / 35.49 | 111.9 / 130.0 → 66.1 / 78.6 |
| Health | 46.81 / 53.71 → 9.48 / 12.66 | 65.87 / 73.60 → 20.85 / 26.50 | 107.8 / 115.3 → 62.5 / 68.8 |
| Episode control | 11.18 / 24.40 → 12.11 / 25.80 | 23.45 / 37.69 → 25.10 / 38.67 | 64.1 / 76.9 → 66.4 / 78.9 |

People improved 45.8 ms (40.9%) at median and 51.4 ms (39.5%) at p95. Health improved 45.3 ms (42.0%) and 46.5 ms (40.3%). The small control shift limits precision.

## Verification

Before implementation, changed permissions and participant suspension both returned 200 where the new tests require denial. Tests now check those cases, consent withdrawal, locked guardian withdrawal, selection, language, pagination, HEAD and errors. Three people, 33 people and an off-page actor all exceeded the budget before and meet the 25-call ceiling after. People remains three calls above the earlier stretch goal of 20. Keep declaration locks and live eligibility checks. Health has no management controls and needs no guardian-derived authority. Full CI passed 368 unit, two additional unit, 1,442 integration and 185 browser tests. Independent security review cleared the changes.
