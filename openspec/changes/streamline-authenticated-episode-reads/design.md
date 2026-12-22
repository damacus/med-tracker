## Context

On #3467, initial handling costs 5 calls, shell setup 19, presentation 34, detail setup 19 and page data 41. These disjoint stages sum to 118. Navigation loaded separately is excluded. The released code already batches update reads.

## Goals / Non-Goals

Aim for 20–25 calls inclusive of session and tenant setup, with fewer welcome. Preserve rendered controls, denial responses, ordering, ETags and consent. Exclude mutations, error re-renders after writes, background work and other routes.

## Decisions

1. Start with a typed SeaORM account projection after each blocking session lock. Evaluate eligibility and lockout on the fresh post-wait snapshot. Preserve session expiry checks, identity binding and transaction lifetime.
2. Carry only typed request inputs and presentation data with explicit scope. Keep route slug separate from session selection. Load related collections in batches and reuse the authorised rows for rendering and ETags within their scope. Keep platform and household access distinct.
3. Review a single short tenant read phase before replacing either setup. Map each existing decision to its equivalent live check. Authorise before reading protected data, recheck after waits and before disclosure, discard results on change and release locks before rendering. Retain separate transactions wherever equivalent freshness, lock ordering or RLS cannot be demonstrated. Never carry authority between transactions.
4. Compare against pinned main with the same restricted fixture and queued build profile. Warm up, interleave browser batches on an idle host, record navigation to visible signed-in controls and ten updates, compare dashboard, report sample sizes, p50 and p95, database calls and time and HTTP duration. Measure database work at the request span without logging identifiers or SQL.

## Risks / Trade-offs

A join across the blocking lock could use a stale snapshot. A wider transaction can delay revocation or cause pool contention. Multiple collection joins multiply rows. Test concurrent changes and zero-to-ten growth, use typed relation batches and retain existing boundaries on uncertainty. Roll back each slice by reverting its code and associated budget together.

## First implementation results

On `dd32b6601`, the ten-update episode GET went from 118 to 91 measured SeaORM calls. Eight post-lock account projections removed 16 calls, combining authentication with slug resolution and reusing the freshly installed actor binding removed eight, and the episode projection removed three. The linked-medication fixture stayed at or below 92 for zero, one, five and ten updates with equal counts. The 25-call target remains 66 calls away.

Both shell and detail still establish their own tenant transactions. Keeping a tenant open through independent roster and platform work would extend the session lock and nest pool leases. Moving shell reads after query extraction would change error precedence. Each lookup now releases its connection before acquiring a tenant connection. The tenant locks and checks the session again, retaining RLS, membership, expiry and post-wait account checks. Tests establish end-to-end denial during revocation, deactivation, lockout and expiry. A denial alone cannot identify which of the successive checks caught the change.

Chromium ran warmed baseline, candidate, candidate and baseline batches on the same Mac with the same queued test profile and disposable PostgreSQL 18 fixtures. Each batch measured 40 navigations per route after five warmups. Navigation started at the document time origin and ended after the signed-in navigation, heading, ten updates and Add update control were visible across two animation frames. The dialog was exercised separately. Host preflight idle averages ranged from 85.6% to 90.2%, with no compiler jobs observed in the sampled windows.

| Metric, p50 / p95 in ms | Main | Candidate |
| --- | ---: | ---: |
| Episode ready | 100.1 / 113.1 | 91.1 / 103.0 |
| Episode database time | 39.98 / 49.23 | 32.86 / 40.03 |
| Episode server duration | 59.76 / 70.52 | 49.99 / 58.55 |
| Dashboard ready, 105 calls throughout | 92.6 / 106.1 | 92.9 / 105.9 |

Median readiness improved 9.0 ms (9.0%) and p95 improved 10.1 ms (8.9%). Individual candidate batch p95 values differed by 13.3 ms. Treat the tail as descriptive. These are local measurements on synthetic fixtures. The request counter excludes transaction control and work outside SeaORM instrumentation. Revert the implementation and its regression ceilings together to roll back.
