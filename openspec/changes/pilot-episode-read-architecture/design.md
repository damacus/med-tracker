## Context

The reference is b1c34ba98. The previous pilot reached 78 SeaORM callbacks, 28.82 ms median database time and 86 ms median browser readiness. Callbacks omit transaction control, unprepared role setup and some browser session work.

## Goals / Non-Goals

Test whether a coordinated GET can preserve disclosure rules with fewer independent lookups. Do not optimise the failure paths, accept stale authority, change the UI or shift work into additional requests.

## Decisions

Use three serial scopes. The account lookup binds the actor, locks the authenticated session and validates it again on a fresh snapshot with roster and route facts. Keep session selection separate from the explicit slug. Release the lease before the independent platform Cedar decision and again before acquiring a single restricted tenant transaction. Recheck the exact actor, session, route and membership after waiting. Prior facts can veto drift but cannot grant access. Authorise the participating subject before clinical reads. Use typed batches for independent relations. Retain guardian declaration ordering, current consent and a fresh check before returning data. Keep the existing path for malformed queries, profile flows and HEAD.

The planning budget is 5 admission, 3 actor, 2 platform, 5 tenant setup and 10 clinical and disclosure calls. Keep additional live checks where required. Different fixtures may cost more.

## Risks / Trade-offs

A lock statement can use a snapshot from before its wait. Keep post-wait reads separate. Avoid nested pool leases or waiting on a second connection while holding a tenant session lock. Compare canonical ETags and presentation on both paths. Test lock waits, role drift and consent explicitly. Do not accept a lower callback count from hiding work in uninstrumented commands. The experiment stays isolated until its adoption decision.

## Adoption

Adopt for ordinary signed-in episode detail only. Independent security and maintenance reviews cleared the final implementation and [measurements](measurements.md). The final roster query also checks current guardian eligibility, avatar consent for each depicted account and household AI consent. Keep the session and declaration locks until rendering finishes. The model owns the order of these checks. No other page is changed by this decision.
