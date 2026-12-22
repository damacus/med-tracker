# PostgreSQL candidate selection

## Scope and evidence

Restricted full-boot tests used the queued native development profile, a disposable database, the same synthetic fixture recipe and fresh generated IDs. Ticket 176 ran the expanded regression suite on `7763393ca` before changing the application. Only the row-growth assertion failed. Ticket 177 ran the revised queries on the same base and passed all 14 search tests. Full CI ticket 178 passed on application and test snapshot `5b8ddd044f5c`, including ASCII cutoff peers and relinking a displayed assignment. The queued launcher ran formatting, lint, 368 unit tests, two canaries, 1,484 integration tests and 185 browser journeys.

| Whole request | Before callbacks | After callbacks |
| --- | ---: | ---: |
| Populated HTML | 23 | 22 |
| Populated JSON | 22 | 21 |
| Labels | 16 | 16 |
| Blank HTML or JSON | 17 | 17 |

Separate fixtures measured manager and member requests, then the size series at 0, 1, 6 and 15 matching assigned medicines. The labels route was measured at each size. These are SeaORM callbacks, distinct from network packets and rows scanned.

| Added medicines | Response | Rows returned before → after | SQLx ms before → after | In-process request ms before → after |
| ---: | --- | ---: | ---: | ---: |
| 12 | HTML | 62 → 46 | 20.825 → 19.376 | 32.534 → 28.778 |
| 12 | JSON | 61 → 45 | 12.932 → 14.038 | 18.989 → 20.426 |
| 100 | HTML | 238 → 46 | 14.795 → 22.577 | 22.345 → 30.705 |
| 100 | JSON | 237 → 45 | 17.909 → 18.848 | 24.981 → 24.722 |

Each added medicine has one distinct location and one assignment to the same participant. All medicine names match and have distinct ASCII sort keys. Each cell represents **one** instrumented request following one warmup per size, route and revision. SQLx time sums statement elapsed events. Request time covers the in-process GET through body collection with tracing enabled. Other tests ran concurrently. These observations show fewer returned rows and one fewer callback. The larger HTML sample took longer. The timings cannot establish a latency improvement, regression or capacity gain.

## Why the row count changes

The baseline sent 88 additional assignments and 88 additional locations when growing from 12 to 100 items. The candidate joins each selected medicine to its household location for subtitles. It ranks scoped candidates in PostgreSQL, combines schedules and assignments with separate rank windows in one query and retains the existing Rust scoring and final disclosure checks.

PostgreSQL handles ASCII lowercase with literal translation and bytewise treatment ordering. Non-ASCII candidates go through Rust to preserve Unicode expansion and contextual lowercase. Rank retains cutoff peers. Identical sort keys still have no guaranteed identity order. Large groups of ties or non-ASCII names can still increase transfer. Queries still have to process and sort eligible rows in the database. No new index or projection is included.

## Relevance and access

The location case with twelve earlier partial matches and a later exact match retains the existing source cutoff. Exhaustive scoring would place the exact match first. One exact match is therefore missing from the returned twelve in that case. A relevance change needs a separate decision.

The tests check literal punctuation, translated behavior, name-only and medicine-only treatment matches, hidden and foreign items, member-created unlinked stock, revoked authority, suspension and retirement. Both sides of the combined query use the existing household, medicine and treatment scopes. The live final checks still validate the actor and exact treatment references. Independent Astra review cleared the revised approach.

## Decision

Keep the native candidate for review. Defer rollout and the projection decision until restricted plans and quiet-host comparisons establish the remaining cost. Include two-character, common and rare queries, non-ASCII households, ties, larger cardinalities, typed searches with cancellation and the agreed write workload. Record buffers, sorts, connection occupancy and repeated browser and server samples. No schema or writer changes need an upgrade trial for this slice.
