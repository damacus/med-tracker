# Design

## Context
The shell, Dashboard mobile shortcut and navigation script can each target a different person. The chooser is useful for fallback. A Conditions breadcrumb currently ends in People.

## Goals / Non-Goals
Keep one visible subject across a Health journey. Retain separate Dashboard and Reports filters. On account-only referral forms, offer the authorised Referrals list when no household destination can be verified. No new global button conventions or clinical operations.

## Decisions
- Resolve the viewer from the active household membership on entry. Keep explicit person URLs and the authorised chooser. Reuse the Dashboard selector with individual options only. Never persist a last viewed person across users.
- Recheck the displayed roster and subject in the existing tenant read. Reject stale or unauthorised results. Use normal links as fallback for enhanced switching.
- Keep Health as the root. Conditions and Weight trends are peers of Measurements. Recent items link to Episode details. Restore the event row and structured options via the list history entry. Clear free-text searches on exit to honour the existing privacy journey. Keep a direct event anchor as fallback where browser history cannot be verified. Carry only typed origin information to shared pages. Do not trust arbitrary return URLs.
- Use the existing forms in native dialogs, keeping validation and the same CSRF, revision, transaction and audit checks. Never replay an uncertain save. Discard stale responses. Keep complex edits and reports as documents.

## Risks / Trade-offs
The selector adds roster work. Measure full requests at two fixture sizes. Keep scripts optional, errors safe and health data out of persistent client storage. Rebase after overlapping UI changes and verify both sets of behaviour.

## Migration Plan
Ship in independently tested slices. Reverting a slice requires no database changes.

## Open Questions
None.
