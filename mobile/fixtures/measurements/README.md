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
