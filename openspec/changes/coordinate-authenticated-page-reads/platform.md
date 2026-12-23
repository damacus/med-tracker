# Platform administration

Task 2.6 covers signed-in platform GETs. The restricted full-boot PostgreSQL fixture recorded one successful GET per case on baseline `f986a2117` (ticket 286) and on the revised candidate (ticket 298). All 11 focused tests passed on the revised candidate. Each request had zero failed database callbacks. The NHS dm+d controls were unchanged.

| GET | Baseline callbacks | Final callbacks |
| --- | ---: | ---: |
| Overview with one manager card | 79 | 24 |
| Standalone overview | 39 | 16 |
| Filtered users | 29 | 18 |
| Invite owner | 27 | 15 |
| Settings | 29 | 18 |
| Owner recovery with selected household | 38 | 23 |
| Support list | 30 | 19 |
| Assigned active support detail | 45 | 29 |
| NHS dm+d page | 23 | 23 |
| Progress fragment, two successive requests | 12 / 12 | 12 / 12 |

Independent review and regression tests reproduced stale disclosure after platform role loss, a change to the approving owner's permissions during clinical reads, and a manager demotion while loading a second card. Five further tests revoked the browser session during directory, settings, recovery, support list and support detail reads. The final run withheld protected data in all eight cases.

Database time, browser navigation latency and capacity remain unmeasured pending the quiet-host comparison. The counts measure full-request database callbacks.

The overview combines service counts and import status, and reads only the card fields in each household transaction. Costs grow with household membership. The one-card limit does not describe arbitrary household counts. The platform role grants no household management rights.

The active support detail test permits 29 callbacks. The session row stays locked during reads. The assigned administrator, account, owner approval version, open household and database deadline are checked around clinical reads. Denied requests that discover expiry retain the existing expiry transaction and audit semantics. The fixture checks duplicate expiry attempts, absence of a new membership, withheld owner email and omission of the approval reason. Expiry processing can add work beyond the active-session measurement.
