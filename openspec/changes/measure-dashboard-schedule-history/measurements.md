# Dashboard schedule history results

The dashboard fetched 100 fewer schedule models with 100 ended, retired links. Database callbacks remained at 25. Median allocations fell by 2,011 (5.5%) and requested bytes fell by 245,322 (5.2%). The change removes materialisation work. These measurements do not establish a capacity gain.

## Protocol

Verification ticket 504 (instrumented snapshot `0ce11aa2a087`) compared main at 2bbf45fec with the added execution-end condition. Earlier separate builds were confounded by host load. Even the empty-history control measured 76.66 versus 24.51 ms. The tables use a fresh paired comparison in one native debug test binary on the same Mac, alternating which predicate ran first on successive pairs. Other queued verification work shared the machine. Numeric host load was not captured during the paired run. Each cell has two warm-up pairs followed by 20 measured requests per predicate, 300 pairs and 600 measured GETs overall. The final branch fast-forwarded to a8bd0424d for a docs-only dependency update. Ticket 509 passed all five shared dashboard tests after probe removal.

A restricted household account requested the signed-in default dashboard through the full-boot TestServer with disposable PostgreSQL. Wall time runs from request dispatch through HTML body consumption. Database time sums SeaORM callback durations. Every request had zero failed callbacks. Schedule rows count models returned by the source query before projection. They do not measure PostgreSQL rows scanned. Allocation calls include reallocations and requested bytes include each new size. Allocation and CPU counters cover the test process during each read. All temporary probes and the predicate switch were removed.

- Ended adds local retired, linked schedules with closed executions alongside an unchanged as-needed assignment.
- Revision first and repeat use the same history plus one current linked schedule. Before each first read the fixture advances the canonical and shared revision together outside the timer. Each read verifies the persisted execution revision. This simulates reconciliation work with unchanged clinical fields.
- Unlinked adds retired local schedules without a plan. Still linked adds retired schedules whose executions have no end timestamp. The latter still need shared checks. The 25-call ceiling continues to apply to the original default fixture. The higher shared counts are observations only.

## Response and database times

Values in ms are nearest-rank p50 / p95. Calls are unchanged between predicates.

| Case | Retired | Rows before → after | Calls | Wall before | Wall after | DB before | DB after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Ended | 0 | 0 → 0 | 25 | 31.63 / 44.13 | 32.07 / 60.90 | 14.88 / 23.69 | 16.19 / 26.92 |
| Ended | 10 | 10 → 0 | 25 | 32.35 / 48.75 | 28.78 / 43.69 | 15.74 / 21.32 | 12.81 / 18.25 |
| Ended | 100 | 100 → 0 | 25 | 43.37 / 60.03 | 34.52 / 54.02 | 24.66 / 32.93 | 14.35 / 21.35 |
| Revision first | 0 | 1 → 1 | 48 | 34.68 / 52.84 | 34.00 / 77.26 | 20.38 / 27.40 | 20.05 / 34.20 |
| Revision first | 10 | 11 → 1 | 48 | 30.09 / 37.51 | 29.86 / 40.63 | 17.88 / 22.15 | 17.13 / 21.18 |
| Revision first | 100 | 101 → 1 | 48 | 36.13 / 40.25 | 26.73 / 50.42 | 23.79 / 25.88 | 15.74 / 18.46 |
| Revision repeat | 0 | 1 → 1 | 34 | 27.47 / 43.76 | 26.99 / 39.63 | 13.97 / 18.13 | 13.68 / 19.89 |
| Revision repeat | 10 | 11 → 1 | 34 | 23.40 / 35.12 | 22.56 / 30.22 | 12.49 / 15.65 | 11.63 / 13.96 |
| Revision repeat | 100 | 101 → 1 | 34 | 29.53 / 34.27 | 21.79 / 30.23 | 18.31 / 20.50 | 10.66 / 12.23 |
| Unlinked | 0 | 0 → 0 | 25 | 22.14 / 46.13 | 21.57 / 31.86 | 10.10 / 12.00 | 9.96 / 11.04 |
| Unlinked | 10 | 0 → 0 | 25 | 21.78 / 22.95 | 21.51 / 30.43 | 9.94 / 10.74 | 9.95 / 18.20 |
| Unlinked | 100 | 0 → 0 | 25 | 20.71 / 22.43 | 20.84 / 26.26 | 9.52 / 10.38 | 9.31 / 10.45 |
| Still linked | 0 | 0 → 0 | 25 | 20.99 / 28.27 | 21.03 / 24.81 | 9.72 / 10.68 | 9.73 / 10.71 |
| Still linked | 10 | 10 → 10 | 28 | 24.60 / 30.64 | 24.15 / 36.36 | 12.42 / 13.63 | 12.43 / 22.14 |
| Still linked | 100 | 100 → 100 | 28 | 32.70 / 38.49 | 33.17 / 34.22 | 21.57 / 22.99 | 21.95 / 22.86 |

