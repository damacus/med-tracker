# Measurement API wire fixtures

The fictional examples here exercise the shared Android and iOS contract.
Decode `legacy-snapshot.json` and `legacy-changes.json` using an existing
portable v2 client. Opt in on both endpoints with `measurements=true` to decode
`weight-snapshot.json` and `weight-changes.json`. The snapshot cursor is
inclusive. The change and tombstone fixtures intentionally share a timestamp
and refer to the same portable ID.

`weight-reading.json` is the current resource fetched by portable ID.
`weight-batch.json` shows a queued create. Persist the operation ID and request
`Idempotency-Key` before sending. Reconcile against the snapshot and feed
after the receipt, which may describe an earlier replay.

The three `weight-trend-*.json` fixtures show the same completed calendar
weeks for `from=2026-07-06` and `until=2026-07-27`. The figures fixtures
retain canonical kilograms as decimal strings. The direction fixture has
coverage and ordinal positions, with nulls for the first direction and
the empty week. It carries no quantities, units, individual readings or
weight differences.
