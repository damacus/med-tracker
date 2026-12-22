# Search quality evidence

## Original implementation

The [protocol](protocol.md) fixes the population, split, gates and search reference. Queued integration ticket 187 used the original application with measurement-only telemetry, source digest `9788523125196422232afe6dd030bec6ef4f4d3f70c777c458c080f0c5049b4b`. The fixture verified 10,000 distinct active links and medication visibility for each of 1,000 actors. Test identifiers, login sessions and database keys were regenerated. No held-out scores informed these findings.

| Original result | Development | Validation |
| --- | ---: | ---: |
| HTML intents, also JSON | 13,800 | 4,600 |
| Browser intents per viewport | 3,251 | 1,237 |
| Correct unique identifiers first, each surface | 1,048/1,200 | 352/400 |
| Exact names missing after source cutoff | 15/15 | 5/5 |
| Request errors or unexpected destinations | 0 | 0 |

Each surface saw the same wrong identifiers. In validation, 48 of 200 barcodes lost to a longer code on an earlier alphabetic medicine. The intended record remained selectable in all 200 desktop barcode cases. All 200 unique dm+d codes ranked first. All five late exact names were absent on every surface. Twelve alphabetically earlier partial matches exhausted the medicine source before ranking. The independent small fixture reproduced these failures and a raw name hidden behind a display alias (ticket 186, three failures, eleven passes). Duplicate identifiers, hidden matches, rollback and live access tests passed.

All 200 validation compact-strength queries missed the spaced recorded form. A separate full-boot test observed zero matches instead of one (ticket 188). Literal aliases and raw names in the representative validation population scored 200/200 each. Spelling variants scored 50/200. Do not infer substitutions or add fuzzy identifier behavior. A separate suggestion design and label review would be needed. Searching by a medicine name alone cannot distinguish a request for that medicine from a request for its assignment or schedule. All 200 assignments and all 200 schedules in validation were present but ranked behind other destinations. Do not promote these at the expense of exact medicine searches.

The correctness run recorded 55,400 search JSON and label responses including opening, prefix and browser requests. Mean callbacks were 20.56, maximum 22, with no database errors. Do not interpret this mix as an everyday workload. Competing containers were active during portions of the run.

## Selecting a candidate

The comparison parent remains the original revision. Fetched main advanced to `0c9e000a6` through release metadata and documentation, with no changes to src or tests. All arms use the same unoptimized debug test profile. Independent security review flagged an exact raw name behind a conflicting display alias and a complete identifier competing with a numeric title. Regression tests failed before the fixes. Identifiers and exact commands have precedence, followed by visible exact titles. Give a hidden raw name an exact-match boost only when the query contains no numeric characters. If one missing space before mg restores a complete visible name, rank it below literal exact matches. The authorization scope, transaction, disclosure checks and result limit remain unchanged.

| Validation first results | Original | Ranking only | With spacing and numeric guard |
| --- | ---: | ---: | ---: |
| Unique identifiers, each surface | 352/400 | 400/400 | 400/400 |
| HTML and JSON, each | 2,797/3,600 | 2,850/3,600 | 3,050/3,600 |
| Desktop and mobile sample, each | 885/1,174 | 938/1,174 | 1,138/1,174 |
| Compact strength, each surface | 0/200 | 0/200 | 200/200 |

Tickets 191 and 198 used identical labelled queries. Ranking corrected 53 validation first choices on each surface. The second candidate corrected another 200 with no losses in first choice, Enter or recall. The paired identifier gain was 12 percentage points (95% interval 8.4–15.9, 155 households). Select the second candidate for sealed evaluation. The numeric guard was verified separately against explicit collisions. No automatic corrections or suggestions for spelling mistakes.

Ticket 197 passed full CI, including 1,489 integration and 185 browser tests. The focused 19 search integration tests, two spacing unit tests and nine browser tests passed. Populated full requests with 0, 1, 6 and 15 matching medicines held steady at 23 HTML, 22 JSON and 16 label callbacks. Blank searches used 17. Astra cleared the revised ordering and access boundary. The search surface did not change visually. The existing placeholder truncates on a narrow screen.

The first timing attempt (ticket 189) was stopped and excluded when competing containers appeared. Calibration matched Chromium and HTTP request counts for fast input (2), pause (5), correction (3 including one cancellation), paste (2) and abandonment (1). No additional label request was needed from the loaded search page.
