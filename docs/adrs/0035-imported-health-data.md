# ADR 0035 — Imported observations and source identity

Proposed · 28 December 2026

[Manual readings](0025-manual-weight.md) use a client UUID and immutable original input. An external source may revise a reading or send it through multiple services. Keep the source profile, stream, original identity and revision independent of credentials and receipt time. Replays are idempotent. Revisions replace the current projection only when newer. Commit page progress and writes together.

An observed fact can have more than one delivery route. Combine deliveries only on reliable evidence of common origin. Equal mass and timestamps can describe two real observations. Do not sum overlapping daily activity from different sources. Respect the person's preferred source.

Preserve units, decimal precision, local dates, explicit time context, missing samples, negative deviations and supplied score components. Summaries, sessions, annotations, sample series and recordings require their own retrieval semantics. Keep samples and recording bytes out of ordinary sync snapshots. Do not turn an unknown type into a guessed clinical observation.
