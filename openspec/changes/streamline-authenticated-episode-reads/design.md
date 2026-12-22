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
