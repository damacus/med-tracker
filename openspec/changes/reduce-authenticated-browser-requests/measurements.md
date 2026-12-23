# Signed-in document and dependent request counts

## Reviewed revisions

| Slice | Pull request | Candidate | Local CI ticket |
| --- | --- | --- | --- |
| Uploaded avatars | [#3508](https://github.com/damacus/med-tracker/pull/3508) | `947da3e06` | 342 |
| Weight trends | [#3509](https://github.com/damacus/med-tracker/pull/3509) | `fc648357e` | 352 |
| Profile notifications | [#3510](https://github.com/damacus/med-tracker/pull/3510) | `a162b9b85` | 350 |

All three passed independent Astra review and full local CI. The first trend run timed out in the unchanged episode dose picker. The picker passed alone and the full rerun passed on the same source.

Combined local CI ticket 353 passed on Git tree `8f2b7d58c041eddeae34974645294baa98515fb6` with 370 unit tests, two separately scheduled tests, 1,645 integration tests and 186 browser tests. The isolated checkout combined the three listed commits on `4d23c6b8b`.

## Method

The application baseline is `4d23c6b8b`. Each candidate is compared separately against it. Restricted full-boot tests used disposable PostgreSQL 18 fixtures and the same native test profile. Each listed endpoint has one sample per fixture size per revision unless stated otherwise. Measured requests had zero failed database callbacks. The browser journeys use a separate Chromium harness. Totals below add individual request measurements for the listed actions. They exclude unrelated traffic, scripts and static assets. These counts cannot establish latency, database time, capacity or performance at 1,000 users.

| Journey and included requests | Baseline | Candidate | Reduction |
| --- | ---: | ---: | ---: |
| People HTML and three distinct uploaded portraits | 23 + 3 × 47 = 164 | 23 + 3 × 21 = 86 | 78 (47.6%) |
| Same, then the first person detail document | 187 | 109 | 78 (41.7%) |
| First direction-only trend display | 21 + 21 + 19 = 61 | 21 + 21 = 42 | 19 (31.1%) |
| Default profile, push delivery unconfigured | 70 + 14 = 84 | 70 | 14 (16.7%) |
| Through first opening Notifications, delivery unconfigured | 84 | 70 + 14 = 84 | 0 |

## Portraits

The restricted fixture followed three distinct adult photo URLs from People. The first detail document took 23 callbacks on each revision. The account avatar control stayed at 20. A separate no-upload control took 23 for People and had a smaller roster. Browser coverage checked two distinct image requests using stubbed responses and verified fallback artwork. The callback fixture exercised the authenticated avatar handler against a local storage stub serving synthetic images. The change reduces cost per image. The number of requests can still grow with distinct photos.

The handler releases the first transaction before retrieving bytes. After retrieval it checks the original viewer, membership, role, permission version, household, person and attachment against a fresh authorised read. The first candidate allowed a permission version change during retrieval. The revised tests require denial and cover suspension, expiry, attachment changes and a harmless rename.

## Weight trends

The direction-only browser journey used ten mixed readings for an adult. It fetched chart and state after the document on the baseline and only state on the candidate. The separate restricted fixture used one and ten readings for a minor. Counts matched at both sizes. The opt-in state check costs 21 callbacks instead of the legacy 19 because it rebuilds the current authorised projection and records the audit. It drops the extra chart GET and verifies freshness in the state GET. The comparison uses direction data only. Freshness reflects the projection query's snapshot.

The legacy state and confirmation requests remain at 19 each and the direction chart fragment at 21. Numeric mode still requested chart and state after selection. No numeric total is inferred. Changes in privacy or access, failure to audit and changed readings are covered independently. A changed projection can trigger an additional full refresh.

## Profile

The browser baseline sent a configuration GET on the default tab. The candidate sent none, then one on keyboard activation, with no repeat on reopening. Direct entry also sent one. An account-only document measured 43 callbacks and a household-scoped document 68 in both revisions. The default household document remained at 70 and the configuration endpoint at 14. The saving applies to visits that never open Notifications.

For a browser reporting an existing subscription, the status POST cost 28 callbacks on both revisions with a synthetic endpoint absent from the server. The browser test simulates configured delivery and a browser subscription, using a real status POST. The server returns `subscribed: false`. The modelled three-request total is 112 through first activation. This does not demonstrate actual push delivery. The tests check invalid CSRF, revoked membership, denied permission, failed configuration and a different active account. The account comparison precedes subscription lookup in the script. The browser test confirms that a mismatch sends no status POST.
