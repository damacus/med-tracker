# Design

## Context

The Profile Notifications tab already reads and writes the signed-in person's
preferences through the shared notification preference operation.

## Goals / Non-Goals

Exercise the existing form with a restricted application login against a
template-cloned browser database. The change covers the personal switches,
reminder times, accessible errors and access checks. Browser push and managed
notification policy are outside the scope of this change.

## Decisions

Use the existing Profile route so the journey exercises the real session, CSRF
middleware, tenant transaction and rendering. A separate page would duplicate
those entry points. Use the privileged browser-test connection only to inspect
the persisted state and revoke a fixture membership after the form has loaded.
Exercise the existing permission check on submission and compare saved records
after rejection to confirm atomicity.

## Risks / Trade-offs

Browser coverage relies on synthetic household memberships and a running
PostgreSQL-backed application. Screenshots contain synthetic data.
