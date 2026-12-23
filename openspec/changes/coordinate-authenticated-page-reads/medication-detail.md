# Medication detail

Task 2.3 covers the full signed-in GET for a medication, including an explicitly selected dose. The previous page loaded the shared layout and repeated session and household admission in the handler. The coordinated path shares admission, loads scoped medication and dosage options together, uses one location map and joins recent takes to their exact treatment source. The final check covers stock, participant visibility, history, dosage ownership, active assignments and projected schedules. A revoked role or relinked assignment during the read returned 200 on the original. The regression suite now requires denial and withholds the pending content. Dose recording and other writes retain their original paths.

| Restricted full request | Original callbacks | Coordinated callbacks |
| --- | ---: | ---: |
| Manager, no takes | 122 | 25 |
| Manager, one take | 123 | 25 |
| Manager, ten takes | 123 | 25 |
| Member, ten takes | 123 | 25 |

Each cell applies independently to plain and selected-dose detail. These are counts from one warmed GET of each representation per fixture, using the full application test server with disposable PostgreSQL 18 and zero failed callbacks. Increasing history to ten takes still renders the latest five in order. The first candidate took 26 callbacks. Joining the scoped dosage options removed one read. The baseline is `0c9e000a6` with the same history fixture. Moving a displayed dosage to another medication during the read returned 200 before the final ownership check. It now returns 403 without the option. The focused tests also verify session and role changes, retired-source relinking, harmless quantity updates, foreign and hidden stock, invalid selections, form tokens, and GET and HEAD behavior.

These counts cover the named fixtures. A move notice can require an audit lookup and larger forecast sets can add pages. No elapsed-time, PostgreSQL command count or capacity claim is made. The release workload remains deferred until the page sweep and quiet-host checks are complete.
