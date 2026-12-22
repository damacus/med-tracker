# Performance

## Why opening ten updates took 197 database calls

**22 December 2026 · MedTracker engineering · [Measurement tables and pull requests](measurements.md)**

Opening an episode with one update took 179 database calls. With ten updates it took 197. That looked like a familiar problem. Each extra row cost two more calls. But opening an episode with **no updates at all** still took 175.

We had two problems. We were fetching information we already had, and we were doing a surprising amount of work before we showed the first row.

On 21 and 22 December we followed those calls from the browser to PostgreSQL. By the end of the episode work, the ten-update page used **22 calls**. In the final paired browser test, the median time until someone could add an update fell from **86.4 to 65.0 milliseconds**. These are local measurements with synthetic households. Each comparison below has its own starting revision.

### The first fix exposed the bigger cost

We reused the entries and links already loaded for the episode. One, five and ten updates now cost exactly the same, **172 calls** ([#3464](https://github.com/damacus/med-tracker/pull/3464)). That solved the growth problem. It also made the fixed cost impossible to ignore.

The shared layout needed to know who was signed in, which household they had selected and which links they could see. The episode handler needed to know whether that person could read this particular record. Each opened its own household context. Each setup cost 22 calls, with another 52 calls for the layout.

We combined related account and membership reads, reused identity information after locking the session and simplified layout queries. The count fell in stages from 172 to 118, then 91 and finally 78. At that point, setup, household selection and platform checks alone still cost 27 calls. Our target for the whole page was 25.

**Database calls to open an episode with ten updates**

<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 504 216" width="100%" role="img" aria-label="Database calls to open ten updates fell from 197 to 172, 118, 91, 78 and finally 22. The target was 25." fill="currentColor" font-size="18">
  <path d="M213 20V211" stroke="currentColor" stroke-dasharray="3 3" opacity=".65"/>
  <text x="213" y="16" text-anchor="middle">Target 25</text>
  <text x="0" y="43">Initial request</text><rect x="178" y="29" width="275" height="17" rx="3" opacity=".54"/><text x="461" y="43">197</text>
  <text x="0" y="74">Reuse entries</text><rect x="178" y="60" width="240" height="17" rx="3" opacity=".54"/><text x="426" y="74">172</text>
  <text x="0" y="105">Combine checks</text><rect x="178" y="91" width="165" height="17" rx="3" opacity=".54"/><text x="351" y="105">118</text>
  <text x="0" y="136">Reuse identity</text><rect x="178" y="122" width="127" height="17" rx="3" opacity=".54"/><text x="313" y="136">91</text>
  <text x="0" y="167">Simplify layout</text><rect x="178" y="153" width="109" height="17" rx="3" opacity=".54"/><text x="295" y="167">78</text>
  <text x="0" y="198">Share admission</text><rect x="178" y="184" width="30" height="17" rx="3" fill="#0d9488"/><text x="222" y="198">22</text>
</svg>

### What can a page safely share?

Imagine a carer opens an episode while another person withdraws permission. The request may have started before the change and waited for a database lock. Reusing the original decision after that wait could show a record the carer should no longer see.

We changed the order of the work. The application identifies the viewer, releases that connection and checks platform navigation separately. The layout and episode then share one household transaction. The model checks the current session and the people and records being shown. It keeps the necessary locks through rendering and sends the page only after the transaction commits.

That change in [#3475](https://github.com/damacus/med-tracker/pull/3475) took us from 78 calls to 22. We measured **46 completed PostgreSQL commands**, down from 119. PostgreSQL also handles transaction and driver work outside the application's call counter. Both counts held with 100 updates, 30 more household members and four readers sharing a session.

### What a person using the page would notice

We timed signed-in Chromium navigations until the expected content and controls were present for three consecutive frames. On episode detail that meant seeing ten distinct updates and a clickable **Add update** button. A quick redirect to sign-in would fail the test.

| Page | Median ready time | 95th percentile |
| --- | ---: | ---: |
| Episode detail, final change | 86.4 → 65.0 ms | 108.3 → 71.9 ms |
| Dashboard, Everyone | 91.8 → 65.2 ms | 109.9 → 82.9 ms |
| People | 111.9 → 66.1 ms | 130.0 → 78.6 ms |
| Health | 107.8 → 62.5 ms | 115.3 → 68.8 ms |
| Inventory | 100.1 → 63.5 ms | 116.0 → 71.4 ms |
| Locations | 92.3 → 59.8 ms | 107.2 → 64.4 ms |

The last column shows the time by which 95% of the measured navigations were ready. We alternated the order of builds and watched an unchanged page too. In one earlier layout experiment the slower timings moved in opposite directions across batches. We could show a better median, but couldn't establish that the slowest visits improved.

### Why saving work matters under load

A database connection serving one household is unavailable to the next. At 50 dashboard requests per second, all four connections were busy in **14.2% of samples before and 1.2% after**. PostgreSQL used 59.6% of one CPU core before and 27.6% after.

We also alternated People and Health across ten synthetic households. At 50 requests per second the original version hit our latency stop. It completed the 36 requests it had sent. The remaining 714 never started. The revised version verified every response in two 15-second runs at 100 requests per second, 3,000 responses in all. That tells us how the local test behaved for those 30 seconds. We still need a longer comparison across the full mix of pages.

The results weren't uniformly faster. At just two dashboard requests per second, p95 reached 210.5 ms in one repeat, up from 105.8 ms in the corresponding baseline run. We don't yet know why.

### What nearly went wrong

- A larger dashboard calculation overflowed the stack in two reminder tests. Two other reminder deliveries were denied. Moving the calculation's asynchronous state to the heap let all four pass with the access check intact ([#3476](https://github.com/damacus/med-tracker/pull/3476)).
- A stock adjustment changed an inventory timestamp. Our first version treated that as lost access and returned a 403. We now distinguish a change in quantity from a change in what the viewer may see ([#3478](https://github.com/damacus/med-tracker/pull/3478)).
- Following the links from person detail exposed a stale dose after a shared prescription changed and a missing page after a remote resume. When the prescribed product no longer matches local stock, the page now shows the current prescription and keeps **Dose records** available. It withholds **Record** and **Edit** on that card until someone explicitly matches the stock ([#3480](https://github.com/damacus/med-tracker/pull/3480)).

### How we intend to keep the gains

We test two properties together. A representative page should usually use at most 25 calls, and displaying more records should not add a query for each one. A page stuck at 172 calls passes the second test alone. A four-row page that makes a call per row might pass the first.

We also follow the actions, change permissions during reads and measure the whole journey. A faster first response means little if the browser immediately has to fetch the same information again.

The rollout is incomplete. A dashboard with a recorded dose still took 32 calls. Refreshing its panel stayed at 53. Search and person detail have call counts but no matched browser timings yet. The [measurement tables](measurements.md) show which claims we can make today. The [developer guide](../../development/page-performance.md) explains how to test the next page.
