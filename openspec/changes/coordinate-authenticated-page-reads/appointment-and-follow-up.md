# GP appointments and follow-up plans

Task 2.4 measures authenticated GET requests with restricted PostgreSQL credentials. Tickets 262 and 268 used baseline `f986a2117` and the corrected candidate respectively. Each route ran once with one item and once with ten. Both fixture sizes produced the same counts and zero failed database callbacks. The GP fixture grew the number of saved drafts. The follow-up fixture grew reviewed and shared tasks for one recipient. It did not vary the number of carers.

| GET | Baseline callbacks | After | Test limit |
| --- | ---: | ---: | ---: |
| GP person picker | 121 | 20 | 20 |
| New appointment | 124 | 22 | 22 |
| Saved draft | 125 | 23 | 23 |
| Review preview | 127 | 25 | 25 |
| Published brief | 119 | 20 | 20 |
| Follow-up draft | 124 | 22 | 22 |
| Personal plan | 125 | 23 | 23 |
| Print view | 123 | 21 | 21 |
| Share picker | 128 | 26 | 26 |
| Tasks shared with me | 116 | 20 | 20 |
| Inline PDF | 152 | 35 | 35 |
| Download PDF | 152 | 35 | 35 |

The picker exceeds the 25-call target by one callback. It checks the owner’s reviewed task, eligible carers, active memberships and current shares. Both PDF variants keep separate transactions around rendering. The second admission checks the current viewer, household, membership, role, permissions version and plan revision before releasing the document. A final revision check after inserting the audit event allows the transaction to roll back if the plan changes.

The baseline exposed shared wording after grant revocation. Ticket 266 passed the recipient revocation test, preview through publication, GET-only published-view audit and both PDF revision races. It still exposed a revoked carer in the picker and returned PDF bytes after a permissions change. Ticket 268 passed all seven tests after checking every displayed carer and comparing both PDF admissions. This included withholding a revoked carer’s name and controls, refusing a PDF after a permission change and rolling back the download audit after a revision change.

The tests check that private notes stay out of print and recipient HTML and that invalid revisions and unauthorised PDF requests cannot create successful download events. The quiet-host comparison of latency, database time and capacity remains pending.
