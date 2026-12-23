# Household administration reads

Task 2.6 covers the nine GET routes in the household administration, audit and invitation inventory. The regression ceilings come from the corrected candidate. Each entry counts database callbacks for one full request per case against a disposable PostgreSQL fixture under the restricted runtime role. Baseline `f986a2117` and the candidate used the same `admin_page_read` scenarios.

| GET and fixture | Baseline | After and ceiling |
| --- | ---: | ---: |
| Overview, single managed household | 193 | 28 |
| Overview, additional household as member | 214 | 48 |
| Overview, additional household as manager | 233 | 51 |
| Overview, both managed plus platform service status | 245 | 63 |
| Users with invitation panel | 126 | 28 |
| Member history | 124 | 26 |
| User edit / membership edit | 118 / 118 | 23 / 23 |
| Audit list, 50 tied events / last event after cursor | 122 / 122 | 24 / 24 |
| Audit detail | 117 | 22 |
| Pending invitations | 114 | 24 |
| Invitation preview, anonymous / signed in | 4 / 14 | 4 / 14 |

The overview reuses the selected household's counts. Separate transactions check each extra household under its own RLS scope and release locks before the next household. The page reopens the selected household after these reads and checks the roster, selected membership, card permissions and platform status before rendering. This work grows with the number of households. The directory and history retain household locks, membership checks and their separate invitation or history reads. These cases exceed the 25-call goal.

The first candidate returned 200 after a viewer revision change on a percent-encoded URL. The corrected path returned 403. Two further tests reproduced stale warnings after suspension or carer assignment. The final guard checks the displayed participants, capacity, person types and absence of an active carer. The overview also drops four unrendered counts and the removed recent activity section's query. All nine focused tests passed on ticket 304. These GET tests do not cover stale warning data on invalid settings POST redisplay.

The unchanged invitation preview is a control. Neither case submits acceptance. Tests compare membership, grant, audit and mail state and print counts only. These measurements do not establish database execution time, browser latency or concurrent capacity.
