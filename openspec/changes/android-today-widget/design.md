# Design

## Context

People need a glanceable next time and remaining count without leaving sensitive details on the launcher.

## Goals / Non-Goals

Offer an opt-in Android widget with next time, remaining count and a shortcut to Today. No recording from the launcher, medicine names, person names or independent network credentials.

## Decisions

Derive the widget summary from authorised Today occurrences. Persist only the minimum aggregate and expiry for each widget. Use the application session and app lock. Invalidate on lock, household change, logout, midnight and loss of permission. Opening the app revalidates access.

Use the active household and person permissions for each operation. Discard late responses when the session changes. Keep clinical data, tokens and raw server errors out of diagnostics. Preserve the existing audit and transaction boundaries.

## Risks / Trade-offs

Launchers cache rendered views. Replace private content with an unlock prompt before fetching and mark expired data unavailable. Repeated refreshes are read-only and never trigger an audit write or stock change.

Rejected alternative — storing a separate copy of the household record on the phone. It would outlive authorisation and require independent reconciliation.

## Open questions

No product decisions outstanding. Verify platform and API support before enabling the feature.
