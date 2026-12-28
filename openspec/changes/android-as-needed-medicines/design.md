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

## PR 3574 review plan

- Treat active PRN schedules separately from planned occurrences, using schedule source type, schedule-local start/end and active permissions. Keep distinct retry keys for schedules and assignments with equal IDs. Preserve stock, dose, person, medicine, UUID and timestamp exactly across retries. Show last take only for the matching source. Require an explicit selection among multiple scoped stock IDs, with location labels, and revalidate on the server.
- Send expected_person_id, expected_medication_id, expected_effective_amount and expected_effective_unit together on generic as-needed takes. Validate under transaction after current authorisation and before mutation, preserve exact UUID replay without a second stock deduction, reject partial or mismatched expectations. Existing clients omitting all fields keep their contract. Test stale amount, unit, person, medication, permissions, replay and stock.
- Persist pending submissions before transport in an atomic app-private no-backup file scoped to server, account and household. No background replay. Fail closed on unreadable state or failed persistence. Retain ambiguous outcomes across cancellation and restart. Reconcile only confirmed matching identities, preserve original stock on retry and block retries on changed prescription. Test write failure, restart, ambiguity, replacement sessions, concurrent submission and history reconciliation.
- Derive request range and timeline day per schedule using its origin or the server household fallback. Check opposite sides of midnight, rollover refresh, PRN schedule with no occurrences and selected person filtering.
- Expose whether a dosage option is linked on schedule reads. Require an explicit matching same-medicine option when the linked dose changes. Preserve links on unrelated edits, show choice in review and validate again before save. Check decimal equivalence, mismatch and exact request ID. Base intervals must be positive whole hours within i32, while taper intervals retain positive decimals.
- Regenerate Android client and both conflicted metadata files from the combined contract. Verify Android host CI and full queued CI, no device or deployment. Work in the isolated PR checkout only.

Review correction. A complete expectation tuple requires a live as-needed assignment or PRN schedule for new submissions after the household and source locks. Reject changed kinds, differing dose overrides and partial tuples. On replay validate original source, immutable person, stored original medication identity (including alternate stock), decimal amount, unit and selected stock against the committed take. Test both kind changes, differing overrides and altered expectations with the same UUID. Preserve the legacy all-absent contract. Schedule reads expose has_source_dosage_option without disclosing the link ID and execution_time_zone resolved with the same rules as occurrence projection.

## Review evidence

Independent reviewer native_review required a locked as-needed kind check, exact amount and an original supply identity for alternate-stock replay. The revised plan was cleared before implementation. The reviewed assignment and schedule integration tests first failed and then passed (verification tickets 772 and 773). Android host tests covered calendar rollover, PRN, linked options, intervals, chosen stock, persistent retry identity and owner isolation.

Candidate review required a reload when account identity arrives after household selection, distinct location labels before confirming a new multi-stock take, and a refresh on conflict. The revised plan was cleared. Three new regressions failed before the changes and passed afterwards, alongside write failure and history reconciliation tests. The server exposes a link flag only. Android reads the available scoped dosage options separately.
