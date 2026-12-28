## Context

A photo contains clinical information and may include bystanders. The reviewed display belongs to one observation.

## Goals / Non-Goals

Local seven-segment recognition with explicit confirmation. No diagnosis, external AI, original upload or sync attachments.

## Decisions

Bind the form to session, viewer, household, person, reading UUID and kind. Clear stale work on navigation, replacement and context changes. Never overwrite manual edits. Reject excessive size and dimensions before decoding, limit concurrent work and re-encode without metadata. Store at most 1 MiB in a separate RLS table. Include the upload digest in photo retries only. Purge before soft deletion in the same transaction. Authorise and audit reads without clinical content. Preserve personal and guardian access after household closure. Disable caching.

## Risks / Trade-offs

Stale callbacks and browser restoration can expose an earlier selection. Clear the local image on context changes. Reject conflicting retries after correction or deletion. During PDF rendering and audit waits, revocation, deletion and correction can race a download. Recheck exact IDs and revisions and live authority after audit waits. Roll back denied downloads. Harmless edits must succeed. Limit explicit PDF inclusion to 30 photos and 15 MiB.
