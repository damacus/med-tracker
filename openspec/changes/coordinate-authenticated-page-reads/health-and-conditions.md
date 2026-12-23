# Health overview, episodes and conditions

Task 2.4 covers the nine GET routes below and other person care pages. The episode detail route is a control. The new loaders share page admission and verify the subject, records and current rights before disclosure.

| Signed-in GET | Before | After |
| --- | ---: | ---: |
| Health overview, empty / populated | 152 / 161 | 19 / 19 |
| Episode list, empty / populated | 152 / 162 | 20 / 22 |
| Episode list with search | 162 | 22 |
| New episode / edit episode / edit entry | 123 / 133 / 151 | 22 / 23 / 22 |
| Condition index / show / new / edit | 142 / 142 / 112 / 127 | 20 / 20 / 18 / 20 |
| Episode detail control, one / ten | 22 / 23 | 22 / 23 |

The counts cover database callbacks for the full authenticated request against restricted PostgreSQL 18 fixtures on baseline `0c9e000a6` and the candidate. Each cell represents one request per tested fixture size per revision. The populated overview, list and condition pages returned the same counts at one and ten records. The episode detail control kept its existing counts. Search and episode forms ran once each on the larger fixture. These checks measure callback counts and failures. They do not establish database execution time, browser latency or concurrent capacity. The full release comparison awaits the completed sweep and a quiet Mac and Docker host.

The original episode list returned 200 after a mid-request permission change. The new test requires denial. The overview keeps cross-household referral eligibility separate from local editing rights. The condition tests cover linked episodes, removed links, read-only access and revision parity.

Independent review identified a case where a journal entry or medication link moved between two displayed episodes could appear on the wrong card. Both tests returned 200 before the correction. Final verification now matches each record ID to its original episode ID. The two tests check denial and correct attribution on retry. The association list in the final query grows with the displayed data even when the callback count stays flat.
