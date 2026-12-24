# Medication rendering results

Baseline `ba0006cac` and candidate, using the same native debug test profile on this Mac. Temporary probes counted process-wide Rust allocation and reallocation requests, including each requested new size. Bytes are cumulative requests, not resident memory. Process CPU uses the macOS process CPU clock. Elapsed times use a monotonic clock. Both builds include counter overhead. No instrumentation ships. These are local comparisons, not capacity or production latency estimates.

A restricted full-boot TestServer made four warm-up requests and 20 measured GETs per fixture per revision, sequentially. The first fixture has no dose history. The second adds ten takes and ten options and requests `?manage_options=true`. Every measured response included the medicine and the populated fixture showed its option. Every read recorded 25 database callbacks with no failures. The save writer and browser network are outside this comparison.

| Metric | Ordinary before → after | Populated before → after |
| --- | ---: | ---: |
| Median allocations | 75,981 → 43,640 | 82,211 → 48,225 |
| Median requested bytes | 7,966,892 → 5,131,190 | 8,615,409 → 5,607,399 |
| Median CPU ms | 10.50 → 7.77 | 10.79 → 8.34 |
| Response p50 ms | 26.08 → 23.12 | 27.05 → 24.77 |
| Response p95 ms | 33.77 → 25.83 | 29.23 → 25.92 |
| Median page admission return through commit ms | 11.77 → 9.16 | 13.15 → 10.87 |
| Median render start through commit ms | 5.27 → 2.82 | 5.67 → 3.13 |

The transaction observations cover the final portion of the tenant transaction. Request timing includes body extraction. Percentiles use nearest rank. The groups ran in sequence and timing can vary with host load. The strongest result is the reduction in allocation demand.

The regression first failed because the dialog contained the entire label catalogue. The candidate moves the existing labels out temporarily, returns them to the page and moves dialog-only values into a small projection. Small shared values are copied. The dashboard's separate dose form keeps its contract.
