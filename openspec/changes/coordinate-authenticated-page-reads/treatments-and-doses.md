# Treatment and dose reads

Task 2.4 covers the treatment list, dose slots, new and edit forms and dose histories. These pages share admission and reuse the selected person and treatment source.

| Signed-in GET | Before | After |
| --- | ---: | ---: |
| Dose slots / treatment list | 113 / 155 | 18 / 22 |
| Assignment new / edit / doses | 115 / 142 / 151 | 20 / 25 / 28 |
| Schedule new / edit / doses | 115 / 160 / 174 | 20 / 38 / 46 |
| Receiving household doses, stale / current | 180 / 177 | 55 / 52 |
| Receiving household treatment list | 146 | 25 |

One full signed-in request per route and fixture size on baseline `0c9e000a6` and candidate with restricted PostgreSQL 18 credentials. The local counts matched for one and ten assignments with a schedule. The receiving household read a changed dose, read it again after refresh and opened the treatment list once per revision. A separate test crosses the 20-record page boundary. These are database callback counts. The quiet-host comparison of latency, database time and capacity is still pending.

Dose histories exceed the 25-call goal. They load current stock, allocations, pauses, unmatched takes and recorded outcomes. Schedule editing also retains the household and source locks, checks after waiting, and canonical revision calculation. Shared schedules require current approval and product matching. Refreshing a stale projection adds local persistence, a version and an API event. The tests cap each path separately.

The initial candidate returned 200 when an alternative product changed or lost its link to the patient. It could also pair a replacement prescription with an obsolete medicine on edit. The corrected reads check the exact product and person link, including the selected form option. An unbound schedule keeps its dose records and omits Edit and the obsolete inventory link. Direct editing returns 404 until matching stock is bound. A matching medicine at zero supply still has a valid identity.

The acceptance tests cover current and changed prescriptions, stock quantity changes, stale options, loss of access, revision parity and restoration after rebinding. Write-side stock and source checks remain in place.
