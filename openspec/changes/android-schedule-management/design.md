# Design

## Context

The phone can create simple schedules but carers still need the web app to change named times and taper steps.

## Goals / Non-Goals

Edit existing schedules, personal dose slots and taper steps, including intervals and daily limits. Show the effects before saving. No local calculation of clinical eligibility or rewriting historical outcomes.

## Decisions

Check the published schedule and slot APIs against ADRs 0024 and 0028 before exposing each editor. Require server support for revision checks and atomic edits. Reuse the authorised household transport and the server calendar. Reload occurrences and reminders after success.

Use the active household and person permissions for each operation. Discard late responses when the session changes. Keep clinical data, tokens and raw server errors out of diagnostics. Preserve the existing audit and transaction boundaries.

## Risks / Trade-offs

Silent replacement can erase unsupported fields or overwrite another carer’s edits. Preserve untouched fields, reject stale revisions and reload before retry. If an API is missing, specify and verify the contract first.

Rejected alternative — storing a separate copy of the household record on the phone. It would outlive authorisation and require independent reconciliation.

## Open questions

No product decisions outstanding. Verify platform and API support before enabling the feature.
