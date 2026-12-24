# Request logging results

Baseline `ba0006cac` and candidate, using the same native debug test profile on this Mac. Temporary probes counted process-wide Rust allocation and reallocation requests, including each requested new size. Bytes are cumulative requests, not resident memory. Process CPU uses the macOS process CPU clock. Elapsed times use a monotonic clock. Both builds include counter overhead. No instrumentation ships. These are local comparisons, not capacity or production latency estimates.

A temporary tracing subscriber emitted 100 dashboard completion events per batch with method, route, status, query count and a sequence number. Each revision used two warm-ups and 20 measured batches per sink, checking every JSON line for order and completeness. Both sinks wrote to memory and reported the writing thread. The delayed sink also slept for 1 ms per write. Emit measures caller time. Drain includes emit and waiting for delivery. Times are nearest-rank p50 / p95 in ms.

| Sink and phase | Baseline | Candidate |
| --- | ---: | ---: |
| Fast emit | 0.628 / 0.640 | 0.795 / 1.017 |
| Fast drain | 0.631 / 0.643 | 0.814 / 1.043 |
| Delayed emit | 151.261 / 151.812 | 0.701 / 1.015 |
| Delayed drain | 151.272 / 151.825 | 133.326 / 140.287 |

Fast median delivery fell from 158,479 to 122,850 records/s. The handoff adds 1.67 µs per fast event on the caller. Delayed median delivery was 661 versus 750 records/s. Sleep scheduling and concurrent verification affect these results. The demonstrated gain is isolation from a slow destination. Actual server throughput and latency were not measured. No database access was involved.

Median process CPU per complete fast batch rose from 0.632 to 1.094 ms and delayed CPU rose from 1.556 to 2.206 ms. Both complete cases went from 4,903 to 4,904 allocations and from 604,212 to 604,276 requested bytes. These measurements exclude one-time worker creation.

## Delivery limits

The start command, including worker modes, sends already redacted, correlated JSON lines to one writer. Other CLI commands remain synchronous, as does fallback if the writer thread cannot start. The queue accepts up to 1,024 waiting records with an 8 MiB total string capacity including the active write. Exhaustion drops the incoming record. Subsequent events carry the cumulative failure count in `medtracker.telemetry.log_failures`. A permanently dead destination cannot report itself. A failed write may leave a truncated record. The writer restores a line break before sending the next record.

Normal return including errors allows up to two seconds for previously queued records to drain. This covers records ahead of the drain marker. Forced exit, panic and timeout can lose records. This is no guarantee on overall process exit time. Clinical writes and database audit records are independent of this queue.
