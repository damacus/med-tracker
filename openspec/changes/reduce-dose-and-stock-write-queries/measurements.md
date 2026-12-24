# Browser write measurements

Base commit `6a5603e90`. The three branches start at the same revision. Each column reports an observed database callback count for one POST. A dash means the fixture was not run in that comparison. The combined measurement used Git tree `cd0197a81e1d70360e90e8a6f341cc149c14f421`. Full verification uses `2b14b64b1149a092155b9f1645583ed5d539e32f`, which adds a test-only check for an incomplete pair of results and uses the lint-recommended slice API.

| Browser POST | Base | Dose and layout only | Stock only | Admission only | Combined |
| --- | ---: | ---: | ---: | ---: | ---: |
| Dashboard dose, manager | 82 | 82 | — | 53 | 53 |
| Dashboard dose, member | 84 | 82 | — | 55 | 53 |
| Dashboard replay, either role | 62 | 62 | — | 36 | 36 |
| Detail dose, manager | 161 | 78 | — | 135 | 52 |
| Detail dose, member | 163 | 78 | — | 137 | 52 |
| Detail replay, either role | 142 | 58 | — | 119 | 35 |
| Wrong medication on detail, either role | 170 | 161 | — | 156 | 147 |
| Revoked dashboard dose, either role | 21 | 21 | — | 13 | 13 |
| Revoked detail dose, either role | 37 | 21 | — | 29 | 13 |
| Stock adjustment | 119 | 45 | 117 | 108 | 32 |
| Stale stock form | 138 | 138 | 133 | 127 | 122 |

## Method

Use the queued launcher with `test:integration TARGET=care_api` and the `dose_write_budget`, `stock_write_budget` and `medication_write_admission` filters. The combined run used `FILTER=write_`. For the measured cases, the base used the same requests with deliberately failing query ceilings. A separate baseline test changed only the permissions version and incorrectly expected no form on redisplay for a still-authorised manager. The final race case revokes membership and checks denial and unchanged effects. For cross-branch observation, use the same test modules with the comparison's measured or baseline ceilings. The admission-only observation uses the base detail ceilings because it still builds the full detail page.

Each cell is one measured POST per role and outcome on disposable PostgreSQL with restricted application credentials and a full server boot. Both roles had identical results where grouped. Count SeaORM callbacks in the request span through response creation. Assert zero failed database callbacks. Exclude setup, subsequent navigation, any streamed dashboard refresh and independent database assertions. These counts measure database demand. They do not establish latency, throughput or capacity.

## Safety and remaining work

The dose tests verify a single deduction, take, audit and change event after replay. Stock checks verify the redirect and one adjustment, then the original form version, submitted quantity, household navigation and unchanged effects after a conflict. Separate cases exercise invalid CSRF, foreign households, session loss before tenant validation and membership revocation at the command lock. The combined foreign-household counts were 13 for each route, down from 21 on the dashboard and 37 on each medication route.

Independent Astra review covered the three branches and their integration. Joined membership checks run again at existing revalidation points. Session checks, RLS, clinical command locks and rollback remain in place. Wrong-medication and stale-form responses still pay for fresh authorised error pages. Further work there would need to preserve the complete failure presentation.

## Verification record

The stock change (#3513), dose and layout change (#3514), shared admission change (#3515) and combined checkout each passed queued full CI. The combined run passed 1,650 integration tests and 186 browser tests. Two admission runs timed out on invitation validation and episode date navigation respectively. The picker timeout also reproduced in isolation. Both journeys passed unchanged in the final standalone and combined runs. The cause of the timeouts is unconfirmed.

The results apply to the three changes together. See the standalone columns when evaluating an individual branch.
