# Design

## Context

Switching person fetches an entire layout and then keeps only the Health overview.

## Goals / Non-Goals

Return a dedicated HTML section on explicit enhanced GETs. Reuse the existing overview markup and keep full documents for ordinary links. No changes to clinical actions or authorisation policy.

## Decisions

Keep the session, RLS, permission, consent, CSRF and final disclosure checks. Select the representation only at rendering. Compare matched response bytes, database callbacks and navigation for the same authenticated switch. Preserve direct visits, browser history, focus and tile refresh. Include a size ceiling and the existing 25-call budget.

## Risks / Trade-offs

A cached or redirected response could cross a viewer or person boundary. Keep private responses uncached and check scope before replacement.
