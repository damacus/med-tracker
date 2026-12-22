# Signed-in search

The search tests exercise a full application boot on restricted runtime credentials. Baseline `7c28ed596` and main `de610d6b1` have the same tree. The numbers below count application database callbacks for the complete request, including authentication. They do not measure network round trips, elapsed time or sustainable throughput.

| Request | Before | After |
| --- | ---: | ---: |
| Manager HTML with results | 138 | 23 |
| Member HTML with results | 144 | 23 |
| Manager JSON with results | 64 | 22 |
| Member JSON with results | 70 | 22 |
| Search labels | 27 | 16 |
| Blank HTML, either role | 101 | 17 |
| Blank JSON, manager / member | 49 / 55 | 17 / 17 |

One measured request per representation at each of 0, 1, 6 and 15 matching assigned medicines produced the same counts for every size. The fixture checks the first twelve results, including ranking and destinations, when the potential matches exceed the limit. The separate role case exercises one request per role and representation. Blank inputs cover absent and whitespace-only queries.

The full page reuses the layout admission. Search reads command permissions from the active actor and queries compact record and treatment data. Before sending results the service checks current actor facts, participating people, visible medicines and the exact displayed assignment and schedule links. HTML also checks portrait consent and platform status. JSON uses the live session and roster without loading a portrait. Blank HTML shows no matches while blank JSON returns available commands. The HTML and JSON endpoints retain their respective no-store responses.

The regression suite covers role changes, lockout, expiry, household selection, suspension, invalid queries, HEAD and localization. An additional test confirms that the final check withholds a retired assignment even when the person and medicine remain visible. Queued CI ticket 165 passed 370 unit tests, 1,460 integration tests including all nine search checks, and 185 browser journeys. Timing and load comparisons are deferred until the authenticated-page sweep is complete and the machine is quiet.
