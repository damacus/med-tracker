# Medicine review reads

The restricted full-boot `review_page_read` fixture signs in an adult with one matched aspirin and warfarin prompt. Each row measures four GETs in order. The third follows a change to the evidence version. The fourth must return to the same cost as the first two. Each number counts database callbacks for one request.

| Page | Baseline `0c9e000a6` | Coordinated reads | Stable ceiling | One refresh ceiling |
| --- | --- | --- | --- | --- |
| Index | 145, 145, 146, 145 | 35, 35, 36, 35 | 35 | 36 |
| History | 125, 125, 126, 125 | 35, 35, 36, 35 | 35 | 36 |
| PDF for the signed-in adult | 147, 147, 148, 147 | 41, 41, 42, 41 | 41 | 42 |

## Exceptions to the 25-call target

All three GETs can write. Even an unchanged prompt requires reconciliation under a row lock. Discovery then reads current assignments, in-date schedules, medicines, eligible evidence and existing pairs. Reconciliation covers previously matched pairs that may have become ineligible. Reusing that input for discovery could miss a new match. The single changed prompt costs one additional statement to update the prompt, preserve its previous version and audit the refresh together.

Index and history retain the household sync lock and adult checks on either side of the wait. The final check covers adult status, the displayed prompts and the people whose actions are shown. Losing authority after refresh must roll back the HTML transaction.

The PDF commits its snapshot before rendering. A fresh transaction after rendering records a provisional download audit and rechecks the membership, permissions, adult status, selected people and prompt versions before commit. A changed prompt at the audit insert must withhold the PDF and roll back that audit. A committed snapshot refresh survives a later denial.

The ceilings cover this fixture only. Multiple changed prompts can require further writes. These callback counts do not establish database time, browser latency or capacity. Matched quiet-host measurements remain outstanding.
