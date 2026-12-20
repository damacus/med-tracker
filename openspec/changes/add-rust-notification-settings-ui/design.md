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
those entry points. Use the privileged browser-test connection only to seed and
inspect synthetic records and revoke a fixture membership after the form loads.
Exercise the existing permission check on submission and compare saved records
after rejection to confirm atomicity.

The sticky account header obscured the keyboard-focused validation message on
desktop. Give only this message a scroll margin so the browser can reveal it
when the existing focus handler runs. Check the message against the actual
header edge and wait for the reminder disclosure to finish opening before
checking the last field against the mobile navigation bar.

## Risks / Trade-offs

Browser coverage relies on synthetic household memberships and a running
PostgreSQL-backed application. Screenshots contain synthetic data.
The tests seed preferences for another household and another member so that
an accidental update is observable. A forged managed recipient must roll back
the personal changes made earlier in the same transaction. A stale form must
stop exposing controls after membership revocation. Saving personal reminders
must leave weekly recap consent off.
