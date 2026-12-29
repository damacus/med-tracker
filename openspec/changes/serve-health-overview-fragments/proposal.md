## Why

Switching person fetches an entire layout and then keeps only the Health overview.

## What Changes

Return a dedicated HTML section on explicit enhanced GETs. Reuse the existing overview markup and keep full documents for ordinary links.

## Capabilities

### New Capabilities

- `serve-health-overview-fragments` — Health overview fragments.

### Modified Capabilities

None.

## Impact

Keep the session, RLS, permission, consent, CSRF and final disclosure checks. Select the representation only at rendering. Compare matched response bytes, database callbacks and navigation for the same authenticated switch. Preserve direct visits, browser history, focus and tile refresh. Include a size ceiling and the existing 25-call budget.
