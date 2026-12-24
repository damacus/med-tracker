# Avatar processing results

Baseline `ba0006cac` and candidate, using the same native debug test profile on this Mac. Temporary probes counted process-wide Rust allocation and reallocation requests, including each requested new size. Bytes are cumulative requests, not resident memory. Process CPU uses the macOS process CPU clock. Elapsed times use a monotonic clock. Both builds include counter overhead. No instrumentation ships. These are local comparisons, not capacity or production latency estimates.

A single-thread Tokio loopback server used a restricted account fixture, disposable PostgreSQL and RustFS, and a 512×512 RGB gradient PNG uploaded via PUT. Each case had two warm-ups and 20 samples per revision. Four concurrent GETs also shared the runtime with a health request scheduled 40 ms after batch start. The batch ends after all five bodies. Health figures subtract the scheduled 40 ms and include timer delay plus the health round trip. This setup deliberately exposes scheduler interference. Times are nearest-rank p50 / p95 in ms.

| Metric | Baseline | Candidate |
| --- | ---: | ---: |
| Single GET | 52.42 / 55.72 | 52.17 / 54.34 |
| Four GETs plus health | 143.52 / 147.55 | 102.04 / 110.75 |
| Health beyond scheduled delay | 6.94 / 33.93 | 1.74 / 3.01 |
| Median CPU single / batch | 30.84 / 121.98 | 30.38 / 123.69 |
| Median allocations single / batch | 11,604 / 51,184 | 11,610 / 51,228 |
| Median requested bytes single / batch | 5,916,925 / 23,500,623 | 5,777,270 / 23,625,223 |

Batch elapsed time fell 29% with a small increase in batch CPU and allocation. Single-read timing changed little. Database callbacks remained 59 per GET and 115 per setup PUT. Upload speed was not measured.

Two permits limit concurrent image work. Ten admitted jobs allow eight additional waiters at steady state. Excess jobs and waits exceeding ten seconds return unavailable. Input buffers are read before admission. Running jobs retain permits even if callers disconnect and have no execution deadline. Display still decodes and normalises the image. Uploads retain the checksum. Live authorisation, storage access and mutation checks remain in place.
