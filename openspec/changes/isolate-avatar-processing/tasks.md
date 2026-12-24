# Tasks

See [measurements](measurements.md) for the comparison.

## 1. Avatar processing

- [x] 1.1 Measure baseline demand and demonstrate a failing regression.
- [x] 1.2 Move expensive image work off async workers, limit concurrent processing and compute checksums only where needed.
- [x] 1.3 Compare matched images and concurrent requests, including scheduler delay, CPU, memory and response time. Retain post-storage checks and invalid image coverage.
- [x] 1.4 Record the comparison and complete independent security review and full CI.
