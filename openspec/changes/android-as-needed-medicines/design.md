# Design

## Context

Scheduled rows cannot represent an optional dose. People need to record a dose against the correct active assignment without manufacturing a due time.

## Goals / Non-Goals

Show as-needed treatments separately for the selected person, with the prescribed amount and any recorded limits. Review before recording and refresh after confirmation. No automatic recommendations, schedule changes or offline replay of a new as-needed submission.

## Decisions

Use the paginated person medication feed and the existing medication take endpoint. Bind the assignment ID, person and medicine to the current session. Preserve a submission UUID across uncertain retries. The server enforces live authority, interval, daily limit, stock and audit in the existing transaction.

Use the active household and person permissions for each operation. Discard late responses when the session changes. Keep clinical data, tokens and raw server errors out of diagnostics. Preserve the existing audit and transaction boundaries.

## Risks / Trade-offs

A local countdown can become stale after another carer records a dose. Show the configured limits and defer acceptance to the server. Keep an uncertain submission distinct from a confirmed one.

Rejected alternative — storing a separate copy of the household record on the phone. It would outlive authorisation and require independent reconciliation.

## Open questions

No product decisions outstanding. Verify platform and API support before enabling the feature.