## Median resource use

| Case | Retired | Allocations before → after | Requested bytes before → after | CPU ms before → after |
| --- | ---: | ---: | ---: | ---: |
| Ended | 0 | 34,488 → 34,502 | 4,453,047 → 4,462,619 | 9.28 → 9.32 |
| Ended | 10 | 34,695 → 34,499 | 4,481,704 → 4,446,860 | 8.96 → 9.09 |
| Ended | 100 | 36,512 → 34,501 | 4,706,920 → 4,461,598 | 10.64 → 9.24 |
| Revision first | 0 | 40,273 → 40,287 | 5,366,391 → 5,368,751 | 9.95 → 10.10 |
| Revision first | 10 | 40,479 → 40,286 | 5,400,632 → 5,368,846 | 9.08 → 8.95 |
| Revision first | 100 | 42,295 → 40,287 | 5,619,436 → 5,369,451 | 9.49 → 8.70 |
| Revision repeat | 0 | 38,471 → 38,485 | 5,040,938 → 5,037,146 | 8.48 → 8.45 |
| Revision repeat | 10 | 38,676 → 38,485 | 5,061,749 → 5,043,648 | 7.85 → 7.70 |
| Revision repeat | 100 | 40,492 → 38,483 | 5,279,902 → 5,036,928 | 8.39 → 7.71 |
| Unlinked | 0 | 34,486 → 34,502 | 4,450,983 → 4,462,493 | 6.99 → 6.99 |
| Unlinked | 10 | 34,487 → 34,501 | 4,452,731 → 4,454,175 | 6.96 → 6.85 |
| Unlinked | 100 | 34,487 → 34,499 | 4,452,137 → 4,447,479 | 6.46 → 6.64 |
| Still linked | 0 | 34,487 → 34,502 | 4,453,197 → 4,462,489 | 6.59 → 6.58 |
| Still linked | 10 | 35,232 → 35,246 | 4,578,815 → 4,580,371 | 7.60 → 7.29 |
| Still linked | 100 | 38,811 → 38,825 | 5,153,805 → 5,157,043 | 8.49 → 8.62 |

## Interpretation

With 100 closed executions, median wall time fell by 8.842 ms (20.4%, calculated before rounding) and median callback time fell by 10.31 ms (41.8%). With no history the candidate median rose 0.44 ms (1.4%) and p95 rose from 44.13 to 60.90 ms. At 100, the first revision read also had a higher p95 (40.25 to 50.42 ms). Small samples and concurrent jobs make tail changes uncertain. The reliable result is the removal of unnecessary models, including on both reads around a revision.

A retired link without an execution end still costs work. The 100-row control retained all 100 rows and 28 calls. Skipping those rows would drop live reconciliation checks. Unlinked retired rows were already absent. The experiment did not measure a simultaneous change to many live links, a browser navigation or a full capacity run.

The initial regression failed on 10 extra rows with the same 25 callbacks. The permanent test reads back committed fixture counts as the restricted actor. It captures the SeaORM schedule query generated by the shared loader and executes that exact parameterised statement in the same tenant transaction to verify the result size. Separate full-boot GETs compare card text, selected person, dose actions and callbacks. No production row telemetry was added.
