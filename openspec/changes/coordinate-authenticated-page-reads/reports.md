# Signed-in reports and recap

The restricted full-boot `report_page_read` fixture signs in an adult member and requests each route once with three active people and once with 33. The ordinary report covers the whole household in its own time zone and the signed-in person in the viewer's time zone. The PDF includes medication takes. The week starts on 6 January 2025. Each pair below counts database callbacks at those two sizes. The regression requires equal counts and zero failed callbacks.

| GET | Baseline `0c9e000a6` | After lock correction | Ceiling |
| --- | --- | --- | --- |
| Ordinary household | 147 / 147 | 34 / 34 | 34 |
| Ordinary selected person | 152 / 152 | 36 / 36 | 36 |
| Measurement selection | 108 / 108 | 21 / 21 | 21 |
| Weekly recap | 136 / 136 | 40 / 40 | 40 |
| Recap redirect | 16 / 16 | 16 / 16 | 16 |
| Health-history PDF | 148 / 148 | 37 / 37 | 37 |

## Exceptions to the 25-call target

Ordinary reports and weekly recaps refresh shared schedules under the household sync lock. Both retain the post-wait checks and dose projections. The ordinary report also resolves received tasks, due reminders and, where authorised, the selected person's follow-up state. The weekly recap reads stock history and projects refill needs in the household time zone. The fixture varies the number of people. Stale shared executions may require additional writes.

The first candidate held the household lock while waiting for a guardian declaration. A concurrent transaction failed to lock the household with PostgreSQL error `55P03`. The ordinary report now locks linked declarations first and rechecks the session, membership and participant eligibility before schedule refresh. This additional check accounts for one call in each ordinary ceiling. The final check uses the locked declarations to compute current actions and rechecks portrait consent before rendering. Withdrawal removes the child's download option while retaining household visibility.

The PDF commits the snapshot before rendering, admits the viewer again and checks the original household, membership and permissions version. The provisional audit commits only after a final check of report eligibility and management authority for the selected person. Tests withdraw a declaration or change adult status after the audit insert and require a denial without PDF bytes or a committed download audit.

The link continues to resolve current membership and redirect without rendering a shell. These measurements cover request callbacks only. Database time, browser latency and capacity remain for the matched quiet-host runs.
