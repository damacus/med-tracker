# Health person switch results

On main `63c4e54fb`, the signed-in browser fixture switched from the adult to the dependent using the keyboard. The test waited for the requested overview, URL and same document, then counted requests and database callbacks and read the decoded HTML body. The initial test failed on the document and scripts. The separate direct-URL Back regression failed when a mismatched response was supplied (ticket 835).

| Metric | Baseline (831) | Candidate (833) | Final (837) |
| --- | ---: | ---: | ---: |
| Decoded response bytes | 32,855 | 13,783 | 13,807 |
| GETs | 1 | 1 | 1 |
| Document navigations | 0 | 0 | 0 |
| Database callbacks | 24 | 24 | 24 |
| Failed callbacks | 0 | 0 | 0 |

One observed switch per run on disposable fixtures. The final body was 19,048 bytes smaller (58%). The fixture guard allows 18 KiB and rejects document, main and script markup. Body sizes may vary with generated values. No network latency, compressed transfer size or capacity claim.

Normal visits keep the full page. Enhanced requests ask for a section and stop at redirects. Replacement requires matching viewer, household and expected person, including on Back. Unknown history state falls back to a fresh document. The existing live permission and weight disclosure paths still run before rendering.
