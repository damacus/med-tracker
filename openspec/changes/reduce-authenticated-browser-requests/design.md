# Design

## Context

The callback counter in the restricted acceptance harness covers one request. Browser tests can also observe when scripts and images trigger requests. Compare matching synthetic fixtures at main `4d23c6b8b` and each candidate.

## Goals / Non-Goals

Reduce callbacks across useful browser journeys. Keep current URLs, user actions and rendering. Exclude scale testing, cross-request private caches, unrelated account checks and broad permission redesign.

## Decisions

1. Keep image delivery behind the authenticated endpoint. Reuse scoped reads within a transaction. Release locks before object I/O and open a fresh authorised read before returning bytes. Reject signed public links, stale image reuse and HTML embedding that bypasses the final check.
2. A direction-only chart can already appear in the document. Reuse it only where safe. The existing privacy stamp alone cannot detect changed readings. Compare only the authorised, visible direction projection alongside current privacy state before reuse. Never expose a digest of numeric readings. Withhold or refresh on disagreement. Preserve privacy invalidation, a transactional audit for every actual chart disclosure and the separate handling of numeric views. Reject sharing chart markup across viewers or visits.
3. Tie push initialisation to the active notification panel. Direct links, history, progressive fallback and permission changes must still work. Avoid concurrent duplicate loads. Keep mutations and server checks intact.
4. Pair observed HTTP request counts with restricted request callback counts. Record fixture, sample size, actions, controls and exclusions. Label sums derived from separate requests. A request count alone cannot establish database time or latency.

## Risks / Trade-offs

Delaying work can move cost to first interaction. Report that interaction separately. Concurrent revocation, replacement, preference edits and navigation can invalidate work in flight. Fail closed without exposing medical data. Keep existing RLS, lock ordering, audit and rollback rules. A failed check must never expose a stale result. Revert each independent slice if it regresses. No unresolved product choices.
