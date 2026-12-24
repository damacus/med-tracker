# Authenticated interaction results

Baseline `876c3866c`. Each candidate runs independently against that baseline. These are counts on disposable, signed-in fixtures. They do not predict latency or concurrent capacity.

| Action | Application requests | Document navigations | Database callbacks |
| --- | ---: | ---: | ---: |
| Edit medicine | 3 → 2 | 1 → 1 | 180 → 81 |
| Move medicine | 3 → 2 | 1 → 1 | 182 → 82 |
| Create dose option | 4 → 2 | 1 → 0 | 197 → 77 |
| Update dose option | 4 → 2 | 1 → 0 | 207 → 87 |
| Delete dose option | 4 → 2 | 1 → 0 | 208 → 88 |
| Change built-in avatar | 3 → 2 | 0 → 0 | 190 → 173 |
| Change time zone | 3 → 2 | 0 → 0 | 166 → 149 |
| Change shortcuts | 3 → 2 | 0 → 0 | 166 → 149 |
| Record a dashboard dose | 1 → 1 | 0 → 0 | 97 → 71 |

Count from submission to the usable result, including redirects and refreshes. Document navigations are included in the request count. Exclude sign-in, preparation and static assets. Count one desktop journey per medication action and revision and one mobile journey per household profile action and revision. The final option create run also exercises a category filter. Household profile measurements precede a correction to the account-only marker. The profile saving comes from skipping a 17-callback navigation request. Missing or uncertain context can still trigger a fresh read.

Medication edit and move each avoid one discarded GET and defer rendering work on successful writes. The final detail GET costs 25 or 26 callbacks respectively. Dose option saves each skip two list GETs and use one fresh 25-callback detail response to refresh the medicine, inventory and options together. A viewer mismatch requires a fresh document. No write is retried automatically.

For dashboard recording, count one browser action per revision and measure the writer and streamed response separately through body completion with the restricted TestServer. The writer uses 53 callbacks and the refresh falls from 44 to 18. Replaying the same request in the server test uses 36 writer callbacks plus the same refresh, or 80 → 54 in total. Replay is a server test only. Access loss after commit withholds the panel without undoing the recorded dose.

## Inline responses

One desktop opening per panel and revision. Each uses one GET and zero document navigations before and after. Bytes are decoded response body sizes before transport compression. Database work is unchanged.

| Panel | HTML bytes | Callbacks |
| --- | ---: | ---: |
| Edit medicine | 22,297 → 3,859 | 24 |
| Move medicine | 20,602 → 2,164 | 24 |
| Dose options | 19,092 → 657 | 23 |
| New option | 23,290 → 4,852 | 20 |
| Edit option | 23,393 → 4,954 | 23 |
| New location | 19,685 → 1,307 | 19 |

The location save also returns to the move panel. In a separate regression comparison the redirected response fell from 20,672 to 2,233 bytes. The save and return use one POST and one GET, zero document navigations and 109 + 24 callbacks in both runs. This comparison starts from the initial fragment implementation that still returned a complete document on redirect.

## Verification and delivery

All five slices passed independent security review and full queued CI. The table lists ready pull requests against main. Publication does not imply acceptance or deployment.

| Slice | PR | Local CI ticket |
| --- | --- | ---: |
| Medication edits and moves | [#3518](https://github.com/damacus/med-tracker/pull/3518) | 392 |
| Dose option saves | [#3522](https://github.com/damacus/med-tracker/pull/3522) | 417 |
| Inline forms | [#3521](https://github.com/damacus/med-tracker/pull/3521) | 415 |
| Profile navigation | [#3520](https://github.com/damacus/med-tracker/pull/3520) | 412 |
| Dashboard refresh | [#3519](https://github.com/damacus/med-tracker/pull/3519) | 402 |

The combined tree `6847ffe191c091472acf1ba9bf40544a95c72c72` passed independent review and queued CI ticket 416, including 1,651 integration and 188 browser tests. The frontend suites passed 165 tests in total. An earlier standalone dose option run timed out in unrelated owner recovery tests. Ticket 417 passed with the same source fingerprint.
