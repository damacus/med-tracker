## Context

The episode pilot separated actor, platform and tenant work. The dashboard already uses a single tenant transaction for its data and layout. On main, selecting everyone costs 105 instrumented calls, of which 53 also occur on panel refresh. Default selection costs one more. These counts overlap.

## Goals / Non-Goals

Reduce work on authenticated navigation without weakening access or changing rendered behaviour. Start with full dashboard GETs. HEAD, dose writes, panel refresh, dose forms and non-browser clients retain their existing paths in this slice.

## Decisions

- Reuse the pilot's admission and final roster checks. End each authority phase before acquiring the next connection. Keep page-specific disclosure conditions in the owning model so the shared code cannot confer clinical access.
- Keep the dashboard's schedule projection, including locked refresh of stale shared schedules, pause changes, audit and API events. Render before committing and return only on successful commit. A read-only transaction would break refresh.
- Re-evaluate participant visibility, clinical source access and avatar consent before rendering. Suppress withdrawn portraits. Deny stale authority. Never reuse admission or consent across requests.
- Measure full navigation separately from refresh and from dose recording. Compare with a stable episode control. Reuse this pattern only after inspecting a route's actual authority, transaction and response boundaries.

## Risks / Trade-offs

Larger queries may move cost into PostgreSQL. Compare database time and actual commands with larger rosters and concurrent readers. Rendering inside a transaction can extend lock duration. Check connection use, lock samples and wait behaviour. Prefer preserving a live check to meeting a numeric target.

## Migration Plan

Publish one verified slice at a time. Revert an individual route to its previous loader if parity or resource checks fail, retaining security corrections. No schema migration or deployment is required.
