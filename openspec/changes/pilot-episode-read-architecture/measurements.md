## Pilot measurements

Pinned reference b1c34ba98 and candidate used the same application test profile on the same Mac. The disposable PostgreSQL 18 container had two CPUs and 1 GiB RAM. RustFS had one CPU and 1 GiB. All users and clinical records were synthetic. No production traffic was observed.

### Browser

Chromium at 1440 × 1000 ran four serial batches in reference, candidate, candidate, reference order. Each had five warmups and 40 measured signed-in navigations per route. Preflight idle averages were 85.8–90.2%, maximum measured one-minute load was 7.06 on 12 logical CPUs and no competing compiler was sampled. The observer for PostgreSQL traffic was off.

Readiness runs from the document time origin until the correct signed-in navigation, heading, ten unique timeline updates and unobstructed Add update control are present for three consecutive animation frames after DOM content loaded. The dialog opened successfully after each measurement. Percentiles use nearest rank over 80 observations per route per revision.

| Metric | Reference p50 / p95 | Pilot p50 / p95 |
| --- | ---: | ---: |
| Instrumented calls | 78 / 78 | 22 / 22 |
| Database time, ms | 28.95 / 42.96 | 11.04 / 12.01 |
| Server duration, ms | 45.88 / 61.31 | 23.30 / 29.44 |
| Document response end, ms | 48.3 / 63.8 | 25.8 / 31.8 |
| Episode ready, ms | 86.4 / 108.3 | 65.0 / 71.9 |
| Dashboard ready, ms | 91.6 / 106.0 | 90.2 / 100.7 |

Episode median improved 21.4 ms (24.8%) and p95 improved 36.4 ms (33.6%). Dashboard calls stayed at 105. Dashboard p95 also improved, so the full observed tail difference cannot be attributed to the pilot with confidence.

### Database and concurrency

A separate diagnostic used the full application test server and a restricted browser session. A loopback observer counted PostgreSQL CommandComplete and ReadyForQuery messages without recording values. Transaction counts include admission. Protocol cycles include driver work and are distinct from network packet counts. The observer and metadata sampler add overhead, so compare these timings only within this test.

There were three warmups per mode, then 15 serial reads and five batches of four concurrent reads sharing the session for each fixture and revision. The larger fixture added 30 active household members and grew the episode to 100 notes. Each of the 70 requests per revision completed successfully. Across both sizes and concurrency levels, the mean completed commands per request dropped from 119 to 46 and transactions from seven to four. Median protocol cycles per request fell from 125 to 54. Four readers used all four pool connections on both revisions.

| Fixture and readers | Median request ms | Estimated connection ms per request | Estimated session relation lock ms per request |
| --- | ---: | ---: | ---: |
| 10 notes, one | 73.0 → 26.8 | 76.5 → 28.8 | 45.2 → 11.6 |
| 10 notes, four | 79.7 → 43.8 | 79.6 → 44.9 | 47.3 → 23.2 |
| 100 notes, one | 57.8 → 31.5 | 59.8 → 32.8 | 39.4 → 17.8 |
| 100 notes, four | 89.9 → 55.6 | 88.8 → 54.0 | 55.9 → 28.7 |

The last two columns are medians of sampled occupancy integrated over each batch and divided by the number of readers. The session relation RowShareLock is a proxy for lock lifetime. No database lock wait was sampled in this workload. Separate deterministic tests exercised actual contention. This shared-session workload cannot establish production capacity or independent-user throughput.

### Safety and limits

The original ten-update and linked fixtures failed the proposed ceilings at 78 and 79. The pilot passes the 25 and 28 ceilings and keeps linked counts flat for zero, one, five and ten updates. Populated links, non-self guardian access and AI summaries can require additional queries. Mixed links, reverse relations, portable IDs, canonical form revisions and access changes during waits have separate acceptance coverage.

Rerun the focused test using the queued launcher with `test:integration TARGET=care_api FILTER=episode_` and run full `ci`. The matched timing and traffic observers were temporary test harnesses. Routine CI enforces the request ceilings without host-dependent latency assertions.
