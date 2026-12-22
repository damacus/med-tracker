# Person detail

The regression fixture on `22b28b705` measured 172 database callbacks with one assignment and again with ten. The final candidate on `91215d9b2` used 22 callbacks in both cases. A receiving household with one and two shared schedules used 24 in both cases. These are single full-boot request counts per fixture size. Both cases enforce a 25-call ceiling and equality across fixture sizes. The final candidate uses the shared layout helpers from #3478. Separate release timing and capacity measurements remain deferred until the sweep and a quiet host.

## Read and disclosure

The page admits a signed-in browser once, locks the necessary guardian declarations for another person, reads scoped treatment sources, medicines and pause periods in batches and checks visibility again before rendering. The header and person share portrait reads. Managed-avatar forms retain their session and authority binding. A successful render and commit are required before consuming the care notice.

The receiving household can hold an older execution than the shared plan. Regression tests demonstrated stale dose, pause, resume and retirement display. Read the current shared revision without refreshing local projections or writing history, audit or sync data. Preserve origin-only notes. Check both the local source and the shared revision before disclosure. A concurrent supply-only update must not remove access. Retirement during a read must withhold the obsolete treatment.

## Product changes

A prescription can change before the receiving household binds matching stock. Preserve the current named prescription and dose. Withhold the obsolete inventory link, quantity and per-card Record and Edit actions. Never select a replacement automatically. Keep Dose records accessible and avoid labelling the new unit with an incompatible stock name. A matching explicit binding restores the authorised actions. The name shown in Dose records depends on product identity, independently of available supply. A correctly bound product can have zero available stock. Dose records uses a generic medication heading during a mismatch. Queued ticket 168 passed 370 unit tests, 1,479 integration tests including all eight shared-care checks, and 185 browser journeys. Tests include ordinary and encoded paths, the receiving administrator and the person receiving care.

## Record link and time changes

The medication page and its time-change preview also need the current shared plan. Following the actual link exposed a 404 after a remote resume and an obsolete expected dose after a remote edit. The form and preview now use the same read-only projection and recheck the stock identity, approval and schedule revision. Tests follow both destinations, check the expected dose and availability with numeric and portable IDs, and verify no local projection, pause, audit or sync writes. The locked submission path is unchanged.
