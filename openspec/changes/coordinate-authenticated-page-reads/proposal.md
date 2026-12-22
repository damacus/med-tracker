## Why

The episode pilot reduced instrumented reads from 78 to 22. Dashboard still uses 105 on the populated fixture. Other signed-in pages load identity, layout and clinical facts in different orders and require separate proof.

## What Changes

- Extract reusable live browser admission and final disclosure checks. Start with the full dashboard GET.
- Roll out to remaining authenticated browser pages by access pattern with an independent review and matched measurements for each slice.
- Keep clinical side effects and denials intact, including dashboard refresh of stale shared schedules.

## Capabilities

### New Capabilities

- `coordinated-page-reads` defines adoption and verification requirements for authenticated browser pages.

### Modified Capabilities

None.

## Impact

Browser controllers, restricted model queries and their acceptance tests. No API, schema, deployment or user interface changes are planned.
