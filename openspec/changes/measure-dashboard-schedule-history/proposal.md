## Why

The signed-in dashboard loads schedules linked to a person even if the local schedule has retired. Projection can refresh stale rows individually before removing retired entries. A fixed query count can hide growth in rows read, CPU and memory.

## What Changes

- Compare the same dashboard with 0, 10 and 100 retired schedules under restricted runtime credentials.
- Separate recurring work from the first read after a shared change. Measure callbacks, rows materialised, allocations and latency before and after a justified optimisation.
- Keep a deterministic regression check for avoidable history growth. If the experiment finds no safe improvement, publish the evidence and retain current behaviour.

## Capabilities

### New Capabilities

- `dashboard-schedule-history` — require evidence that irrelevant history does not add work to the current dashboard.

### Modified Capabilities

None.

## Impact

Covers the dashboard HTML route, its schedule loader, shared projection and full-boot acceptance fixtures. No migration, API, UI, production workload or capacity test.
