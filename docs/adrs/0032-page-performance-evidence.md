# ADR 0032 — Set performance budgets per request and fixture

**Status** Documents the checks in use on 22 December 2026. The full release comparison remains pending.

## Context

Batching eliminated work per episode update, yet a ten-update page still needed 172 calls. A flat count can be expensive. Conversely, one large query can increase database time or hold a scarce connection longer. On the populated dashboard, 25 instrumented calls corresponded to 49 completed PostgreSQL commands.

## Decision

For signed-in reads covered by [ADR 0031](0031-authenticated-page-reads.md), use the full application request as the regression boundary. Start with a target of **25 instrumented database calls or fewer** on the representative fixture. Keep existing tighter checks. Pair a ceiling with a growth check where collections can multiply work. Require zero failed calls and verify the actual response.

Budgets belong to a named fixture and representation. The [episode tests](../../tests/care_api/health_events/episode_read_authority.rs) allow 25 for journal detail and 28 for the linked case. The [dashboard tests](../../tests/care_api/dashboard_read.rs) cover default populated and empty selections. The observed 32 calls with recorded history and 53 on panel refresh are outstanding work, not new approved ceilings.

Document any exception with the necessary work, before and after evidence, regression test, reviewer and follow-up. Keep the live check if cost and authority conflict. Do not increase a limit merely to pass CI.

## Alternatives and consequences

A single global cap would penalise routes with different duties. Wall-clock CI gates would also respond to unrelated host load. Use deterministic request checks in CI and matched local runs for timing and capacity claims. Report the browser journey, PostgreSQL demand and pool pressure separately. Record missing measurements explicitly. A successful short run establishes only the offered rate over that interval.

The [measurement guide](../development/page-performance.md) describes the evidence for review and how to investigate a regression.
