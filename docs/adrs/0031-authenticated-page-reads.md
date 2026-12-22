# ADR 0031 — Share signed-in page reads within one request

**Status** Accepted for the routes adopted through [#3480](https://github.com/damacus/med-tracker/pull/3480) on 22 December 2026. Assess other routes individually.

## Context

[ADR 0030](0030-episode-read-pilot.md) showed that reducing repeated identity and household setup made episode detail cheaper. People and Health also reopened the household after loading the layout. Both used 151 database calls even though Health needed fewer fields. Shared setup could save work, but a visible household alone cannot establish permission to disclose a record.

## Decision

Use the [page coordinator](../../src/models/identity/browser/page.rs) where the route has compatible authority and transaction boundaries. Release the actor connection before the next phase. Resolve platform navigation separately. Enter the tenant with restricted credentials and row-level security (RLS), lock and revalidate the session, and share request-local presentation data with the page.

The owning model selects typed rows with SeaORM, batches related records for the visible page and checks its own disclosure rules. Recheck the actor, roster, selection, permissions and relevant source revisions after waits and before disclosure. Keep required session and guardian locks through rendering. Commit before returning protected content. Roll back pending changes on denial or render failure.

Apply the rule to the actual subject. If another adult withdraws portrait consent, omit their portrait without removing the viewer's own. If a treatment retires, withhold the link even when the person and medicine remain visible. A quantity change alone need not revoke access.

## Alternatives and consequences

Caching a grant across requests would delay revocation. One transaction covering every phase would hold locks longer and remove an opportunity to observe revocation. Deferring controls to follow-up requests shifts work to another part of the journey. Each would require separate evidence and a decision about the behaviour change.

Sharing a loader does not make every GET read-only. [Dashboard refresh](https://github.com/damacus/med-tracker/pull/3476) can update a shared schedule, pause state, audit and API events atomically. [Person detail](https://github.com/damacus/med-tracker/pull/3480) reads the current shared revision without writing local history. Keep those contracts separate. Check HEAD, fragments, JSON and actions independently.

If a route regresses, revert its loader while retaining permission fixes and regression coverage. Follow [ADR 0032](0032-page-performance-evidence.md) before extending the pattern.
