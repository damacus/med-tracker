# Personal and care history reads

This completes the route measurements for task 2.5 together with [account security](https://github.com/damacus/med-tracker/pull/3498) and [profile and household selection](https://github.com/damacus/med-tracker/pull/3499).

The restricted full-boot `history_page_read` fixtures count SeaORM callbacks for
one signed-in GET per route and state. Each pair below shows active household
access followed by account-only access after departure. Counts include the
actual middleware and transactional access audit where applicable. Failed
callbacks are disallowed. These samples measure database work only. They
cannot establish latency, database time or capacity.

| Route or result | Baseline | After | Regression ceiling |
| --- | --- | --- | --- |
| Taken doses | 113 / 39 | 27 / 19 | 27 / 19 |
| Care history | 149 / 53 | 33 / 23 | 33 / 23 |
| Person schedules | 112 / 38 | 26 / 18 | 26 / 18 |
| Referral list | 160 / 64 | 42 / 32 | 42 / 32 |
| Referral detail | 127 / 53 | 41 / 33 | 41 / 33 |
| Viewer check | 121 / 47 | 24 / 24 | 24 / 24 |
| Wrong viewer | 114 / 40 | 15 / 15 | 15 / 15 |
| Timeline | 125 / 51 | 39 / 31 | 39 / 31 |
| Timeline source | 126 / 52 | 40 / 32 | 40 / 32 |
| Timeline authority, current and stale individually | 123 / 49 | 26 / 26 | 26 / 26 |
| Measurement HTML | 114 / 40 | 30 / 22 | 30 / 22 |
| Measurement JSON | 114 / 40 | 19 / 19 | 19 / 19 |
| Export without notes | 33 / 33 | 29 / 29 | 29 / 29 |
| Export with selected note | 33 / 33 | 30 / 30 | 30 / 30 |
| Stale note refused | 30 / 30 | 22 / 22 | 22 / 22 |

For guardian care history the baseline was 149 and the final candidate used
38 callbacks. The ceiling of 38 includes a separate live check of the child's
household participation under tenant RLS after the provisional audit. The
account guardian can remain authorised through another household. A selected
note export allows one more callback to check the subject, note revision and
deletion status after the audit. The original ten focused tests passed on
ticket 287 against baseline `f986a2117`.

Additional race tests reproduced stale navigation on `/profile?panel=history`,
`/profile?panel=plans` and `/profile/history?profile_flow=history`. Before the
fix all three returned 200 after the actor lost household membership during
the access audit. Full pages now use the same final roster and portrait
consent checks as direct reads. The fragment test confirmed that unscoped
dialog responses contain no household navigation before or after departure.
All 14 focused checks passed on ticket 295, including the three full-page regressions.
The callback measurements above cover the direct routes only.

The target of 25 callbacks remains exceeded for several reads. Rendered pages
keep household admission and portrait consent separate from account history
authority. Account reads retain the account lock and live session check.
Care, referral and timeline reads retain subject checks, scoped access audits
and final authority checks. Exports scan all measurement kinds, with extra
queries for additional pages beyond the small fixture. These limits apply to
the fixture and do not cap the amount of history a person can export.
