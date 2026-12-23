# Guardian and sharing page reads

The `guardian_page_read` integration tests boot the full application with
restricted PostgreSQL credentials and disposable households. The table counts
SeaORM callbacks inside one signed-in request per row on baseline `f986a2117`
(ticket 288) and the candidate (ticket 305). Each request recorded zero failed
callbacks. The tests measure database work only. They provide no timing or
capacity estimate.

| Page | Before | After | Regression ceiling |
| --- | ---: | ---: | ---: |
| Guardian declarations | 109 | 23 | 23 |
| Care sharing | 111 | 25 | 25 |
| Withdrawal review | 111 | 25 | 25 |
| Shared plans | 118 | 25 | 25 |
| Carer relationships | 119 | 26 | 26 |
| New relationship | 118 | 25 | 25 |
| Recovery list | 119 | 26 | 26 |
| Recovery detail | 119 | 26 | 26 |

The sharing fixture includes a guardian and a manager in separate households,
an approved dependent, linked schedule and matching local stock. The recovery
fixture includes a minor without an effective guardian. Larger lists and
different relationship states may do additional work.

The relationship list and both recovery pages exceed the target of 25 by
one callback. They retain the household lock, live management checks and
final verification of membership and navigation. The list resolves household
participants and relationship records. Recovery separately reads subject
snapshots, eligible guardians and restorable links.

The final database read checks the participation of everyone named on the
relationship list. The new relationship form also checks live grants and
capacity for each offered carer. Recovery checks the subject snapshot and
the appointment choices. A restoration recipient can fall outside the first
100 choices, so recovery detail also checks the exact declaration, revision,
relationship and eligible recipient. The separate regression fixture locks
that recipient's account after the link is read. Ticket 303 reproduced the
stale recipient in that case. Ticket 305 passed all 16 tests after the correction. The measured recovery fixture has no restore
option.

Account history remains available after leaving a household. A departure
during a read rejects stale household navigation. Household management alone
does not grant access to guardian declarations or approvals. The tests also
exercise a confirmed withdrawal, display the notice once and check that the
withdrawn plan disappears from the manager’s choices.

Care sharing rechecks the guardian relationship and each displayed approval.
Shared plans recheck the approval and clinical revision even when the
household slug is percent-encoded.
