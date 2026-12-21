# Signed-in workload report

Evaluate measurements from the isolated synthetic workload from the repository
root.

```fish
rtk task test:capacity:report INPUT=/private/tmp/signed-in-workload.json
rtk task test:capacity:report:unit
```

The report command reads one local JSON file and emits an aggregate JSON report.
Task succeeds when all four levels pass. If it fails with a report on standard
output, read `nextLevel` to see which level is still eligible to run. Invalid or
unreadable input produces an error on standard error. The unit task uses
generated observations and opens no network connections.

## Measurement input

Supply an object with a `runs` array in ascending level and repeat order. The
driver supplies these fields for each run.

| Field | Value |
| --- | --- |
| `activeSessions` | One of 10, 100, 250 and 500. Ten sessions are the control. |
| `repeat` | A value from 1 through 3, with repeats in order at each level. |
| `completed`, `warmupMs`, `measurementMs` | Whether the run finished and its actual warm-up and measurement durations. Passing requires at least 120 seconds of warm-up and exactly 600 seconds of scheduled measurement. A shorter window records an early stop. Requests sent during the window may finish after it closes. |
| `isolationFailure` | A Boolean for an isolation failure detected during warm-up or by an independent check. Record measured request failures on their observations. |
| `unsafeResourcePressure` | A Boolean from the experiment's independent resource checks. |
| `resources.app`, `resources.database` | Objects containing `samples`, `peakCpuPercent` and `peakMemoryBytes` from the measurement window. |
| `pool` | An object containing `timeouts`, `waitsMs` (one numeric sample per observed acquisition), `peakInUse` and `maxConnections`. |
| `observations` | One object per dispatched measured request. Omit a scheduled slot if its request was dropped. |

The driver schedules one independent request per session every five seconds.
Number slots from zero in offered order and use the exported `scheduledRoute`
function for the pinned route mix. For slot `i`, the planned start is
`i * 5_000 / activeSessions` milliseconds into the measurement window. Match the
offered route and signed-in test session when checking each response. Verify
expected status, redirect, authorised content and household isolation before
recording a success.

Each observation supplies its numeric `slot`, its dispatch delay `delayMs`
from the planned start, and an array of observed `failures`. Failure labels are
`status`, `redirect`, `content`, `isolation`, `timeout`, `transport` and
`pool_timeout`. Use an empty array only for a verified correct response. Send
`serverMs` from the application request boundary and `clientMs` from dispatch
through receipt of the body. A failed request can omit either duration if
unavailable. Expire an unsent slot if it would start after its session's next
scheduled request or outside the measurement window. Record the next slot in
its own right.

Report aggregate resource use for the application and database from the same
measurement window. Record the hardware, resource limits, software versions,
fixture seed, pool configuration, timing sources and safety thresholds alongside
the input as experiment metadata. Keep authentication data, request paths,
response bodies and record values outside measurement files. Use separate
experiments for deliberate negative responses.

## Decision rules

The tool derives the offer denominator from the planned 600-second schedule,
including any slots lost to an early stop. It counts a failed or unsent request
once and carries separate counts for each failure reason. A measured run passes
with fewer than 0.1% failed requests, zero correctness or isolation failures,
zero pool timeouts, safe resource pressure and complete measurement periods.
Each route's nearest-rank server percentiles must be below 50 ms at p50,
150 ms at p95 and 300 ms at p99. The client and scheduling distributions and
the sample counts show where results need further investigation.

Only three passing repeats qualify a level. Use the report alongside live
monitoring during the experiment. The driver must halt as soon as it detects
tenant isolation failure or unsafe resource pressure. Stop escalation if any
run fails. Only begin a higher level after the report qualifies the preceding
one. Reported throughput uses the planned measurement window, and applies only
to the fixed synthetic workload and documented environment.
