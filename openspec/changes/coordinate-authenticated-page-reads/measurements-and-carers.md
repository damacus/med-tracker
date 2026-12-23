# Measurements and carers

These reads are part of task 2.4. The page transaction shares admission and checks live actor and subject access before disclosure.

| Signed-in GET | Before | After |
| --- | ---: | ---: |
| Measurement history / entry | 118 / 112 | 20 / 19 |
| Overview / manual recording | 187 / 128 | 20 / 20 |
| Trend / state / chart / confirmation | 125 / 113 / 120 / 113 | 21 / 19 / 21 / 19 |
| Carer list / new | 136 / 136 | 20 / 20 |

One signed-in GET per route or fragment at each fixture size on baseline `0c9e000a6` and candidate. Restricted PostgreSQL 18 fixtures used one and ten readings or carer relationships. Counts matched across sizes. The tests measure full-request database callbacks with zero failures. Query size can still grow with the chart. Database time, browser latency and concurrent capacity remain unmeasured pending the quiet-host comparison.

The original implementation could expose history after suspension or a carer action after relationship withdrawal. Independent review identified two further paths to that action, an encoded household URL and redisplay after a stale form submission. Both reproduced the stale action. The final implementation checks the current relationships on each path and preserves the conflict response when the relationship stays active.

The measurement checks cover privacy preference changes, no-store responses, stale trend stamps, viewer and subject fields, and chart readings outside the history page. A correction to the 22nd reading reproduced a stale chart. The catalogue now checks the versions of displayed readings alongside history. This does not change the separate trend aggregation algorithm.
